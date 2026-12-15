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
