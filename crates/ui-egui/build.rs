//! One test per UI scenario file (`tests/scenarios/*.json`), so adding a scenario needs no Rust
//! edit, the merged locale catalogs and the built-in keyboard profiles (`keyboard-profiles/*.json`).
//! The commit and build date Help › About shows are stamped by each program (apps/solidcraft-cli/
//! build_stamp.rs) and handed to `help::set_build`, so a new commit does not rebuild this crate.
// A build script reports to cargo on stderr; nothing else reads it (see print_stderr in Cargo.toml).
#![allow(clippy::print_stderr)]

mod catalogs;
mod package_inputs;

fn main() {
    if let Err(error) = package_inputs::prepare() {
        println!("cargo::warning=package inputs: {error}");
        std::process::exit(1);
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=catalogs.rs");
    scenario_tests();
    if let Err(e) = merged_locales() {
        eprintln!("locales: {e}");
        std::process::exit(1);
    }
    if let Err(e) = keyboard_profiles() {
        eprintln!("keyboard profiles: {e}");
        std::process::exit(1);
    }
    if std::env::var_os("CARGO_FEATURE_CAT").is_some()
        && let Err(e) = cat_pictures()
    {
        eprintln!("cat pictures: {e}");
        std::process::exit(1);
    }
}

/// `$OUT_DIR/cat_pictures.rs`: `BESIDE` and `PICTURES` for src/cat_pictures.rs, from the list in
/// `assets/cat/web-pictures.txt`. SolidCat's browser build gets each picture's name beside the page
/// (scripts/solidcat-web-pictures.py writes the file) and its hash; every other build its bytes too.
/// Where the list gives a WebP, that is the browser's picture.
fn cat_pictures() -> Result<(), String> {
    use sha2::Digest;
    let is = |name: &str, value: &str| std::env::var(name).is_ok_and(|v| v == value);
    let beside = is("CARGO_CFG_TARGET_ARCH", "wasm32") && std::env::var_os("CARGO_FEATURE_SOLIDCAT").is_some();
    let here = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?);
    let list = here.join("assets/cat/web-pictures.txt");
    println!("cargo:rerun-if-changed={}", list.display());
    let text = std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    let mut out = format!("const BESIDE: bool = {beside};\n/// The pictures.\npub static PICTURES: &[Picture] = &[\n");
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let read = |file: &str| {
            let path = here.join("../..").join(file);
            println!("cargo:rerun-if-changed={}", path.display());
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let sha256: String = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
            Ok::<_, String>((path, bytes, sha256))
        };
        let mut fields = line.split_whitespace();
        let png = fields.next().unwrap_or(line);
        let (mut path, mut bytes, mut sha256) = read(png)?;
        let name = png.rsplit('/').next().unwrap_or(png);
        let stem = name.strip_suffix(".png").ok_or_else(|| format!("{line}: not a PNG"))?;
        let mut extension = "png";
        if let Some(webp) = fields.next().filter(|_| beside) {
            if fields.next() != Some(sha256.as_str()) {
                return Err(format!("{webp} was made from another {png}: make it again as {} says", list.display()));
            }
            (path, bytes, sha256) = read(webp)?;
            extension = "webp";
        }
        let file = format!("cat/{stem}-{}.{extension}", sha256.get(..16).unwrap_or(&sha256));
        let inside = if beside { "None".to_owned() } else { format!("Some(include_bytes!({:?}))", path.display().to_string()) };
        out += &format!("    Picture {{ name: {name:?}, file: {file:?}, sha256: {sha256:?}, size: {}, inside: {inside} }},\n", bytes.len());
    }
    out += "];\n";
    let dest = std::path::Path::new(&std::env::var("OUT_DIR").map_err(|e| e.to_string())?).join("cat_pictures.rs");
    std::fs::write(dest, out).map_err(|e| e.to_string())
}

/// `$OUT_DIR/keyboard_profiles.rs`: `BUILTIN`, `(id, JSON text)` for each file in
/// `keyboard-profiles/`, sorted by id, so adding a profile needs no Rust edit (#15302). Each file
/// says where its keys come from on a `"provenance"` line, kept beside its generated entry.
fn keyboard_profiles() -> Result<(), String> {
    let dir = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?).join("keyboard-profiles");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut out = String::from("/// The keyboard profiles shipped with SolidCraft.\npub const BUILTIN: &[(&str, &str)] = &[\n");
    for path in files {
        let id = path.file_stem().and_then(|s| s.to_str()).ok_or("profile file name is not UTF-8")?;
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let provenance = text
            .lines()
            .find(|line| line.trim_start().starts_with("\"provenance\":"))
            .ok_or_else(|| format!("{}: missing provenance", path.display()))?;
        out += &format!("    ({id:?}, include_str!({:?})), // {}\n", path.display().to_string(), provenance.trim());
    }
    out += "];\n";
    let dest = std::path::Path::new(&std::env::var("OUT_DIR").map_err(|e| e.to_string())?).join("keyboard_profiles.rs");
    std::fs::write(dest, out).map_err(|e| e.to_string())
}

/// What the app embeds of the message catalogs ([`catalogs::merged`]), in `$OUT_DIR/locales`:
/// `<id>.json`, which the tests and the English catalog read; `<id>.tbl.z`, the table each catalog
/// but the browser build's is read from; and for each language but English `<id>.lang`, its file
/// beside the web page, and `<id>.name`, that file's name, which the browser build embeds instead of
/// the table. `cargo xtask web-offline` makes the same files from the same sources.
fn merged_locales() -> Result<(), String> {
    let catalogs = catalogs::merged(std::path::Path::new("../.."), &mut |path| println!("cargo:rerun-if-changed={}", path.display()))?;
    let out = std::path::Path::new(&std::env::var("OUT_DIR").map_err(|e| e.to_string())?).join("locales");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let write = |name: String, bytes: &[u8]| std::fs::write(out.join(&name), bytes).map_err(|e| format!("{name}: {e}"));
    for packed in catalogs::pack(&catalogs)? {
        let id = &packed.id;
        write(format!("{id}.tbl.z"), &packed.shown)?;
        if let Some(file) = &packed.file {
            write(format!("{id}.lang"), &file.bytes)?;
            write(format!("{id}.name"), file.name.as_bytes())?;
        }
    }
    for (id, catalog) in catalogs {
        let text = serde_json::to_string(&catalog).map_err(|e| e.to_string())?;
        write(format!("{id}.json"), text.as_bytes())?;
    }
    Ok(())
}

/// `$OUT_DIR/scenario_tests.rs`: a `#[test]` per scenario file, named after it; a scenario with
/// a `{"pending": "why"}` step is `#[ignore]`d with that reason (it waits for a fix).
fn scenario_tests() {
    let dir = std::path::Path::new("tests/scenarios");
    println!("cargo:rerun-if-changed=tests/scenarios");
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect())
        .unwrap_or_default();
    files.sort();
    let mut out = String::new();
    for f in files {
        let Some(stem) = f.file_stem().and_then(|s| s.to_str()) else { continue };
        let mut name: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
        if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            name.insert_str(0, "s_");
        }
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        let pending = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.as_array().and_then(|a| a.iter().find_map(|s| s.get("pending").map(|p| p.as_str().unwrap_or("pending").to_string()))));
        if let Some(why) = pending {
            out += &format!("#[test]\n#[ignore = {why:?}]\nfn {name}() {{\n    run({stem:?});\n}}\n\n");
        } else {
            out += &format!("#[test]\nfn {name}() {{\n    run({stem:?});\n}}\n\n");
        }
    }
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap_or_else(|_| ".".into())).join("scenario_tests.rs");
    let _ = std::fs::write(path, out);
}
