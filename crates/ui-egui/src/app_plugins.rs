//! Plugin state the app keeps between frames ([`crate::SolveApp::plugins`]).
//!
//! New plugin state goes here rather than on `SolveApp`: one field, in alphabetical order, of a
//! type with a `Default`. That way it needs no line in `SolveApp::new`, and plugin PRs don't all
//! add their fields at the same spot.

/// Plugin state the app keeps between frames.
#[derive(Default)]
pub(crate) struct State {
    /// Design-change notifications for plugins ([`crate::plugin_events`]).
    pub(crate) events: crate::plugin_events::State,
    /// Set by the desktop app ([`crate::SolveApp::share_plugin_grants`]): the approved plugin grants
    /// are kept in the plugins folder's grant store too, shared with the command line and headless MCP.
    pub(crate) grant_store: Option<solidcraft_engine::plugin::grant_store::Synced>,
    /// Most recent completed inspection per session and package, ordered by request.
    pub(crate) inspection_versions: std::collections::BTreeMap<(u64, String), usize>,
}

impl crate::SolveApp {
    /// Add a package embedded by the host application. This never approves its permissions or
    /// runs its component. A new executable package stays off until the ordinary consent flow
    /// approves the exact package hash. Call before the first plugin inventory is displayed.
    pub fn register_bundled_plugin(&mut self, id: &'static str, files: &'static [(&'static str, &'static [u8])]) -> Result<(), String> {
        let folder = solidcraft_engine::plugin::bundled::register(id, files).map_err(|error| error.to_string())?;
        let package = solidcraft_engine::plugin::read_package(&folder).map_err(|error| error.to_string())?;
        if package.manifest.runtime.is_some()
            && !self.preferences.plugin_grants.get(id).is_some_and(|grants| grants.package_hash.as_deref() == Some(package.approval.as_str()))
        {
            self.preferences.disabled_plugins.insert(id.into());
            self.session.disabled_plugins.insert(id.into());
        }
        #[cfg(target_arch = "wasm32")]
        if package.manifest.runtime.is_some() {
            let archive = solidcraft_engine::io::safe_zip::write(files).map_err(|error| error.to_string())?;
            solidcraft_engine::io::vfs::insert(&format!("/bundled-install/{id}.zip"), archive);
        }
        crate::builtin_plugins::register(crate::builtin_plugins::Package { id, files });
        self.session.plugin_state.packages.entry(id.into()).or_insert(folder);
        self.plugin_menu.loaded = false;
        Ok(())
    }
}

impl crate::SolveApp {
    /// Refresh installed plugin declarations after the browser restores its origin storage.
    pub fn refresh_plugin_inventory(&mut self) {
        crate::plugin_slots::invalidate(self);
        crate::plugin_menu::ensure_listed(self);
    }
}
