//! Plugin packages compiled into the app: the same files an installed package holds, kept in
//! memory instead of the plugins folder, so a plugin can be there on every platform, the browser
//! included. A host registers them once at start-up ([`register`]); the plugin reader, the shader
//! loader and the theme reader then take their files from here wherever the folder is one of ours
//! ([`folder`]). With nothing registered, which is every build but a host's own, none of it does
//! anything.
//!
//! Runtime packages are registered through `SolveApp::register_bundled_plugin`, which leaves
//! them disabled until approved.

use std::path::Path;
#[cfg(not(test))]
use std::sync::{Mutex, PoisonError};

/// The first part of a built-in package's folder. Not a path anywhere: the readers ask this module
/// before the file system.
const ROOT: &str = "<builtin>";

/// One package: its id and its files by their path inside the package folder.
#[derive(Clone, Copy)]
#[cfg_attr(not(feature = "cat"), allow(dead_code))]
pub(crate) struct Package {
    pub(crate) id: &'static str,
    pub(crate) files: &'static [(&'static str, &'static [u8])],
}

#[cfg(not(test))]
static PACKAGES: Mutex<Vec<Package>> = Mutex::new(Vec::new());

// Each test thread has its own, so a test that registers a package does not give it to the others.
#[cfg(test)]
thread_local! {
    static PACKAGES: std::cell::RefCell<Vec<Package>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Makes `package` installed for good. A second registration of the same id changes nothing.
pub(crate) fn register(package: Package) {
    #[cfg(not(test))]
    let mut packages = PACKAGES.lock().unwrap_or_else(PoisonError::into_inner);
    #[cfg(test)]
    let mut packages = PACKAGES.with(|packages| packages.borrow().clone());
    if !packages.iter().any(|known| known.id == package.id) {
        packages.push(package);
    }
    #[cfg(test)]
    PACKAGES.with(|known| *known.borrow_mut() = packages);
}

/// The registered packages, in the order they were registered.
pub(crate) fn packages() -> Vec<Package> {
    #[cfg(not(test))]
    {
        PACKAGES.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
    #[cfg(test)]
    {
        PACKAGES.with(|packages| packages.borrow().clone())
    }
}

/// The folder name a built-in package `id` is read through; its last part is the id, as an
/// installed package's folder is.
pub(crate) fn folder(id: &str) -> String {
    format!("{ROOT}/{id}")
}

/// The package a folder or a file in it belongs to, and the file's name in the package.
fn split(path: &Path) -> Option<(Package, String)> {
    let mut parts = path.components().map(|part| part.as_os_str().to_str());
    if parts.next()? != Some(ROOT) {
        return None;
    }
    let id = parts.next()??;
    let package = packages().into_iter().find(|package| package.id == id)?;
    let rest: Vec<&str> = parts.collect::<Option<_>>()?;
    Some((package, rest.join("/")))
}

/// A built-in package's manifest, read, and checked as an installed package's is.
pub(crate) fn manifest(id: &str) -> Result<solidcraft_engine::plugin::Manifest, String> {
    let dir = std::path::PathBuf::from(folder(id));
    if let Some(package) = solidcraft_engine::plugin::bundled::read(&dir.to_string_lossy()) {
        return Ok(package.manifest);
    }
    let Some(bytes) = read(&dir.join("plugin.json"), solidcraft_engine::plugin::MAX_MANIFEST_BYTES) else {
        return Err("not a built-in package".into());
    };
    let bytes = bytes.map_err(|e| format!("plugin.json: {e}"))?;
    solidcraft_engine::plugin::parse_package_manifest(&bytes, id, &dir).map_err(|e| e.to_string())
}

/// Whether `path` is a built-in package's folder, or a file in one.
pub(crate) fn owns(path: &Path) -> bool {
    path.components().next().and_then(|part| part.as_os_str().to_str()) == Some(ROOT)
}

/// The bytes of the file `path` names inside a built-in package: `None` when the path is not in one,
/// an error when it is but holds no such file or one over `max` bytes.
pub(crate) fn read(path: &Path, max: usize) -> Option<Result<Vec<u8>, String>> {
    if !owns(path) {
        return None;
    }
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let Some((package, file)) = split(path) else { return Some(Err(format!("{name}: not in a built-in package"))) };
    let bytes = package.files.iter().find(|(known, _)| *known == file).map(|(_, bytes)| *bytes);
    // The cat's pictures are kept apart from its other files: the browser gets them after it starts.
    #[cfg(feature = "cat")]
    let bytes = bytes.or_else(|| crate::cat_overlay::picture(package.id, &file));
    let Some(bytes) = bytes else { return Some(Err(format!("{name}: no such file"))) };
    if bytes.len() > max {
        return Some(Err(format!("{name}: larger than {} KiB", max / 1024)));
    }
    Some(Ok(bytes.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &[(&str, &[u8])] = &[("plugin.json", b"{}"), ("a/b.txt", b"hello")];

    fn registered() {
        register(Package { id: "built-in-test", files: FILES });
    }

    #[test]
    fn a_registered_package_reads_its_files_and_nothing_else() {
        registered();
        let dir = folder("built-in-test");
        assert!(owns(Path::new(&dir)));
        assert_eq!(read(&Path::new(&dir).join("plugin.json"), 1024), Some(Ok(b"{}".to_vec())));
        assert_eq!(read(&Path::new(&dir).join("a").join("b.txt"), 1024), Some(Ok(b"hello".to_vec())));
        assert!(read(&Path::new(&dir).join("missing"), 1024).is_some_and(|r| r.is_err()));
        assert!(read(&Path::new(&dir).join("a/b.txt"), 2).is_some_and(|r| r.is_err()), "a file over the limit is refused");
        assert!(read(&Path::new(&folder("absent")).join("plugin.json"), 1024).is_some_and(|r| r.is_err()));
    }

    #[test]
    fn a_path_outside_the_built_ins_is_not_theirs() {
        registered();
        assert!(!owns(Path::new("/home/a/plugins/built-in-test")));
        assert_eq!(read(Path::new("/home/a/plugins/built-in-test/plugin.json"), 1024), None);
    }
}
