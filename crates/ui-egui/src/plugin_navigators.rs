//! View navigators from packages (`navigators@0.1`, RFC 0017 Amendment 1), offered as
//! `plugin:<package-id>/<navigator-id>` after Signed axes and Custom.
//!
//! A package's navigators are read when the packages change and not before: a `.json` file or a
//! `.sc` design is read once, on a worker thread, into the snapshot the Custom navigator's picker
//! makes, and kept until the package (its manifest and component hash) changes. A navigator that
//! can't be read is not offered; the reason goes to the log and to the package's card. When the
//! chosen navigator's package is turned off, removed or unreadable, the signed axes are drawn and
//! the status bar says so once.
//!
//! A package may offer one navigator the first time it is turned on in a window ([`turned_on`]):
//! a small panel shows it drawn as it would be, with **Use this navigator** and **Not now**
//! ([`show`]). Either answer ends the offer for that package for good ([`Prefs::navigator_offered`]),
//! until the package is removed. Nothing here runs for a headless install.
//!
//! [`Prefs::navigator_offered`]: crate::prefs::Prefs

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use serde_json::json;
use solidcraft_engine::navigator::Loaded;
use solidcraft_engine::plugin::navigator::NavigatorDecl;

use crate::SolveApp;
use crate::prefs::NavigatorStyle;
use crate::ui_kit;

/// A navigator's reading: its package's id and approval hash, and its own id. A package that
/// changes has another hash, so its navigators are read again.
type Key = (String, String, String);

/// A navigator of an enabled package, as the pickers list it.
pub(crate) struct Listed {
    /// What the preference names it: `plugin:<package-id>/<id>`.
    pub key: String,
    pub package: String,
    pub package_name: String,
    pub id: String,
    /// What the lists show: its name once read, its id until then.
    pub name: String,
    /// `offer` in the manifest.
    pub offer: bool,
    pub slot: Slot,
}

/// Where a navigator's reading stands.
pub(crate) enum Slot {
    Reading,
    Ready(Arc<Loaded>),
    /// Not offered; the reason is what `plugin check` says too.
    Refused(String),
}

/// An enabled package that declares navigators.
struct Package {
    id: String,
    name: String,
    approval: String,
    path: String,
    navigators: Vec<NavigatorDecl>,
}

/// The inputs of the listing, compared in place each frame without building a string.
pub(crate) struct Signature {
    dir: Option<std::path::PathBuf>,
    disabled: BTreeSet<String>,
    packages: BTreeMap<String, String>,
}

impl Signature {
    fn matches(&self, dir: &Option<std::path::PathBuf>, app: &SolveApp) -> bool {
        self.dir == *dir && self.disabled == app.preferences.disabled_plugins && self.packages == app.session.plugin_state.packages
    }
}

/// A worker's results still to come.
struct Reading {
    receive: Receiver<(Key, Result<Loaded, String>)>,
    left: BTreeSet<Key>,
}

/// The offer panel: a navigator, asked once.
struct Offer {
    key: String,
    name: String,
    package_name: String,
    loaded: Arc<Loaded>,
    preview: Option<crate::viewport::body_gizmo::Preview>,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) signature: Option<Signature>,
    packages: Vec<Package>,
    /// What each navigator of an installed package read as; kept while the package is unchanged.
    cache: BTreeMap<Key, Result<Arc<Loaded>, String>>,
    reading: Vec<Reading>,
    pub(crate) listed: Vec<Listed>,
    /// Navigators the status bar has said are not available, so it says it once.
    noted: BTreeSet<String>,
    /// A package turned on in this window, waiting for its navigators to read so its offer can show.
    to_offer: Option<String>,
    offer: Option<Offer>,
}

/// The navigators the pickers list: those that read, by name, then package.
pub(crate) fn available(app: &SolveApp) -> impl Iterator<Item = &Listed> {
    app.plugin_navigators.listed.iter().filter(|listed| matches!(listed.slot, Slot::Ready(_)))
}

/// The navigator named `key` (`plugin:<package-id>/<id>`) when it is on and read.
pub(crate) fn ready(app: &SolveApp, key: &str) -> Option<Arc<Loaded>> {
    app.plugin_navigators.listed.iter().find(|listed| listed.key == key).and_then(|listed| match &listed.slot {
        Slot::Ready(loaded) => Some(loaded.clone()),
        _ => None,
    })
}

/// [`ready`], waiting for a navigator still being read: for a command that chooses it.
pub(crate) fn resolve(app: &mut SolveApp, key: &str) -> Option<Arc<Loaded>> {
    poll(app, false);
    let reading = app.plugin_navigators.listed.iter().any(|listed| listed.key == key && matches!(listed.slot, Slot::Reading));
    if reading {
        poll(app, true);
    }
    ready(app, key)
}

/// The names a package's card lists, and each navigator it refused with the reason.
pub(crate) fn card(app: &SolveApp, plugin: &crate::plugins::Plugin) -> (Vec<String>, Vec<(String, String)>) {
    let listed = |id: &str| app.plugin_navigators.listed.iter().find(|listed| listed.package == plugin.id && listed.id == id);
    let mut names = Vec::new();
    let mut refused = Vec::new();
    for decl in &plugin.navigators {
        match listed(&decl.id) {
            Some(Listed { slot: Slot::Ready(loaded), .. }) => names.push(loaded.name.clone()),
            Some(Listed { slot: Slot::Refused(reason), .. }) => refused.push((decl.id.clone(), reason.clone())),
            _ => names.push(decl.id.clone()),
        }
    }
    (names, refused)
}

/// Reads the packages' navigators again if the packages changed since the last call, takes in what
/// the worker has read, and settles what depends on it: the chosen navigator's fallback and an
/// offer. `wait`: wait for every reading to finish (tests).
pub(crate) fn sync(app: &mut SolveApp, ctx: &egui::Context, wait: bool) {
    let dir = if cfg!(target_arch = "wasm32") { None } else { app.session.plugin_state.plugins_dir() };
    if !app.plugin_navigators.signature.as_ref().is_some_and(|signature| signature.matches(&dir, app)) {
        app.plugin_navigators.signature = Some(Signature {
            dir: dir.clone(),
            disabled: app.preferences.disabled_plugins.clone(),
            packages: app.session.plugin_state.packages.clone(),
        });
        refresh(app, ctx, dir.as_deref());
    }
    poll(app, wait);
    settle(app);
}

/// Lists the enabled packages' navigators and starts reading the ones not read yet.
fn refresh(app: &mut SolveApp, ctx: &egui::Context, dir: Option<&std::path::Path>) {
    let (plugins, _) = crate::plugins::inventory(dir, app.session.plugin_state.packages.values());
    if dir.is_some() {
        // A package that is gone takes its offer record with it, so installing it again offers again.
        let installed: BTreeSet<&str> = plugins.iter().map(|plugin| plugin.id.as_str()).collect();
        app.preferences.navigator_offered.retain(|id| installed.contains(id.as_str()));
    }
    let packages: Vec<Package> = plugins
        .iter()
        .filter(|plugin| !plugin.navigators.is_empty() && crate::plugins::enabled(app, &plugin.id))
        .map(|plugin| Package {
            id: plugin.id.clone(),
            name: plugin.name.clone(),
            approval: plugin.approval.clone(),
            path: plugin.path.clone(),
            navigators: plugin.navigators.clone(),
        })
        .collect();
    let installed: BTreeSet<Key> = plugins
        .iter()
        .flat_map(|plugin| plugin.navigators.iter().map(move |decl| (plugin.id.clone(), plugin.approval.clone(), decl.id.clone())))
        .collect();
    let state = &mut app.plugin_navigators;
    state.cache.retain(|key, _| installed.contains(key));
    let mut jobs = Vec::new();
    for package in &packages {
        for decl in &package.navigators {
            let key = (package.id.clone(), package.approval.clone(), decl.id.clone());
            let under_way = state.reading.iter().any(|reading| reading.left.contains(&key));
            if !state.cache.contains_key(&key) && !under_way {
                jobs.push((key, package.path.clone(), decl.clone()));
            }
        }
    }
    state.packages = packages;
    if !jobs.is_empty() {
        start(state, ctx, jobs);
    }
    rebuild(state);
}

/// Reads `jobs` on one worker thread, each result sent as it is done.
fn start(state: &mut State, ctx: &egui::Context, jobs: Vec<(Key, String, NavigatorDecl)>) {
    let (send, receive) = std::sync::mpsc::channel();
    state.reading.push(Reading { receive, left: jobs.iter().map(|(key, _, _)| key.clone()).collect() });
    let ctx = ctx.clone();
    // A thread the system refuses drops `send`: the readings are then reported as unreadable.
    let _ = crate::worker::spawn_with_main_stack("navigators", move || {
        for (key, folder, decl) in jobs {
            let result = solidcraft_engine::navigator::load(&decl, &read_in(folder));
            let _ = send.send((key, result));
            ctx.request_repaint();
        }
    });
}

/// A file of the package folder, within `max` bytes; never a link or anything but a file.
fn read_in(folder: String) -> impl Fn(&str, usize) -> Result<Vec<u8>, String> {
    move |name, max| {
        let path = std::path::Path::new(&folder).join(name);
        let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err("is not a file in the package".into());
        }
        if meta.len() > max as u64 {
            return Err(format!("is larger than {} MiB", max >> 20));
        }
        std::fs::read(&path).map_err(|e| e.to_string())
    }
}

/// Takes in the readings the worker has finished; with `wait`, waits for all of them.
fn poll(app: &mut SolveApp, wait: bool) {
    let state = &mut app.plugin_navigators;
    let mut changed = false;
    for reading in &mut state.reading {
        while !reading.left.is_empty() {
            let message = if wait {
                reading.receive.recv().map_err(|_| ())
            } else {
                match reading.receive.try_recv() {
                    Ok(message) => Ok(message),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => Err(()),
                }
            };
            changed = true;
            match message {
                Ok((key, result)) => {
                    reading.left.remove(&key);
                    if let Err(reason) = &result {
                        log::warn!("navigators: {}/{}: {reason}", key.0, key.2);
                    }
                    state.cache.insert(key, result.map(Arc::new));
                }
                // The worker ended before it finished: what is left can't be read.
                Err(()) => {
                    for key in std::mem::take(&mut reading.left) {
                        log::warn!("navigators: {}/{}: reading stopped before it finished", key.0, key.2);
                        state.cache.insert(key, Err("could not be read".into()));
                    }
                }
            }
        }
    }
    state.reading.retain(|reading| !reading.left.is_empty());
    if changed {
        rebuild(state);
    }
}

/// The list of navigators, from the packages and what has been read of them.
fn rebuild(state: &mut State) {
    let mut listed = Vec::new();
    for package in &state.packages {
        for decl in &package.navigators {
            let key = (package.id.clone(), package.approval.clone(), decl.id.clone());
            let (slot, name) = match state.cache.get(&key) {
                Some(Ok(loaded)) => (Slot::Ready(loaded.clone()), loaded.name.clone()),
                Some(Err(reason)) => (Slot::Refused(reason.clone()), decl.id.clone()),
                None => (Slot::Reading, decl.id.clone()),
            };
            listed.push(Listed {
                key: solidcraft_engine::plugin::navigator::key(&package.id, &decl.id),
                package: package.id.clone(),
                package_name: package.name.clone(),
                id: decl.id.clone(),
                name,
                offer: decl.offer,
                slot,
            });
        }
    }
    listed.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.package_name.cmp(&b.package_name)).then_with(|| a.key.cmp(&b.key)));
    state.listed = listed;
}

/// A chosen navigator that is not available leaves the signed axes, with one note; a package
/// turned on in this window shows its offer once its navigators are read.
fn settle(app: &mut SolveApp) {
    let ready_keys: BTreeSet<String> = available(app).map(|listed| listed.key.clone()).collect();
    // One that is available again is said again if it is lost again.
    app.plugin_navigators.noted.retain(|key| !ready_keys.contains(key));
    if let NavigatorStyle::Plugin(navigator) = app.preferences.navigator_style {
        let key = navigator.key();
        let reading = app.plugin_navigators.listed.iter().any(|listed| listed.key == key && matches!(listed.slot, Slot::Reading));
        // While it is still being read the axes are drawn, and the choice waits.
        if !reading && !ready_keys.contains(&key) {
            app.preferences.navigator_style = NavigatorStyle::Axes;
            if app.plugin_navigators.noted.insert(key.clone()) {
                let name = key.rsplit('/').next().unwrap_or_default().to_owned();
                app.set_status(tr!("view_gizmo.plugin_unavailable", name = name.as_str()).to_string(), true);
            }
        }
    }
    if let Some(package) = app.plugin_navigators.to_offer.clone() {
        let target = app
            .plugin_navigators
            .listed
            .iter()
            .find(|listed| listed.package == package && listed.offer)
            .map(|listed| (listed.key.clone(), listed.name.clone(), listed.package_name.clone(), listed.slot_loaded()));
        match target {
            // Its navigator is still being read: wait for it.
            Some((_, _, _, None)) if app.plugin_navigators.listed.iter().any(|l| l.package == package && matches!(l.slot, Slot::Reading)) => {}
            Some((key, name, package_name, Some(loaded))) => {
                app.plugin_navigators.to_offer = None;
                // Asked once, whatever the answer.
                app.preferences.navigator_offered.insert(package);
                app.plugin_navigators.offer = Some(Offer { key, name, package_name, loaded, preview: None });
            }
            // No navigator to offer, or the one it offers can't be read.
            _ => app.plugin_navigators.to_offer = None,
        }
    }
}

impl Listed {
    fn slot_loaded(&self) -> Option<Arc<Loaded>> {
        match &self.slot {
            Slot::Ready(loaded) => Some(loaded.clone()),
            _ => None,
        }
    }
}

/// The package `id` was turned on in this window (installed, or switched on in Preferences): if it
/// offers a navigator and hasn't offered it before, the offer shows once its navigators are read.
/// A package turned on any other way (the command line, a script, MCP) never reaches here.
pub(crate) fn turned_on(app: &mut SolveApp, id: &str) {
    if app.preferences.navigator_offered.contains(id) {
        return;
    }
    app.plugin_navigators.to_offer = Some(id.to_owned());
    // Read the packages again now, not at the next change.
    app.plugin_navigators.signature = None;
}

/// The key of the navigator on offer (tests).
#[cfg(test)]
pub(crate) fn offered(app: &SolveApp) -> Option<&str> {
    app.plugin_navigators.offer.as_ref().map(|offer| offer.key.as_str())
}

/// The answer to the offer: **Use this navigator** chooses it as if it had been picked in
/// Preferences; **Not now** changes nothing. Either way the offer is gone.
pub(crate) fn answer(app: &mut SolveApp, use_it: bool) {
    let Some(offer) = app.plugin_navigators.offer.take() else { return };
    if use_it && let Err(error) = app.run("view.navigator", json!({ "style": offer.key })) {
        app.set_status(error, true);
    }
}

/// The offer panel, while there is one.
pub(crate) fn show(app: &mut SolveApp, ctx: &egui::Context) {
    let Some(mut offer) = app.plugin_navigators.offer.take() else { return };
    let _language = solidcraft_ui_text::scope(&app.preferences.language);
    if offer.preview.is_none() {
        offer.preview = crate::viewport::body_gizmo::preview(ctx, &offer.loaded);
    }
    let title = tr!("view_gizmo.offer_title").to_string();
    let use_it = tr!("view_gizmo.offer_use").to_string();
    let not_now = tr!("view_gizmo.offer_not_now").to_string();
    let line = tr!("view_gizmo.plugin_navigator", name = offer.name.as_str(), package = offer.package_name.as_str()).to_string();
    let (closed, action) =
        ui_kit::Confirm::new(egui::Id::unique("sc_navigator_offer"), "body", &title).actions(&use_it, &not_now, None).show(ctx, true, |ui| {
            ui_kit::text(ui, &line, ui_kit::Text::Heading("navigator_offer_name"));
            let (rect, _) = ui.allocate_exact_size(egui::vec2(160.0, 160.0), egui::Sense::hover());
            if let Some(preview) = &offer.preview {
                let painter = ui.painter_at(rect);
                painter.image(preview.texture.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                let at = |p: [f32; 2]| rect.min + egui::vec2(p[0] * rect.width(), p[1] * rect.height());
                for (a, b) in &preview.edges {
                    painter.line_segment([at(*a), at(*b)], egui::Stroke::new(1.0, preview.edge));
                }
            }
            crate::scenario::publish_target("navigator_offer:preview", rect);
            ui_kit::text(ui, tr!("view_gizmo.offer_note"), ui_kit::Text::Hint("navigator_offer_note"));
        });
    match action {
        ui_kit::Action::Ok => {
            app.plugin_navigators.offer = Some(offer);
            answer(app, true);
        }
        ui_kit::Action::Cancel => {}
        _ if closed => {}
        _ => app.plugin_navigators.offer = Some(offer),
    }
}
