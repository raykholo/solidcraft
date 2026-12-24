//! `cargo xtask web-offline [DIR]`: let a web build work offline and update itself.
//!
//! Runs as Trunk's post_build hook (apps/solidcraft-web/Trunk.toml) on the staging directory
//! (`TRUNK_STAGING_DIR`), or on DIR. It writes `sw.js` from apps/solidcraft-web/sw.js with this
//! build's version and files (each with its SHA-256, which the worker checks every download
//! against, so a deployment that changes mid-download never mixes into a kept build), and the
//! same as `build.json` (which launches check to find a newly deployed build). The version is the
//! workspace version plus a hash of all that, so any change to the build changes `sw.js`, which
//! is what makes browsers install the update.
//! Either way it first writes the language files the program leaves out (`languages/`,
//! crates/ui-egui/catalogs.rs), which the page fetches one of; the worker is told of them all and
//! keeps the one in use. So it is with the files only some visits use (OPTIONAL), which it keeps
//! once they have been used.
//! As the hook, it then has scripts/web-programs-ahead.py add `programs-ahead.json` to the site.
//! Debug builds (`trunk serve`) get the unbuilt template instead, a worker that keeps nothing and
//! retires one a release build left on the same origin.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

// What the app's build script embeds the names of: made from the same sources by the same code. The
// build script also uses the embedded tables, which are not needed here.
#[path = "../../crates/ui-egui/catalogs.rs"]
#[allow(dead_code)]
mod catalogs;

/// The template line the build is written into.
const MARKER: &str = "/* @build */";
const SW: &str = "sw.js";
const BUILD: &str = "build.json";
/// Files the app fetches only when it needs them (Japanese ~4.7 MB and the Chinese and Korean
/// subsets under `fonts/` in apps/solidcraft-web): not kept for offline use, so not every user
/// downloads them. The worker leaves them to the network.
const ON_DEMAND: &[&str] = &["fonts/"];
/// The language files, on demand as well: listed apart, so the worker can keep the one in use.
const LANGUAGES: &str = "languages/";
/// Files only some visits use, as (group, how their names start): listed apart, so the worker keeps a
/// group once this browser has used it. The plugin runtime, and SolidCat's drawing of the cat.
const OPTIONAL: &[(&str, &str)] = &[("cat", "cat/cat-atlas-"), ("cat", "cat/cat-mask-"), ("plugins", "plugin-runtime/")];
/// The picture other sites show for a link to SolidCat's page: no visitor's browser needs it.
const UNLISTED: &[&str] = &["link-preview.png"];
/// The version that makes sw.js retire (the template's own).
const RETIRE_VERSION: &str = "dev";

pub fn run(root: &Path, dir: Option<&str>) -> Result<(), String> {
    let dir = match dir {
        Some(d) => {
            let dir = PathBuf::from(d);
            write_languages(root, &dir)?;
            dir
        }
        None => {
            let dir = PathBuf::from(
                std::env::var("TRUNK_STAGING_DIR").map_err(|_| "web-offline: give the built site's directory (or run as Trunk's hook)")?,
            );
            // For a debug build too, whose program holds English only as well.
            write_languages(root, &dir)?;
            if std::env::var("TRUNK_PROFILE").is_ok_and(|p| p != "release") {
                retire(root, &dir)?;
                println!("web-offline: debug build, {SW} retires a kept release build");
                return Ok(());
            }
            programs_ahead(root, &dir);
            dir
        }
    };
    let (version, n) = generate(root, &dir)?;
    println!("web-offline: {SW} keeps {n} files (version {version})");
    Ok(())
}

/// Write each language but English to `dir/languages/`, and nothing else there. The program names
/// each file it will ask for, so a site whose program was built from other catalogs is refused
/// rather than shipped with languages nobody can choose.
fn write_languages(root: &Path, dir: &Path) -> Result<(), String> {
    let files: Vec<catalogs::LanguageFile> =
        catalogs::pack(&catalogs::merged(root, &mut |_| {})?)?.into_iter().filter_map(|packed| packed.file).collect();
    for program in programs(dir)? {
        let bytes = std::fs::read(&program).map_err(|e| format!("{}: {e}", program.display()))?;
        check_program_names(&bytes, &files).map_err(|e| format!("web-offline: {}: {e}", program.display()))?;
    }
    let folder = dir.join(solidcraft_ui_text::LANGUAGE_FILES);
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for old in std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?.filter_map(Result::ok) {
        let name = old.file_name().to_string_lossy().into_owned();
        if name.ends_with(solidcraft_ui_text::LANGUAGE_FILE_EXTENSION) && !files.iter().any(|file| file.name == name) {
            std::fs::remove_file(old.path()).map_err(|e| format!("{}: {e}", old.path().display()))?;
        }
    }
    for file in &files {
        let path = folder.join(&file.name);
        std::fs::write(&path, &file.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    println!("web-offline: {} language files, {} bytes in all", files.len(), files.iter().map(|file| file.bytes.len()).sum::<usize>());
    Ok(())
}

/// The app's wasm in the site `dir` (none in a site that isn't built yet).
fn programs(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.to_string_lossy().ends_with("_bg.wasm")).collect())
}

fn check_program_names(program: &[u8], files: &[catalogs::LanguageFile]) -> Result<(), String> {
    // Every place a name can end, found in one pass: the program is 200 MB.
    let extension = solidcraft_ui_text::LANGUAGE_FILE_EXTENSION.as_bytes();
    let ends: Vec<usize> =
        program.windows(extension.len()).enumerate().filter(|(_, w)| *w == extension).map(|(at, _)| at + extension.len()).collect();
    let named = |name: &str| ends.iter().any(|end| program.get(..*end).is_some_and(|before| before.ends_with(name.as_bytes())));
    match files.iter().find(|file| !named(&file.name)) {
        Some(file) => Err(format!("the program doesn't ask for {}: it was built from other message catalogs; build it again", file.name)),
        None => Ok(()),
    }
}

/// Have scripts/web-programs-ahead.py write the site's list of WebGL programs, which its page links
/// while the app downloads. Here, not in a Trunk hook of its own: Trunk runs a stage's hooks at the
/// same time, and the file must be there before the site's files are listed. The site works without
/// it, so nothing that goes wrong fails the build; the script says so itself when it runs.
fn programs_ahead(root: &Path, dir: &Path) {
    let script = root.join("scripts/web-programs-ahead.py");
    if let Err(e) = std::process::Command::new("python3").arg(&script).arg(dir).status() {
        println!("web-offline: python3: {e}; the site ships without programs-ahead.json");
    }
}

/// Write `dir/sw.js` and `dir/build.json` for the site in `dir`; returns its version and how many
/// files it keeps.
pub fn generate(root: &Path, dir: &Path) -> Result<(String, usize), String> {
    let files = list(dir)?;
    if !files.iter().any(|(name, _)| name == "index.html") {
        return Err(format!("web-offline: {} has no index.html", dir.display()));
    }
    let entry = |name: &str, bytes: &[u8]| json!({ "file": name, "sha256": sha256(bytes), "size": bytes.len() });
    let group = |name: &str| OPTIONAL.iter().find(|(_, start)| name.starts_with(*start)).map(|(group, _)| *group);
    let (optional, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|(name, _)| group(name).is_some());
    let manifest: Value = files.iter().map(|(name, bytes)| entry(name, bytes)).collect();
    let optional: Value = optional
        .iter()
        .map(|(name, bytes)| {
            let mut file = entry(name, bytes);
            file["group"] = Value::from(group(name));
            file
        })
        .collect();
    let languages = languages(dir)?;
    let languages: Value = languages
        .iter()
        .map(|(id, name, bytes)| {
            let mut language = entry(name, bytes);
            language["id"] = Value::from(id.as_str());
            language
        })
        .collect();
    let digest = sha256(format!("{manifest}{languages}{optional}").as_bytes());
    let version = format!("{}-{}", env!("CARGO_PKG_VERSION"), digest.get(..16).unwrap_or(&digest));
    let template = template(root)?;
    let sw = render(&template, &version, &manifest, &languages, &optional)?;
    std::fs::write(dir.join(SW), sw).map_err(|e| format!("{}: {e}", dir.join(SW).display()))?;
    let build = json!({ "version": version, "files": manifest, "languages": languages, "optional": optional }).to_string();
    std::fs::write(dir.join(BUILD), build).map_err(|e| format!("{}: {e}", dir.join(BUILD).display()))?;
    Ok((version, files.len()))
}

/// Write `dir/sw.js` as the worker that keeps nothing and retires a kept release build.
pub fn retire(root: &Path, dir: &Path) -> Result<(), String> {
    let template = template(root)?;
    let sw = render(&template, RETIRE_VERSION, &json!([]), &json!([]), &json!([]))?;
    std::fs::write(dir.join(SW), sw).map_err(|e| format!("{}: {e}", dir.join(SW).display()))
}

fn template(root: &Path) -> Result<String, String> {
    let path = root.join("apps/solidcraft-web").join(SW);
    std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The language files of the site in `dir`, as (language id, URL path relative to `dir`, contents),
/// sorted; none when it has none.
fn languages(dir: &Path) -> Result<Vec<(String, String, Vec<u8>)>, String> {
    let folder = dir.join(LANGUAGES);
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))? {
        let path = e.map_err(|e| format!("{}: {e}", folder.display()))?.path();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let Some((id, _)) = name.strip_suffix(solidcraft_ui_text::LANGUAGE_FILE_EXTENSION).and_then(|n| n.rsplit_once('-')) else { continue };
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.push((id.to_string(), format!("{LANGUAGES}{name}"), bytes));
    }
    out.sort();
    Ok(out)
}

/// Every file under `dir` (but `sw.js`, `build.json`, UNLISTED, LANGUAGES, and ON_DEMAND ones) as (URL path relative to `dir`, contents), sorted.
fn list(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
        let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for e in rd {
            let e = e.map_err(|e| format!("{}: {e}", dir.display()))?;
            let name = format!("{prefix}{}", e.file_name().to_string_lossy());
            let p = e.path();
            if p.is_dir() {
                walk(&p, &format!("{name}/"), out)?;
            } else if name != SW
                && name != BUILD
                && !UNLISTED.contains(&name.as_str())
                && !name.starts_with(LANGUAGES)
                && !ON_DEMAND.iter().any(|p| name.starts_with(p))
            {
                out.push((name, std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out)?;
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Lower-case hex SHA-256, as the worker's `crypto.subtle.digest` check computes it.
fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The template with its marker line replaced by the version, the files, the language files, and the optional ones.
fn render(template: &str, version: &str, files: &Value, languages: &Value, optional: &Value) -> Result<String, String> {
    let build = format!("{MARKER} const VERSION = {}, FILES = {files}, LANGUAGES = {languages}, OPTIONAL = {optional};", Value::from(version));
    let mut found = false;
    let lines: Vec<&str> = template
        .lines()
        .map(|l| {
            if l.starts_with(MARKER) && !found {
                found = true;
                build.as_str()
            } else {
                l
            }
        })
        .collect();
    if !found {
        return Err(format!("web-offline: the {SW} template has no `{MARKER}` line"));
    }
    Ok(lines.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_replaces_the_marker_line_only() {
        let t = "// head\n/* @build */ const VERSION = \"dev\", FILES = [];\nconst X = 1;\n";
        let files = json!([{ "file": "a \"b\".js", "sha256": "00" }]);
        let out = render(t, "0.3.2-00ff", &files, &json!([]), &json!([])).unwrap_or_default();
        assert_eq!(
            out,
            "// head\n/* @build */ const VERSION = \"0.3.2-00ff\", FILES = [{\"file\":\"a \\\"b\\\".js\",\"sha256\":\"00\"}], LANGUAGES = [], OPTIONAL = [];\nconst X = 1;\n"
        );
        assert!(render("no marker\n", "v", &json!([]), &json!([]), &json!([])).is_err());
    }

    #[test]
    fn the_template_has_the_marker() {
        let t = std::fs::read_to_string(crate::root().join("apps/solidcraft-web").join(SW)).unwrap_or_default();
        assert!(
            render(&t, "v", &json!(["x"]), &json!(["y"]), &json!(["z"]))
                .is_ok_and(|s| s.contains("FILES = [\"x\"], LANGUAGES = [\"y\"], OPTIONAL = [\"z\"];"))
        );
    }

    #[test]
    fn sha256_is_lower_case_hex() {
        // FIPS 180-2's "abc" example.
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn generate_lists_every_file_with_its_digest() {
        let dir = std::env::temp_dir().join(format!("solidcraft-web-offline-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ok = std::fs::create_dir_all(dir.join("snippets"))
            .and_then(|()| std::fs::create_dir_all(dir.join("fonts")))
            .and_then(|()| std::fs::create_dir_all(dir.join("languages")))
            .and_then(|()| std::fs::write(dir.join("fonts/big.ttf"), "on demand"))
            .and_then(|()| std::fs::write(dir.join("languages/pt-BR-0011223344556677.lang"), "abc"))
            .and_then(|()| std::fs::write(dir.join("index.html"), "<html>"))
            .and_then(|()| std::fs::write(dir.join("snippets/a.js"), "abc"))
            .and_then(|()| std::fs::write(dir.join(SW), "old"));
        assert!(ok.is_ok());
        let (version, n) = generate(&crate::root(), &dir).unwrap_or_default();
        let build: Value = std::fs::read(dir.join(BUILD)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(n, 2, "on-demand files aren't listed");
        assert_eq!(build["version"], version.as_str());
        assert_eq!(build["files"][1], json!({ "file": "snippets/a.js", "sha256": sha256(b"abc"), "size": 3 }));
        assert_eq!(build["files"][0]["file"], "index.html");
        let language = json!({ "id": "pt-BR", "file": "languages/pt-BR-0011223344556677.lang", "sha256": sha256(b"abc"), "size": 3 });
        assert_eq!(build["languages"], json!([language]));
    }

    /// What only some visits use is listed apart by group, and the link preview nowhere.
    #[test]
    fn the_plugin_runtime_and_the_cats_drawing_are_not_in_the_first_download() {
        let dir = std::env::temp_dir().join(format!("solidcraft-web-optional-unit-{}", std::process::id()));
        for folder in ["cat", "plugin-runtime"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let optional = ["cat/cat-atlas-00.webp", "cat/cat-mask-00.webp", "plugin-runtime/tool.wasm"];
        for file in ["index.html", "link-preview.png", "cat/catbowl-00.png", "cat/pet-me-frames-00.png"].iter().chain(&optional) {
            std::fs::write(dir.join(file), file).unwrap();
        }
        generate(&crate::root(), &dir).unwrap();
        let build: Value = serde_json::from_slice(&std::fs::read(dir.join(BUILD)).unwrap()).unwrap();
        let sw = std::fs::read_to_string(dir.join(SW)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let names = |list: &str| build[list].as_array().unwrap().iter().map(|f| f["file"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(names("files"), ["cat/catbowl-00.png", "cat/pet-me-frames-00.png", "index.html"]);
        assert_eq!(names("optional"), optional);
        let groups: Vec<_> = build["optional"].as_array().unwrap().iter().map(|f| f["group"].as_str().unwrap()).collect();
        assert_eq!(groups, ["cat", "cat", "plugins"]);
        assert!(sw.contains(&format!("OPTIONAL = {};", build["optional"])) && !sw.contains("link-preview.png"));
    }

    /// Every language but English gets one file, named as the program names it; a file an earlier
    /// build left goes. A program built from other catalogs is refused.
    #[test]
    fn each_language_the_program_asks_for_is_beside_the_page() {
        let dir = std::env::temp_dir().join(format!("solidcraft-web-languages-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("languages")).unwrap();
        std::fs::write(dir.join("languages/de-0011223344556677.lang"), "old").unwrap();
        write_languages(&crate::root(), &dir).unwrap();
        let written = languages(&dir).unwrap();
        let mut ids: Vec<&str> = written.iter().map(|(id, ..)| id.as_str()).collect();
        let mut expected: Vec<String> = std::fs::read_dir(crate::root().join("assets/locales"))
            .unwrap()
            .filter_map(|e| Some(e.unwrap().file_name().to_str()?.strip_suffix(".json")?.to_string()))
            .filter(|id| id != "en")
            .chain(["sr-Latn".to_string()])
            .collect();
        ids.sort();
        expected.sort();
        assert_eq!(ids, expected);

        let program: Vec<u8> = written.iter().flat_map(|(_, name, _)| name.bytes()).collect();
        std::fs::write(dir.join("solidcraft-web-00_bg.wasm"), &program).unwrap();
        write_languages(&crate::root(), &dir).unwrap();
        std::fs::write(dir.join("solidcraft-web-00_bg.wasm"), &program[30..]).unwrap();
        let refused = write_languages(&crate::root(), &dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(refused.unwrap_err().contains("built from other message catalogs"));
    }

    #[test]
    fn the_programs_linked_ahead_are_kept_offline() {
        let page = std::fs::read_to_string(crate::root().join("apps/solidcraft-web/index.html")).unwrap();
        assert!(page.contains(r#"rel="copy-file" href="programs-ahead.js""#), "the site has the worker");
        let dir = std::env::temp_dir().join(format!("solidcraft-web-programs-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for file in ["index.html", "programs-ahead.js", "programs-ahead.json"] {
            std::fs::write(dir.join(file), file).unwrap();
        }
        let files = list(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let names: Vec<String> = files.unwrap().into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["index.html", "programs-ahead.js", "programs-ahead.json"]);
    }

    #[test]
    fn the_release_web_build_uses_the_smaller_download_profile() {
        let read = |path: &str| std::fs::read_to_string(crate::root().join(path)).unwrap();
        let page = read("apps/solidcraft-web/index.html");
        // One wasm: the app, which also runs the Forms compute worker (compute-worker.js).
        let links: Vec<&str> = page.lines().filter(|line| line.contains("data-trunk rel=\"rust\"")).collect();
        assert_eq!(links.len(), 1, "{links:?}");
        for link in links {
            assert!(link.contains("data-cargo-profile-release=\"web-release\""), "{link}");
        }

        let manifest: toml::Table = read("Cargo.toml").parse().unwrap();
        let web = &manifest["profile"]["web-release"];
        assert_eq!(web["inherits"].as_str(), Some("release"));
        assert_eq!(web["opt-level"].as_str(), Some("s"));
        // Geometry, the sketch solver and drawing stay optimised for speed.
        for name in ["solidcore", "solidcraft-kernel", "solidcraft-sketch", "solidcraft-render"] {
            assert_eq!(web["package"][name]["opt-level"].as_integer(), Some(3), "{name}");
        }
    }
}
