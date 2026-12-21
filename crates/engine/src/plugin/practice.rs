//! Trusted, window-local handoff of practice designs. Never saved in a design.
use super::*;
use std::sync::{Arc, Mutex};

pub struct OpenPractice {
    pub plugin: String,
    pub session: Session,
}

/// Authority supplied by an interactive host, never by command parameters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PracticeHost;

/// A request travels with a candidate session and is consumed only after adoption.
#[derive(Clone)]
pub struct PendingPractice(Arc<Mutex<Option<OpenPractice>>>);
impl std::fmt::Debug for PendingPractice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PendingPractice")
    }
}
impl PartialEq for PendingPractice {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl PendingPractice {
    pub(super) fn new(request: OpenPractice) -> Self {
        Self(Arc::new(Mutex::new(Some(request))))
    }
    pub fn take(&self) -> Option<OpenPractice> {
        self.0.lock().ok()?.take()
    }
}

pub(super) fn create(host: &mut SolidCraftHost, source: Option<&str>) -> craft_plugin::Result<String> {
    let refuse = |reason: &str| HostError::PermissionDenied { permission: reason.into() };
    if host.session.plugin_state.practice_host.is_none()
        || host.session.plugin_state.listener_design.is_some()
        || host.session.plugin_state.workspace_hook
    {
        return Err(refuse("practice tabs need an explicit interactive entry"));
    }
    let id = host.session.plugin_state.ui_caller.clone().ok_or_else(|| refuse("practice tabs need an authenticated plugin"))?;
    let folder = host.session.plugin_state.packages.get(&id).cloned().ok_or_else(|| refuse("practice package is unavailable"))?;
    let package = with_installed(&host.session, &folder, || read_package(&folder)).map_err(|e| refuse(&e.to_string()))?;
    if package.manifest.id != id
        || host.session.plugin_state.grants.get(&id).and_then(|grant| grant.package_hash.as_deref()) != Some(package.approval.as_str())
    {
        return Err(refuse("practice package changed since approval"));
    }
    let manifest = package.manifest;
    let mut doc = if let Some(source) = source {
        let expected = manifest.practice_designs.get(source).ok_or_else(|| refuse("practice source is not declared in the approved package"))?;
        let path = Path::new(source);
        if path.components().any(|part| !matches!(part, std::path::Component::Normal(_))) || source.is_empty() {
            return Err(refuse("practice source must be a file inside the plugin package"));
        }
        let root = std::fs::canonicalize(&folder).map_err(|e| refuse(&e.to_string()))?;
        let file = std::fs::canonicalize(root.join(path)).map_err(|e| refuse(&e.to_string()))?;
        if !file.starts_with(&root) {
            return Err(refuse("practice source leaves the plugin package"));
        }
        let bytes = with_installed(&host.session, &folder, || {
            solidcraft_io::vfs::read(&file.to_string_lossy(), 64 * 1024 * 1024).map_err(|e| error(e.to_string()))
        })
        .map_err(|e| refuse(&e.to_string()))?;
        use sha2::Digest;
        let actual = format!("{:x}", sha2::Sha256::digest(&bytes));
        if &actual != expected {
            return Err(refuse("practice source differs from the approved package"));
        }
        solidcraft_io::vfs::scoped(Some(Default::default()), || solidcraft_io::read_design(&bytes)).map_err(|e| refuse(&e.to_string()))?
    } else {
        solidcraft_doc::Document::default()
    };
    doc.name = manifest.name;
    let mut fresh = solidcraft_io::vfs::scoped(Some(Default::default()), || Session::opened_validating(doc, None, host.session.validation()));
    fresh.plugin_state = host.session.plugin_state.clone();
    fresh.plugin_state.pending_practice.clear();
    fresh.plugin_state.practice_owner = Some(id);
    fresh.disabled_plugins.clone_from(&host.session.disabled_plugins);
    fresh.plugin_limits.clone_from(&host.session.plugin_limits);
    let handle = fresh.document_id.clone();
    host.transaction = host.transaction.is_some().then(|| fresh.scratch());
    host.session = fresh;
    host.groups.clear();
    Ok(handle)
}
