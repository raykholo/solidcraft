//! The message catalogs merged from their sources and packed: what the app embeds, and the file of
//! each language that the browser build fetches from beside its page.
//!
//! Two programs make them from the same sources with this one file: this crate's build script
//! (`build.rs`), which embeds the tables, or in the browser build only the files' names, and
//! `cargo xtask web-offline` (xtask/src/web_offline.rs), which writes the files beside the page. A
//! file is named after the texts in it, so both agree on the name, and a file of another version of
//! the app has another name.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};
use solidcraft_ui_text::{LANGUAGE_FILE_EXTENSION, bidi, numbered};

/// Language id -> its messages.
pub type Catalogs = BTreeMap<String, Map<String, Value>>;

/// One language, packed (zlib).
pub struct Packed {
    pub id: String,
    /// Its table of texts as they are shown: a right-to-left catalog's in display order, as
    /// `Catalog::shown` gives them. What a program embeds.
    pub shown: Vec<u8>,
    /// Its file beside the web page. `None` for English, which every build embeds.
    pub file: Option<LanguageFile>,
}

/// A language's file beside the web page: its table of texts in reading order, deflated. The app
/// puts a right-to-left language's in display order when the file arrives (`Catalog::provide`).
pub struct LanguageFile {
    /// `<id>-<the start of the table's SHA-256>.lang`.
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Every catalog of the repository at `root`: each file of `assets/locales` and the shared crates'
/// catalogs in `crates/ui-text/locales` (the words of the kit's Preferences window and pages),
/// merged per language, plus the messages of `assets/locales/pending/*.json`
/// (`{"<locale>": {"<id>": "<text>"}}`, one file per change, folded into the catalogs on main), so a
/// pull request's new strings work before they are folded. An id a catalog already has, or a locale
/// without a catalog, fails the build, as `cargo xtask lists` does. `reads` is told each path the
/// result depends on.
pub fn merged(root: &Path, reads: &mut dyn FnMut(&Path)) -> Result<Catalogs, String> {
    let dir = root.join("assets/locales");
    let shared = root.join("crates/ui-text/locales");
    let mut catalogs = Catalogs::new();
    for dir in [&dir, &shared] {
        reads(dir);
        for path in json_files(dir)? {
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            let map = match serde_json::from_str(&read(&path)?).map_err(|e| format!("{}: {e}", path.display()))? {
                Value::Object(map) => map,
                _ => return Err(format!("{}: a catalog must be a JSON object", path.display())),
            };
            if *dir == shared && !catalogs.contains_key(id) {
                return Err(format!("{}: `{id}` has no catalog assets/locales/{id}.json", path.display()));
            }
            let merged = catalogs.entry(id.to_string()).or_default();
            for (key, value) in map {
                if merged.insert(key.clone(), value).is_some() {
                    return Err(format!("{}: `{key}` is already in another catalog for {id}", path.display()));
                }
            }
        }
    }
    let pending = dir.join("pending");
    reads(&pending);
    for file in json_files(&pending).unwrap_or_default() {
        reads(&file);
        let map: BTreeMap<String, BTreeMap<String, String>> = serde_json::from_str(&read(&file)?)
            .map_err(|e| format!("{}: expected {{\"<locale>\": {{\"<id>\": \"<text>\"}}}}: {e}", file.display()))?;
        for (locale, messages) in map {
            let catalog =
                catalogs.get_mut(&locale).ok_or_else(|| format!("{}: `{locale}` has no catalog assets/locales/{locale}.json", file.display()))?;
            for (id, text) in messages {
                if catalog.insert(id.clone(), Value::String(text)).is_some() {
                    return Err(format!("{}: `{id}` is already in {locale}.json (or another pending file)", file.display()));
                }
            }
        }
    }
    // Serbian in Latin script is not a catalog of its own: it is the Cyrillic catalog (pending
    // messages included) transliterated letter for letter, so the two scripts never drift apart.
    if let Some(cyrillic) = catalogs.get("sr") {
        let latin = cyrillic.iter().map(|(id, text)| (id.clone(), Value::String(serbian_latin(text.as_str().unwrap_or_default())))).collect();
        catalogs.entry("sr-Latn".to_string()).or_insert(latin);
    }
    Ok(catalogs)
}

fn json_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut files: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    Ok(files)
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Each catalog as a table of its texts in the order of the English catalog's sorted ids
/// (`solidcraft_ui_text::numbered`), for messages named by their place (`msg!`) and for the
/// catalogs that are embedded, or fetched, without their JSON.
pub fn pack(catalogs: &Catalogs) -> Result<Vec<Packed>, String> {
    let english = catalogs.get("en").ok_or("no English catalog")?;
    // In the order of their bytes, as `msg!` counts them.
    let ids: BTreeSet<&str> = english.keys().map(String::as_str).collect();
    let ids: Vec<&str> = ids.into_iter().collect();
    let table = |id: &str, texts: &BTreeMap<&str, String>| {
        numbered::encode(&ids, |id| texts.get(id).map(String::as_str)).ok_or_else(|| format!("{id}: the catalog does not fit a table"))
    };
    let mut out = Vec::new();
    for (id, catalog) in catalogs {
        let texts = || catalog.iter().filter_map(|(id, text)| Some((id.as_str(), text.as_str()?)));
        let reading: BTreeMap<&str, String> = texts().map(|(id, text)| (id, text.to_string())).collect();
        let reading = table(id, &reading)?;
        let mut packed = deflate(&reading)?;
        let file = (id != "en").then(|| LanguageFile { name: file_name(id, &reading), bytes: packed.clone() });
        if texts().any(|(_, text)| bidi::has_rtl(text)) {
            let shown = texts().map(|(id, text)| (id, bidi::visual_template(text).into_owned())).collect();
            packed = deflate(&table(id, &shown)?)?;
        }
        out.push(Packed { id: id.clone(), shown: packed, file });
    }
    Ok(out)
}

/// The name of the file with `table`: after the table, not the packed bytes, which another build of
/// the packer may write differently.
fn file_name(id: &str, table: &[u8]) -> String {
    let digest: String = Sha256::digest(table).iter().take(8).map(|byte| format!("{byte:02x}")).collect();
    format!("{id}-{digest}{LANGUAGE_FILE_EXTENSION}")
}

/// Deflated: a run reads one or two of the catalogs, and packed they take a fraction of the size.
fn deflate(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    packer.write_all(bytes).map_err(|e| e.to_string())?;
    packer.finish().map_err(|e| e.to_string())
}

/// Serbian Cyrillic to Serbian Latin (gajica), letter for letter. Anything else (Latin brand
/// names, units, `{placeholders}`) is kept. Љ, Њ and Џ become Lj, Nj and Dž, or LJ, NJ and DŽ
/// inside a word written in capitals.
fn serbian_latin(text: &str) -> String {
    fn latin(c: char) -> Option<&'static str> {
        Some(match c {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' => "g",
            'д' => "d",
            'ђ' => "đ",
            'е' => "e",
            'ж' => "ž",
            'з' => "z",
            'и' => "i",
            'ј' => "j",
            'к' => "k",
            'л' => "l",
            'љ' => "lj",
            'м' => "m",
            'н' => "n",
            'њ' => "nj",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'ћ' => "ć",
            'у' => "u",
            'ф' => "f",
            'х' => "h",
            'ц' => "c",
            'ч' => "č",
            'џ' => "dž",
            'ш' => "š",
            _ => return None,
        })
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        let lower = c.to_lowercase().next().unwrap_or(c);
        let Some(letters) = latin(lower) else {
            out.push(c);
            continue;
        };
        if c == lower {
            out.push_str(letters);
        } else if letters.chars().count() == 1 {
            out.push_str(&letters.to_uppercase());
        } else {
            let next = chars.get(i + 1).copied();
            let previous = i.checked_sub(1).map(|j| chars[j]);
            let capitals = match next {
                Some(n) if n.is_alphabetic() => n.is_uppercase(),
                _ => previous.is_some_and(|p| p.is_alphabetic() && p.is_uppercase()),
            };
            let mut rest = letters.chars();
            out.extend(rest.next().map(|first| first.to_ascii_uppercase()));
            if capitals {
                out.push_str(&rest.as_str().to_uppercase());
            } else {
                out.push_str(rest.as_str());
            }
        }
    }
    out
}
