//! Trusted packages embedded by an application. Registration never grants execution authority.
use super::*;
use std::sync::{Mutex, PoisonError};

static PACKAGES: Mutex<BTreeMap<String, Package>> = Mutex::new(BTreeMap::new());

/// Register the exact files of an embedded package. The returned folder can be inspected and
/// executed through ordinary plugin commands. Consent and limit checks still apply.
/// Files pass the checks for installed manifests and layouts. Paths and component sizes are checked.
/// Registering a different package with an existing id is refused.
pub fn register(id: &str, files: &[(&str, &[u8])]) -> Result<String> {
    let mut seen = BTreeSet::new();
    let mut total = 0usize;
    if files.len() > install::LIMITS.max_entries {
        return Err(error("too many bundled package files"));
    }
    for (path, bytes) in files {
        solidcraft_io::safe_zip::checked_path(path).map_err(error)?;
        if !seen.insert(*path) {
            return Err(error("duplicate bundled package file"));
        }
        if bytes.len() as u64 > install::LIMITS.max_entry_bytes {
            return Err(error("bundled file exceeds the archive entry limit"));
        }
        total = total.checked_add(bytes.len()).ok_or_else(|| error("bundled package is too large"))?;
        if total as u64 > install::LIMITS.max_total_bytes {
            return Err(error("bundled package exceeds the archive size limit"));
        }
    }
    let files = files.iter().map(|(path, bytes)| solidcraft_io::safe_zip::File { path: (*path).into(), bytes: bytes.to_vec() }).collect();
    let unpacked = install::from_files(files, String::new()).map_err(|e| error(e.to_string()))?;
    if unpacked.manifest.id != id {
        return Err(error("bundled package id does not match its manifest"));
    }
    let folder = format!("<builtin>/{id}");
    let text = unpacked.files.iter().find(|file| file.path == "plugin.json").ok_or_else(|| error("missing plugin.json"))?;
    let requested_limits = serde_json::from_slice::<Value>(&text.bytes).ok().and_then(|value| value.pointer("/runtime/limits").cloned());
    let component = match unpacked.manifest.runtime.as_ref() {
        Some(runtime) => unpacked
            .files
            .iter()
            .find(|file| file.path == runtime.module)
            .map(|file| file.bytes.clone())
            .ok_or_else(|| error("missing bundled component"))?,
        None => Vec::new(),
    };
    let mut packages = PACKAGES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = packages.get(&folder) {
        if known.approval != unpacked.approval {
            return Err(error("a different bundled package already uses this id"));
        }
        return Ok(folder);
    }
    if packages.len() >= 256 {
        return Err(error("at most 256 bundled packages"));
    }
    packages.insert(folder.clone(), Package { requested_limits, manifest: unpacked.manifest, approval: unpacked.approval, component });
    Ok(folder)
}

/// Look up a registered package without reading the filesystem or granting permissions.
pub fn read(folder: &str) -> Option<Package> {
    PACKAGES.lock().unwrap_or_else(PoisonError::into_inner).get(folder).cloned()
}
