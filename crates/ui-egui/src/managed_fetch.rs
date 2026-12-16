//! Shared pinned managed downloads. Blocking: use only on workers.
use sha2::{Digest, Sha256};

pub fn cache_path(kind: &str, sha256: &str) -> Option<std::path::PathBuf> {
    if !valid_hash(sha256) || kind.is_empty() || !kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return None;
    }
    solidcraft_engine::plugin::user_storage::settings_dir().map(|dir| dir.join("managed").join(kind).join(sha256))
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
            let bytes = fetch_https(url, max_bytes)?;
            verify(&bytes, sha256, max_bytes)?;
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

/// The shared, persistent notice path used by every managed download.
pub fn notify_managed_failure(app: &mut crate::SolveApp, reason: impl AsRef<str>) {
    let text = crate::tr!("managed.update_failed", reason = reason.as_ref()).to_string();
    app.set_localized_status_sticky(text);
}

/// Fetch bytes over HTTPS, following only HTTPS redirects and enforcing the body limit.
/// Raw GitHub files are served as text/plain, which is intentionally accepted.
pub fn fetch_https(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") || url.len() > 8192 || url.chars().any(char::is_control) {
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

/// Verify cached or downloaded bytes against a lowercase SHA-256 digest.
pub fn verify_digest(bytes: &[u8], sha256: &str) -> Result<(), String> {
    verify(bytes, sha256, usize::MAX)
}
