//! Links the browser build with an 8 MiB stack: solidcore's kernel algorithms (subdivision,
//! intersection, filleting) recurse legitimately, and wasm has no guard page to catch an
//! overflow (solidcore's README recommends 8 MiB). Also stamps the commit and build date the app
//! reports (`build_stamp`, shared with the CLI).

#[path = "../solidcraft-cli/build_stamp.rs"]
mod build_stamp;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    bundled_plugins()?;
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../solidcraft-cli/build_stamp.rs");
    build_stamp::stamp();
    if std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "wasm32") {
        println!("cargo:rustc-link-arg=-zstack-size=8388608");
    }
    Ok(())
}

// Host-selected archives stay outside the source tree and use ordinary installation validation.
fn bundled_plugins() -> Result<(), Box<dyn std::error::Error>> {
    use std::{env, fs, io::Read, path::PathBuf};
    println!("cargo:rerun-if-env-changed=SOLIDCRAFT_WEB_BUNDLED_PLUGINS");
    let mut source = String::from("const BUILD_BUNDLED_PLUGINS: &[BundledPlugin] = &[\n");
    if let Some(directory) = env::var_os("SOLIDCRAFT_WEB_BUNDLED_PLUGINS") {
        println!("cargo:rerun-if-changed={}", PathBuf::from(&directory).display());
        let mut paths = fs::read_dir(directory)?.map(|entry| entry.map(|entry| entry.path())).collect::<Result<Vec<_>, _>>()?;
        paths.sort();
        for path in paths.into_iter().filter(|path| path.extension().is_some_and(|ext| ext == "zip")) {
            let mut archive = zip::ZipArchive::new(fs::File::open(&path)?)?;
            if archive.len() > 4096 {
                return Err("too many bundled files".into());
            }
            let mut files = Vec::new();
            let mut total = 0usize;
            for index in 0..archive.len() {
                let file = archive.by_index(index)?;
                if file.is_dir() {
                    continue;
                }
                let name = file.name()?.into_owned();
                let mut bytes = Vec::new();
                file.take(64 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
                total = total.checked_add(bytes.len()).ok_or("bundle size overflow")?;
                if total > 64 * 1024 * 1024 {
                    return Err("bundled package exceeds 64 MiB".into());
                }
                files.push((name, bytes));
            }
            let manifest = files.iter().find(|(name, _)| name == "plugin.json").ok_or("bundle missing plugin.json")?;
            let manifest: serde_json::Value = serde_json::from_slice(&manifest.1)?;
            let id = manifest.get("id").and_then(|id| id.as_str()).ok_or("bundle missing id")?;
            source.push_str(&format!("BundledPlugin {{ id: {id:?}, files: &["));
            for (name, bytes) in &files {
                source.push_str(&format!("({name:?}, &{bytes:?}),"));
            }
            source.push_str("] },\n");
        }
    }
    source.push_str("];\n");
    fs::write(PathBuf::from(env::var("OUT_DIR")?).join("bundled_plugins.rs"), source)?;
    Ok(())
}
