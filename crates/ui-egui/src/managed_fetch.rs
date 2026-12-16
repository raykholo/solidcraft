<<<<<<< HEAD
//! Shared pinned managed downloads. Blocking: use only on workers.
use sha2::{Digest, Sha256};

pub fn cache_path(kind: &str, sha256: &str) -> Option<std::path::PathBuf> {
    if !valid_hash(sha256) || kind.is_empty() || !kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(std::path::PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|p| std::path::PathBuf::from(p).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| std::path::PathBuf::from(p).join(".config")))
    }?;
    Some(base.join("solidcraft").join("managed").join(kind).join(sha256))
}

pub(crate) fn valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn verify(bytes: &[u8], hash: &str, max: usize) -> Result<(), String> {
    if bytes.len() > max {
        return Err("download exceeds the size limit".into());
    }
    if !valid_hash(hash) || format!("{:x}", Sha256::digest(bytes)) != hash {
        return Err("SHA-256 mismatch".into());
    }
    Ok(())
}

pub fn fetch_pinned(url: &str, sha256: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") || url.len() > 8192 || !valid_hash(sha256) {
        return Err("expected HTTPS and a lowercase SHA-256".into());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = cache_path("downloads", sha256).ok_or("no configuration directory")?;
        let parent = path.parent().ok_or("no cache directory")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        // Unique staging files prevent simultaneous sections from sharing an incomplete body.
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
        let temp = parent.join(format!(".download-{}-{stamp}", std::process::id()));
        let result = (|| {
            let bytes = download_https(url, sha256, max_bytes)?;
            solidcraft_io::safe_write::write_atomic(&temp, &bytes, false).map_err(|e| e.to_string())?;
            let bytes = std::fs::read(&temp).map_err(|e| e.to_string())?;
            verify(&bytes, sha256, max_bytes)?;
            solidcraft_io::safe_write::write_atomic(&path, &bytes, false).map_err(|e| e.to_string())?;
            Ok(bytes)
        })();
        let _ = std::fs::remove_file(temp);
        result
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = max_bytes;
        Err("managed downloads require the desktop app".into())
    }
}

pub fn notify_managed_failure(app: &mut crate::SolveApp, reason: impl AsRef<str>) {
    app.set_status(crate::tr!("managed.update_failed", reason = reason.as_ref()), true);
}

#[cfg(not(target_arch = "wasm32"))]
fn download_https(url: &str, sha256: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") || url.len() > 8192 {
        return Err("managed URL must use https".into());
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (sha256, max_bytes);
        Err("managed downloads require the desktop app".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Read;
        use std::process::{Command, Stdio};
        let mut child = Command::new("curl")
            .args([
                "--fail",
                "--silent",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-time",
                "60",
                "--max-redirs",
                "5",
                "--url",
                url,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        let read = child
            .stdout
            .take()
            .ok_or_else(|| "download pipe unavailable".to_string())
            .and_then(|out| out.take(max_bytes.saturating_add(1) as u64).read_to_end(&mut bytes).map_err(|e| e.to_string()));
        if read.is_err() || bytes.len() > max_bytes {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        read?;
        verify(&bytes, sha256, max_bytes)?;
        if !status.success() {
            return Err("managed download failed".into());
        }
        Ok(bytes)
    }
}
||||||| merged common ancestors
=======
//! Shared blocking transport for managed configuration and its pinned assets.
//! Call fetch functions on a worker thread, never from the window thread.

use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// Fetch bytes over HTTPS, following only HTTPS redirects and enforcing the body limit.
/// Raw GitHub files are served as text/plain, which is intentionally accepted.
pub fn fetch_https(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") || url.chars().any(char::is_control) {
        return Err("managed URL must use HTTPS".into());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        solidcraft_engine::plugin::github_http::get_capped(url, max_bytes).map_err(|e| format!("{e:?}"))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = max_bytes;
        Err("managed downloads require the desktop app".into())
    }
}

fn valid_digest(sha256: &str) -> bool {
    sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Download and verify a pinned asset. A malformed or uppercase digest is refused.
pub fn fetch_pinned(url: &str, sha256: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    if !valid_digest(sha256) {
        return Err("expected a lowercase SHA-256 digest".into());
    }
    let bytes = fetch_https(url, max_bytes)?;
    verify_digest(&bytes, sha256)?;
    Ok(bytes)
}

/// Verify cached bytes as well as downloaded bytes before using an asset.
pub fn verify_digest(bytes: &[u8], sha256: &str) -> Result<(), String> {
    if !valid_digest(sha256) || format!("{:x}", Sha256::digest(bytes)) != sha256 {
        return Err("managed file SHA-256 does not match".into());
    }
    Ok(())
}

/// A cache entry below the app's configuration directory. Both components are validated so
/// neither a remote document nor another caller can escape the managed cache.
pub fn cache_path(kind: &str, sha256: &str) -> Option<PathBuf> {
    if kind.is_empty() || !kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') || !valid_digest(sha256) {
        return None;
    }
    solidcraft_engine::plugin::user_storage::settings_dir().map(|dir| dir.join("managed").join(kind).join(sha256))
}

/// The shared, persistent notice path used by every managed download.
pub fn notify_managed_failure(app: &mut crate::SolveApp, reason: &str) {
    let text = crate::tr!(app, "managed.update_failed", reason = reason).to_string();
    app.set_localized_status_sticky(text);
}
>>>>>>> fork/managed-config-doc
