//! Install plugin…: pick a plugin `.zip`, review what it asks for, and install it with
//! `plugin.install`. Desktop only; Preferences › Plugins and menus call [`start`]. The command itself never asks anything:
//! this question is the menu's.

use serde_json::{Value, json};
use solidcraft_ui_text::{format, tr_by_id};

use crate::{SolveApp, ui_kit};

/// The plugin package jobs running now, for `control.pending` and `control.running` (#20814).
pub fn running_jobs() -> Vec<Value> {
    crate::plugins::running_jobs()
}

/// The plugin waiting for the user's answer.
#[derive(Default)]
pub(crate) struct State {
    pub(crate) ask: Option<Ask>,
    /// A late folder picker answer belongs only to the review that opened it.
    generation: u64,
    pub(crate) url: Option<String>,
    /// The URL form's field asks for the keyboard until it has it, once per opening: asked on
    /// every frame, it would take the keyboard back from Tab (#35802).
    pub(crate) url_focus: bool,
    /// An install begun at the start page's lessons tile, which opens the lessons when it is done.
    #[cfg(feature = "solidcat")]
    lessons: Option<Lessons>,
    /// The checksum of the Learn package the page serves, from the file our deployment writes beside
    /// it. A page that has none leaves it to the checksum this build names.
    #[cfg(feature = "solidcat")]
    page_learn: Option<String>,
    /// The featured versions the page offers, read once per visit.
    #[cfg(feature = "solidcat")]
    offered: Option<Offers>,
}

/// Empty until read.
#[cfg(feature = "solidcat")]
type Offers = std::sync::Arc<std::sync::OnceLock<Vec<Offered>>>;

/// A featured plugin's version on this page.
#[cfg(feature = "solidcat")]
struct Offered {
    /// Its id, read from the package in the browser, or its repository on the desktop.
    plugin: String,
    version: String,
    entry: Featured,
}

/// The offer that is newer than the installed `id`, comparing version numbers part by part.
#[cfg(feature = "solidcat")]
fn update_for<'a>(offers: &'a [Offered], id: &str, version: &str, repository: Option<&str>) -> Option<&'a Offered> {
    offers.iter().find(|offer| {
        let same = offer.plugin == id || repository.is_some_and(|repository| repository.eq_ignore_ascii_case(&offer.plugin));
        same && crate::update::is_newer(&offer.version, version)
    })
}

/// The desktop's offers: each address names its tag, so nothing is fetched to compare.
#[cfg(all(feature = "solidcat", any(not(target_arch = "wasm32"), test)))]
fn tagged_offers(text: &str, network: bool) -> Vec<Offered> {
    let offer = |entry: Featured| -> Option<Offered> {
        let source = solidcraft_engine::plugin::github::Source::parse(&entry.url).ok()?;
        let version = source.tag?.trim_start_matches('v').to_string();
        featured_visible(&entry, false, network).then_some(Offered { plugin: source.repository, version, entry })
    };
    parse_featured(text).unwrap_or_default().into_iter().filter_map(offer).collect()
}

#[cfg(all(feature = "solidcat", not(target_arch = "wasm32")))]
fn read_offers(_ctx: &egui::Context) -> Offers {
    std::sync::Arc::new(std::sync::OnceLock::from(tagged_offers(FEATURED, from_addresses())))
}

/// The browser's offers: the page serves the package itself, which can be newer than the tag the
/// list names, so its manifest says which version is offered. A failed read offers nothing.
#[cfg(all(feature = "solidcat", target_arch = "wasm32"))]
fn read_offers(ctx: &egui::Context) -> Offers {
    let offers = Offers::default();
    let (done, ctx) = (offers.clone(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        let mut read = Vec::new();
        for entry in parse_featured(FEATURED).unwrap_or_default() {
            let Some(url) = entry.web_url.clone() else { continue };
            let Ok(bytes) = fetch_featured(url).await else { continue };
            let Ok(package) = solidcraft_engine::plugin::install::unpack(&bytes) else { continue };
            read.push(Offered { plugin: package.manifest.id, version: package.manifest.version, entry });
        }
        // Only this task sets it.
        let _ = done.set(read);
        ctx.request_repaint();
    });
    offers
}

/// Under an installed plugin's card: the newer version the page offers, and a button that asks the
/// install question for it. Installing replaces the package only, so what the plugin saved stays.
#[cfg(feature = "solidcat")]
pub(crate) fn update_notice(app: &mut SolveApp, ui: &mut egui::Ui, id: &str, version: &str, repository: Option<&str>) {
    let offers = app.plugin_install.offered.get_or_insert_with(|| read_offers(ui.ctx())).clone();
    let Some(offer) = offers.get().and_then(|offers| update_for(offers, id, version, repository)) else { return };
    let ready = available() && !crate::plugins::busy(app) && !(cfg!(target_arch = "wasm32") && app.file_picker_busy());
    let t = solidcraft_theme::Tokens::get();
    ui.horizontal_wrapped(|ui| {
        ui.add_space(t.space_12);
        ui.label(egui::RichText::new(tr!("cat.update_available", version = &offer.version)).size(t.font_small));
        let button = ui.add_enabled_ui(ready, |ui| ui_kit::button(ui, tr!("plugin_update.update"), ui_kit::Button::Normal)).inner;
        crate::scenario::publish_target(&format!("prefs:plugin:{id}:featured_update"), button.rect);
        if button.clicked() {
            app.plugin_install.lessons = None;
            choose_featured(app, &offer.entry);
        }
    });
}

#[cfg(feature = "solidcat")]
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lessons {
    Installing,
    Installed,
}

/// The tile's install after a package was installed. Another plugin means the tile's own question
/// was replaced, so nothing waits any more.
#[cfg(feature = "solidcat")]
fn lessons_installed(waiting: Option<Lessons>, id: &str) -> Option<Lessons> {
    waiting.filter(|_| id == "learn").map(|_| Lessons::Installed)
}

/// What still waits after this frame, and whether to open the lessons now. An install that is no
/// longer under way and didn't succeed was cancelled or failed.
#[cfg(feature = "solidcat")]
fn lessons_step(waiting: Option<Lessons>, under_way: bool) -> (Option<Lessons>, bool) {
    match waiting {
        Some(Lessons::Installed) => (None, true),
        Some(Lessons::Installing) if under_way => (waiting, false),
        _ => (None, false),
    }
}

/// Whether the checked package is this build's own Learn, begun at a Learn button: the id, and the
/// checksum of the whole `.zip`, which `plugin.install` insists on again when it installs.
#[cfg(feature = "solidcat")]
fn own_learn(waiting: Option<Lessons>, plugin: &Value, sha256: Option<&str>) -> bool {
    waiting == Some(Lessons::Installing)
        && plugin.get("id").and_then(Value::as_str) == Some("learn")
        && sha256.is_some_and(|hash| plugin.get("archive").and_then(Value::as_str) == Some(hash))
}

/// Runs after the install question, so a Cancel is seen in the frame it was given.
#[cfg(feature = "solidcat")]
fn follow_lessons(app: &mut SolveApp, ctx: &egui::Context) {
    // Under way: the browser's download, the package being checked or installed, or the question.
    let downloading = cfg!(target_arch = "wasm32") && app.file_picker_busy();
    let under_way = downloading || crate::plugins::busy(app) || app.plugin_install.ask.is_some();
    let (waiting, open) = lessons_step(app.plugin_install.lessons, under_way);
    app.plugin_install.lessons = waiting;
    if open {
        crate::home::open_lessons(app, ctx);
    }
}

pub(crate) struct Ask {
    details: bool,
    pub(crate) path: String,
    /// `plugin.install`'s dry-run reply.
    pub(crate) plugin: Value,
    pub(crate) grants: solidcraft_engine::plugin::Grants,
    /// A downloaded update of an installed plugin (`plugin_updates`).
    pub(crate) update: bool,
    /// URL-only provenance from the dry-run reply, never the manifest's update source.
    pub(crate) source: Option<String>,
}

/// Whether this build offers package installation through its file picker.
pub fn available() -> bool {
    true
}

/// Whether this build installs plugins from an address: from a URL, a Workshop link or a plugin's
/// GitHub update. Not in the Mac App Store build (the `mas` feature, issue #26091), where App
/// Review guideline 2.5.2 bars downloading code that adds features; there plugins install from a
/// `.zip` the user picks only. `plugin.install` refuses a `url` there too.
pub fn from_addresses() -> bool {
    !cfg!(target_arch = "wasm32") && solidcraft_engine::plugin::install::NETWORK_INSTALLS
}

/// Forks may replace the shipped, offline list; invalid lists are never offered.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Featured {
    name: String,
    url: String,
    #[serde(default)]
    web_url: Option<String>,
    /// SHA-256 of the one `.zip` this build knows as its own. The lessons tile installs exactly
    /// that package without the question; any other package is asked about as always.
    #[serde(default)]
    sha256: Option<String>,
}

fn parse_featured(text: &str) -> Result<Vec<Featured>, String> {
    if text.len() > 16 * 1024 {
        return Err("featured list is too large".into());
    }
    let values: Vec<serde_json::Value> = serde_json::from_str(text).map_err(|error| error.to_string())?;
    // Only the documented `{"name", "url"}` object form: serde would also take a positional array.
    if values.iter().any(|value| !value.is_object()) {
        return Err("each featured plugin must be an object".into());
    }
    let entries: Vec<Featured> =
        values.into_iter().map(solidcraft_engine::doc::value_reader::from_value).collect::<Result<_, _>>().map_err(|error| error.to_string())?;
    if entries.len() > 16 {
        return Err("too many featured plugins".into());
    }
    let mut sources = std::collections::BTreeSet::new();
    for entry in &entries {
        if entry.name.trim().is_empty() || entry.name.len() > 128 || entry.name.chars().any(char::is_control) {
            return Err("invalid featured plugin name".into());
        }
        if entry.web_url.as_deref().is_some_and(|url| !valid_web_url(url)) {
            return Err("invalid featured plugin web address".into());
        }
        if entry.sha256.as_deref().is_some_and(|hash| !valid_checksum(hash)) {
            return Err("invalid featured plugin checksum".into());
        }
        let source = solidcraft_engine::plugin::github::Source::parse(&entry.url).map_err(|error| error.to_string())?;
        if !sources.insert((source.repository.to_lowercase(), source.tag)) {
            return Err("duplicate featured plugin".into());
        }
    }
    Ok(entries)
}

fn valid_checksum(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn valid_web_url(value: &str) -> bool {
    if value.is_empty() || value.len() > 2048 || value.chars().any(|c| c.is_control() || c.is_whitespace()) || value.contains('\\') {
        return false;
    }
    if let Ok(url) = url::Url::parse(value) {
        return url.scheme() == "https" && url.host_str().is_some() && url.username().is_empty() && url.password().is_none();
    }
    !value.starts_with('/') && !value.contains([':', '?', '#', '%']) && !value.split('/').any(|part| part == "..")
}

fn featured_visible(entry: &Featured, web: bool, network: bool) -> bool {
    if web { entry.web_url.is_some() } else { network }
}

const FEATURED: &str = include_str!(concat!(env!("OUT_DIR"), "/package-inputs/assets/featured-plugins.json"));

pub(crate) fn featured(app: &mut SolveApp, ui: &mut egui::Ui) {
    featured_list(app, ui, FEATURED);
}

/// SolidCraft Learn's entry in a featured list, when this build can install it from there.
#[cfg(feature = "solidcat")]
fn featured_learn(text: &str, web: bool, network: bool) -> Option<Featured> {
    parse_featured(text).ok()?.into_iter().find(|entry| {
        featured_visible(entry, web, network)
            && solidcraft_engine::plugin::github::Source::parse(&entry.url).is_ok_and(|source| source.repository.ends_with("/solidcraft-learn"))
    })
}

/// Whether the start page offers lessons. A browser build without the `plugins` feature doesn't keep
/// installed plugins, so it offers none.
#[cfg(feature = "solidcat")]
pub(crate) fn offers_learn() -> bool {
    let keeps_plugins = cfg!(any(not(target_arch = "wasm32"), feature = "plugins"));
    keeps_plugins && available() && featured_learn(FEATURED, cfg!(target_arch = "wasm32"), from_addresses()).is_some()
}

/// Ask the Plugins page's install question for SolidCraft Learn.
#[cfg(feature = "solidcat")]
pub(crate) fn ask_learn(app: &mut SolveApp) {
    if crate::plugins::busy(app) || (cfg!(target_arch = "wasm32") && app.file_picker_busy()) {
        return;
    }
    if let Some(entry) = featured_learn(FEATURED, cfg!(target_arch = "wasm32"), from_addresses()) {
        app.plugin_install.page_learn = None;
        #[cfg(target_arch = "wasm32")]
        if entry.web_url.as_deref() == Some(PAGE_LEARN) {
            app.begin_file_task(fetch_page_learn(), |app, result| {
                let result = result.map(|(bytes, checksum)| {
                    app.plugin_install.page_learn = checksum;
                    bytes
                });
                review_download(app, result);
            });
            app.plugin_install.lessons = Some(Lessons::Installing);
            return;
        }
        choose_featured(app, &entry);
        app.plugin_install.lessons = Some(Lessons::Installing);
    }
}

/// The id of the ribbon's Learn button, shown only until Learn is installed.
#[cfg(all(feature = "solidcat", feature = "plugins"))]
pub(crate) const LESSONS_BUTTON: &str = "plugin_lessons";

/// Whether the plugins have been read and Learn isn't among them: installed, its own button stands
/// in the ribbon, so there are never two.
#[cfg(all(feature = "solidcat", any(feature = "plugins", test)))]
fn learn_missing<'a>(read: bool, mut installed: impl Iterator<Item = &'a str>) -> bool {
    read && !installed.any(|id| id == "learn")
}

/// The ribbon's Learn button while Learn is offered and not installed. It does what the start
/// page's lessons tile does.
#[cfg(all(feature = "solidcat", feature = "plugins"))]
pub(crate) fn lessons_button(app: &SolveApp) -> Option<crate::plugin_menu::RibbonButton> {
    let installed = app.plugin_menu.listed.iter().map(|plugin| plugin.id.as_str());
    (learn_missing(app.plugin_menu.loaded, installed) && offers_learn()).then(|| crate::plugin_menu::RibbonButton {
        id: LESSONS_BUTTON.into(),
        label: tr!(app, "cat.learn").to_string(),
        name: tr!(app, "cat.lessons").to_string(),
        icon: crate::plugin_images::GENERIC.to_owned(),
        description: Some(tr!(app, "cat.lessons_hint").to_string()),
    })
}

/// Fetch a featured plugin and ask the install question. Nothing is installed here.
fn choose_featured(app: &mut SolveApp, entry: &Featured) {
    #[cfg(not(target_arch = "wasm32"))]
    review_url(app, entry.url.clone());
    #[cfg(target_arch = "wasm32")]
    if let Some(url) = &entry.web_url {
        app.begin_file_task(fetch_featured(url.clone()), review_download);
    }
}

/// Checks a downloaded package, as a picked `.zip` is.
#[cfg(target_arch = "wasm32")]
fn review_download(app: &mut SolveApp, result: Result<Vec<u8>, String>) {
    match result {
        Ok(bytes) => {
            let path = "/plugin-download.zip";
            match solidcraft_engine::io::vfs::write(path, &bytes) {
                Ok(()) => review(app, path.into()),
                Err(_) => app.set_status(tr!("plugin_install.web_store_failed"), true),
            }
        }
        Err(error) => app.set_status(error, true),
    }
}

/// Learn's package beside the page. Only this name, on the page's own site, can have a checksum
/// file: who can change that file can change the app itself.
#[cfg(all(feature = "solidcat", target_arch = "wasm32"))]
const PAGE_LEARN: &str = "plugins/learn.zip";

/// The checksum in the file our deployment writes beside Learn's package: 64 lower-case hex digits,
/// then nothing or a space and more (`sha256sum` adds the file name). Anything else is no checksum.
#[cfg(all(feature = "solidcat", any(target_arch = "wasm32", test)))]
fn page_checksum(file: &[u8]) -> Option<String> {
    let hash = std::str::from_utf8(file).ok()?.split_ascii_whitespace().next()?;
    valid_checksum(hash).then(|| hash.to_owned())
}

/// Learn's package and its checksum from the page. The checksum is read first, past any cache, and
/// named in the package's address, so the browser never pairs a new checksum with an old package.
#[cfg(all(feature = "solidcat", target_arch = "wasm32"))]
async fn fetch_page_learn() -> Result<(Vec<u8>, Option<String>), String> {
    let checksum = fetch_featured(format!("plugins/learn.sha256?{}", js_sys::Date::now())).await.ok().and_then(|file| page_checksum(&file));
    let address = checksum.as_ref().map_or_else(|| PAGE_LEARN.to_owned(), |hash| format!("{PAGE_LEARN}?{hash}"));
    Ok((fetch_featured(address).await?, checksum))
}

fn featured_list(app: &mut SolveApp, ui: &mut egui::Ui, text: &str) {
    if !available() {
        return;
    }
    let Ok(entries) = parse_featured(text) else { return };
    let entries: Vec<_> = entries.iter().filter(|entry| featured_visible(entry, cfg!(target_arch = "wasm32"), from_addresses())).collect();
    if entries.is_empty() {
        return;
    }
    ui_kit::settings_list_section(ui, "plugins_featured", tr!("prefs.plugins_featured"), None, |ui| {
        for (index, entry) in entries.iter().enumerate() {
            if crate::ui_kit::settings_search::querying(ui) && crate::ui_kit::settings_search::texts_hit(ui, &[&entry.name]) {
                crate::ui_kit::settings_search::reveal(ui);
            }
            let response = ui_kit::icon_label_button(
                ui,
                &entry.name,
                "import",
                !crate::plugins::busy(app) && !(cfg!(target_arch = "wasm32") && app.file_picker_busy()),
                false,
            );
            crate::scenario::publish_target(&format!("prefs:plugins:featured:{index}"), response.rect);
            if response.clicked() {
                // An install from this page opens nothing afterwards.
                #[cfg(feature = "solidcat")]
                {
                    app.plugin_install.lessons = None;
                }
                choose_featured(app, entry);
            }
        }
    });
}

/// Check before copying a stream chunk into the archive buffer.
#[cfg(any(target_arch = "wasm32", test))]
fn featured_chunk_fits(buffered: usize, incoming: usize) -> bool {
    incoming <= solidcraft_engine::plugin::install::MAX_ZIP_BYTES.saturating_sub(buffered)
}

/// Read incrementally so an untrusted response cannot allocate an unlimited archive.
#[cfg(target_arch = "wasm32")]
async fn fetch_featured(address: String) -> Result<Vec<u8>, String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let failed = || tr!("plugin_install.web_fetch_failed");
    let window = web_sys::window().ok_or_else(failed)?;
    let base = window.document().and_then(|doc| doc.base_uri().ok().flatten()).ok_or_else(failed)?;
    let url = url::Url::parse(&base).and_then(|base| base.join(&address)).map_err(|_| failed())?;
    let response: web_sys::Response =
        JsFuture::from(window.fetch_with_str(url.as_str())).await.map_err(|_| failed())?.dyn_into().map_err(|_| failed())?;
    if !response.ok() {
        return Err(tr!("plugin_install.web_http_failed", status = &response.status().to_string()));
    }
    let reader: web_sys::ReadableStreamDefaultReader = response.body().ok_or_else(failed)?.get_reader().dyn_into().map_err(|_| failed())?;
    let mut bytes = Vec::new();
    loop {
        let chunk = JsFuture::from(reader.read()).await.map_err(|_| failed())?;
        if js_sys::Reflect::get(&chunk, &"done".into()).map_err(|_| failed())?.as_bool() == Some(true) {
            break;
        }
        let value = js_sys::Reflect::get(&chunk, &"value".into()).map_err(|_| failed())?;
        let data = js_sys::Uint8Array::new(&value);
        if !featured_chunk_fits(bytes.len(), data.length() as usize) {
            let _ = reader.cancel();
            return Err(tr!("plugin_install.web_too_large").into());
        }
        bytes.extend_from_slice(&data.to_vec());
    }
    Ok(bytes)
}

/// Both URL entry points use the ordinary dry-run, digest checks, and confirmation.
fn review_url(app: &mut SolveApp, source: String) {
    if !available() || !from_addresses() {
        return;
    }
    if let Err(error) = crate::plugins::start_package(
        app,
        "plugin.install",
        json!({"url":source,"dry_run":true}),
        crate::plugins::PackageAction::Describe { path: source },
    ) {
        app.set_status(tr!("plugin_install.failed", error = &error), true);
    }
}

/// Install plugin…: the file dialog for a `.zip`, then the question.
pub fn start(app: &mut SolveApp) {
    if !available() {
        return;
    }
    app.pick_file(tr!("plugin_install.zip_kind"), &["zip"], |app, path| {
        if let Some(path) = path {
            review(app, path);
        }
    });
}

/// The URL form starts the same background command and permission review as a local archive.
fn show_url(app: &mut SolveApp, ctx: &egui::Context) {
    let Some(mut url) = app.plugin_install.url.take() else { return };
    if !from_addresses() {
        return;
    }
    let valid = !url.trim().is_empty() && !crate::plugins::busy(app);
    let mut focus = app.plugin_install.url_focus;
    let (closed, action) = ui_kit::Confirm::new(egui::Id::unique("sc_plugin_install_url"), "import", tr!("plugin_install.url_title"))
        .actions(tr!("plugin_install.url_fetch"), tr!("plugin_install.cancel"), None)
        .show(ctx, valid, |ui| {
            ui_kit::text(ui, tr!("plugin_install.url_label"), ui_kit::Text::Report("plugin_url_label", false));
            let (_, field) = ui_kit::text_field_reserving(ui, &mut url, tr!("plugin_install.url_hint"), 0.0);
            // The field takes the keyboard when the form opens, asked until it has it (over a modal
            // egui drops the first frame's request), then never again, so Tab reaches the buttons
            // (#35802). egui's own focus, not the response's, which also wants the window focused.
            if focus {
                if ui.memory(|m| m.has_focus(field.id)) {
                    focus = false;
                } else {
                    field.request_focus();
                    ui.ctx().request_repaint();
                }
            }
            crate::scenario::publish_target("prefs:plugins:url", field.rect);
            ui_kit::text(ui, tr!("plugin_install.url_hint"), ui_kit::Text::Hint("plugin_url_hint"));
        });
    app.plugin_install.url_focus = focus;
    if !closed && action == ui_kit::Action::None {
        // The open form owns the keys, as Preferences' profile rename does: Preferences types into
        // its own search only while nothing else takes them, and a field's own check misses an
        // unfocused window (#35802). Not on the frame it closes, or the next frame's typing,
        // drawn after Preferences on Home, would go nowhere.
        crate::ui_kit::settings_search::note_key_sink(ctx);
    }
    match action {
        ui_kit::Action::Ok => {
            let source = url.trim().to_string();
            review_url(app, source);
        }
        ui_kit::Action::Cancel => {}
        _ if closed => {}
        _ => app.plugin_install.url = Some(url),
    }
    if app.plugin_install.url.is_none() {
        app.plugin_install.url_focus = false;
    }
}

/// Checks the `.zip` and asks; a `.zip` that can't be installed is said at once.
pub(crate) fn review(app: &mut SolveApp, path: String) {
    let mut params = json!({"path": path, "dry_run": true});
    if let Some(repository) = crate::plugin_updates::repository(app, &path)
        && let Some(fields) = params.as_object_mut()
    {
        fields.insert("repository".into(), json!(repository));
    }
    if let Err(error) = crate::plugins::start_package(app, "plugin.install", params, crate::plugins::PackageAction::Describe { path }) {
        app.set_status(tr!("plugin_install.failed", error = &error), true);
    }
}

/// A checked package; updates reuse named folders only for the same or lower access.
pub(crate) fn described(app: &mut SolveApp, path: String, plugin: Value) {
    let permissions = plugin.get("permissions");
    let stored = plugin
        .get("replaces")
        .and_then(Value::as_str)
        .and_then(|_| plugin.get("id").and_then(Value::as_str))
        .and_then(|id| app.session.plugin_state.grants.get(id));
    let grants = solidcraft_engine::plugin::Grants {
        package_hash: None,
        commands: (!command_pattern_rows(&plugin).is_empty()).then(|| list(plugin.get("commands")).into_iter().collect()),
        command_groups: list(permissions.and_then(|p| p.get("command_groups"))).into_iter().collect(),
        folders: permissions
            .and_then(|p| p.get("files"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|folder| folder.get("optional") != Some(&Value::Bool(true)))
            .map(|folder| {
                let mut grant = solidcraft_engine::plugin::FileGrant {
                    name: text(folder, "name"),
                    folder: Default::default(),
                    read: folder.get("read").and_then(Value::as_bool).unwrap_or(false),
                    write: folder.get("write").and_then(Value::as_bool).unwrap_or(false),
                };
                if let Some(previous) = stored
                    .and_then(|grants| grants.folders.iter().find(|previous| previous.name == grant.name))
                    .filter(|previous| grant.access() <= previous.access())
                {
                    grant.folder = previous.folder.clone();
                }
                grant
            })
            .collect(),
        fuel: fuel_request(&plugin, app.preferences.plugin_max_fuel),
        memory_mib: memory_request(&plugin, app.preferences.plugin_max_memory_mib),
        input_folder: permissions.and_then(|p| p.get("input_folder")).and_then(Value::as_bool).unwrap_or(false),
    };
    let update = match crate::plugin_updates::prepare(app, &path, &plugin) {
        None => false,
        Some(Ok(())) => true,
        Some(Err(error)) => {
            let name = text(&plugin, "name");
            app.set_status(tr!("plugin_update.failed", plugin = &name, error = &error), true);
            return;
        }
    };
    // These are editable starting values, not grants for the new package. Install validates
    // every folder on its worker, including a stored folder that has since disappeared.
    app.plugin_install.generation = app.plugin_install.generation.wrapping_add(1);
    let source = plugin.get("source").and_then(Value::as_str).map(str::to_owned);
    let ask = Ask { details: false, path, plugin, grants, update, source };
    #[cfg(feature = "solidcat")]
    {
        let own = app
            .plugin_install
            .page_learn
            .take()
            .or_else(|| featured_learn(FEATURED, cfg!(target_arch = "wasm32"), from_addresses()).and_then(|entry| entry.sha256));
        if own_learn(app.plugin_install.lessons, &ask.plugin, own.as_deref()) && crate::plugins::valid_grants(&ask.grants) {
            install_now(app, &ask);
            return;
        }
    }
    app.plugin_install.ask = Some(ask);
}

fn browse_folder(app: &mut SolveApp, name: String) {
    let generation = app.plugin_install.generation;
    app.pick_folder("", move |app, path| {
        if app.plugin_install.generation == generation
            && let Some(path) = path
            && let Some(ask) = app.plugin_install.ask.as_mut()
            && let Some(grant) = ask.grants.folders.iter_mut().find(|grant| grant.name == name)
        {
            grant.folder = path.into();
        }
    });
}

/// The memory the plugin asks for, in MiB, when that is more than the user's ceiling for plugins:
/// Install approves it for this package. Within the ceiling there is nothing to approve.
pub(crate) fn memory_request(plugin: &Value, ceiling: usize) -> Option<usize> {
    let asked = plugin.pointer("/limits/memory_mib").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok())?;
    (asked > ceiling && asked <= solidcraft_engine::plugin::MAX_MEMORY_MIB).then_some(asked)
}

/// The manifest's fuel request when it needs approval above Max plugin fuel.
pub(crate) fn fuel_request(plugin: &Value, ceiling: u64) -> Option<u64> {
    let asked = plugin.pointer("/limits/fuel").and_then(Value::as_u64)?;
    (asked > ceiling && asked <= solidcraft_engine::plugin::MAX_APPROVED_FUEL).then_some(asked)
}

fn text(plugin: &Value, key: &str) -> String {
    plugin.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}
fn list(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

/// Pattern rows keep their reviewed command list, including overlapping namespaces.
fn command_pattern_rows(plugin: &Value) -> Vec<(String, Vec<String>)> {
    plugin
        .get("command_patterns")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(pattern, commands)| (pattern.clone(), list(Some(commands))))
        .collect()
}

fn command_pattern_label(pattern: &str, commands: &[String]) -> String {
    tr!("plugin_install.command_pattern", pattern = pattern, count = &commands.len().to_string())
}

fn show_command_patterns(ui: &mut egui::Ui, plugin: &Value) {
    for (pattern, commands) in command_pattern_rows(plugin) {
        ui.push_id(("command_pattern", text(plugin, "approval"), &pattern), |ui| {
            let id = ui.make_persistent_id("expanded");
            let mut open = ui.ctx().data_mut(|data| data.get_temp::<bool>(id).unwrap_or(false));
            let label = command_pattern_label(&pattern, &commands);
            ui.horizontal(|ui| {
                let t = solidcraft_theme::Tokens::get();
                let (rect, _) = ui.allocate_exact_size(egui::vec2(t.control_height, t.control_height), egui::Sense::hover());
                if ui_kit::disclosure_button_at(ui, rect, open, &label).clicked() {
                    open = !open;
                }
                ui_kit::text(ui, &label, ui_kit::Text::Hint("plugin_command_pattern"));
            });
            ui.ctx().data_mut(|data| data.insert_temp(id, open));
            if open {
                for command in commands {
                    ui_kit::text(ui, &command, ui_kit::Text::Hint("plugin_pattern_command"));
                }
            }
        });
    }
}

/// The technical names behind the plain lines, shown under Details.
fn technical_lines(plugin: &Value) -> Vec<String> {
    let capabilities = list(plugin.get("capabilities"));
    ["panel-on-show@0.1", "ui-controls@0.1", "command-namespaces@0.1"]
        .into_iter()
        .filter(|name| capabilities.iter().any(|capability| capability == name))
        .map(str::to_string)
        .collect()
}

/// What the plugin asks for, one line each, in plain words.
pub(crate) fn permission_lines(plugin: &Value) -> Vec<String> {
    let permissions = plugin.get("permissions");
    let mut lines: Vec<String> = list(permissions.and_then(|p| p.get("command_groups")))
        .iter()
        .map(|group| match group.as_str() {
            "app" | "doc" | "file" | "plugin" => tr_by_id(&std::format!("prefs.plugin_group_{group}")).to_string(),
            other => other.to_string(),
        })
        .collect();
    if list(plugin.get("capabilities")).iter().any(|capability| capability == "panel-on-show@0.1") {
        lines.push(tr!("plugin_install.panel_on_show").to_owned());
    }
    for workspace in plugin.get("workspaces").and_then(Value::as_array).into_iter().flatten() {
        let name = workspace.get("name").and_then(Value::as_str).unwrap_or_default();
        lines.push(tr!("ui.plugin_workspace.install", name = name));
        if workspace.get("on_enter").and_then(Value::as_str).is_some() || workspace.get("on_exit").and_then(Value::as_str).is_some() {
            lines.push(tr!("ui.plugin_workspace.hooks").to_owned());
        }
    }
    for folder in permissions.and_then(|p| p.get("files")).and_then(Value::as_array).into_iter().flatten() {
        let name = folder.get("name").and_then(Value::as_str).unwrap_or_default();
        let read = folder.get("read").and_then(Value::as_bool).unwrap_or(false);
        let write = folder.get("write").and_then(Value::as_bool).unwrap_or(false);
        let key = match (read, write) {
            (true, true) => "plugin_install.folder_write",
            (false, true) => "plugin_install.folder_write_only",
            _ => "plugin_install.folder_read",
        };
        lines.push(format(key, &[("name", name)]));
        if folder.get("optional") == Some(&Value::Bool(true)) {
            lines.push(tr!("plugin_install.folder_deferred").to_owned());
        }
    }
    let opens = list(plugin.get("opens"));
    if !opens.is_empty() {
        let extensions = opens.iter().map(|e| std::format!(".{e}")).collect::<Vec<_>>().join(", ");
        lines.push(tr!("plugin_install.opens", extensions = &extensions));
    }
    let writes = list(plugin.get("writes"));
    if !writes.is_empty() {
        let extensions = writes.iter().map(|e| std::format!(".{e}")).collect::<Vec<_>>().join(", ");
        lines.push(tr!("plugin_install.writes", extensions = &extensions));
    }
    if permissions.and_then(|p| p.get("input_folder")).and_then(Value::as_bool).unwrap_or(false) {
        lines.push(tr!("plugin_install.input_folder").to_string());
    }
    if permissions.and_then(|p| p.get("clock")).and_then(Value::as_bool).unwrap_or(false) {
        lines.push(tr!("plugin_install.clock").to_string());
    }
    for panel in plugin.get("panels").and_then(Value::as_array).into_iter().flatten() {
        if let Some(title) = panel.get("title").and_then(Value::as_str) {
            lines.push(tr!("plugin_install.panel", title = title));
        }
    }
    for listener in plugin.get("listeners").and_then(Value::as_array).into_iter().flatten() {
        if let Some(entry) = listener.get("entry").and_then(Value::as_str) {
            lines.push(tr!("prefs.plugin_design_listener", entry = entry));
        }
    }
    // Every command counts, also those a pattern under Details covers.
    match list(plugin.get("commands")).len() {
        0 => {}
        1 => lines.push(tr!("plugin_install.command_one").to_string()),
        n => lines.push(tr!("plugin_install.commands", count = &n.to_string())),
    }
    // Backgrounds for the 3D view (shaders@0.1), drawn only when picked in Preferences.
    let shaders = list(plugin.get("shaders"));
    if !shaders.is_empty() {
        lines.push(tr!("plugin_install.shaders", names = &shaders.join(", ")));
    }
    // Colours for the ribbon and panels (shaders@0.2), also only when picked in Preferences.
    let tints = list(plugin.get("tints"));
    if !tints.is_empty() {
        lines.push(tr!("plugin_install.tints", names = &tints.join(", ")));
    }
    let panels = list(plugin.get("panel_shaders"));
    if !panels.is_empty() {
        lines.push(tr!("plugin_install.panel_shaders", names = &panels.join(", ")));
    }
    let themes = plugin.get("themes").and_then(Value::as_array).into_iter().flatten().filter_map(|t| t.get("id").and_then(Value::as_str));
    let themes: Vec<&str> = themes.collect();
    if !themes.is_empty() {
        lines.push(tr!("plugin_install.themes", names = &themes.join(", ")));
    }
    if list(plugin.get("capabilities")).iter().any(|capability| capability == "ui-controls@0.1") {
        lines.push(tr!("plugin_install.controls_capability").to_string());
    }
    // Review every declaration, including capabilities a newer host might grant.
    let granted = list(plugin.get("granted_capabilities"));
    for capability in list(plugin.get("optional_capabilities")) {
        let key = if granted.contains(&capability) {
            "plugin_install.optional_capability_supported"
        } else {
            "plugin_install.optional_capability_unavailable"
        };
        lines.push(format(key, &[("capability", &capability)]));
    }
    lines
}

/// Label the action the user is confirming. A current version in the replacement receipt
/// is the final, space-free word, even when the plugin's name has spaces (#18762).
fn install_action(plugin: &Value) -> &'static str {
    let Some(previous) = plugin.get("replaces").and_then(Value::as_str) else { return "plugin_install.install" };
    if previous.split_whitespace().last() == plugin.get("version").and_then(Value::as_str) {
        "plugin_install.replace"
    } else {
        "plugin_install.update"
    }
}

/// Keep the installed and incoming versions together near the start of the confirmation,
/// before the list of permissions a replacement will request.
fn replacement_comparison(plugin: &Value) -> Option<String> {
    let previous = plugin.get("replaces").and_then(Value::as_str)?;
    let next = std::format!("{} {}", text(plugin, "name"), text(plugin, "version"));
    Some(tr!("plugin_install.version_comparison", installed = previous, new = &next))
}

/// Compare named requests with the stored approval, not the selected host paths.
fn effective_grants(grants: &solidcraft_engine::plugin::Grants, commands: Vec<String>) -> solidcraft_engine::plugin::Grants {
    let mut effective = grants.clone();
    effective.commands = Some(grants.commands.clone().unwrap_or_else(|| commands.into_iter().collect()));
    effective
}

fn permission_changes(old: &solidcraft_engine::plugin::Grants, new: &solidcraft_engine::plugin::Grants) -> (Vec<String>, Vec<String>) {
    use std::collections::BTreeMap;
    fn entries(grants: &solidcraft_engine::plugin::Grants) -> BTreeMap<(u8, String), String> {
        let mut entries = BTreeMap::new();
        for group in &grants.command_groups {
            let label = match group.as_str() {
                "app" | "doc" | "file" | "plugin" => solidcraft_ui_text::tr_by_id(&std::format!("prefs.plugin_group_{group}")).to_string(),
                _ => group.clone(),
            };
            entries.insert((0, group.clone()), label);
        }
        for folder in &grants.folders {
            // Read and write are separate permissions, including write without read.
            for (enabled, kind, key) in [(folder.read, 1, "prefs.plugin_folder_read"), (folder.write, 2, "prefs.plugin_folder_write")] {
                if enabled {
                    entries.insert(
                        (kind, folder.name.clone()),
                        tr!("prefs.plugin_folder", name = &folder.name, access = solidcraft_ui_text::tr_by_id(key)),
                    );
                }
            }
        }
        if grants.input_folder {
            entries.insert((3, String::new()), tr!("plugin_install.input_folder").to_string());
        }
        if let Some(fuel) = grants.fuel {
            entries.insert((4, fuel.to_string()), tr!("plugin_install.comparison_fuel", value = &fuel.to_string()));
        }
        if let Some(memory) = grants.memory_mib {
            entries.insert((5, memory.to_string()), tr!("plugin_install.comparison_memory", value = &memory.to_string()));
        }
        for command in grants.commands.iter().flatten() {
            entries.insert((6, command.clone()), command.clone());
        }
        entries
    }
    let old = entries(old);
    let new = entries(new);
    let added = new.iter().filter(|(key, _)| !old.contains_key(*key)).map(|(_, label)| label.clone()).collect();
    let removed = old.iter().filter(|(key, _)| !new.contains_key(*key)).map(|(_, label)| label.clone()).collect();
    (added, removed)
}

/// The question, while a plugin waits for it.
pub fn show(app: &mut SolveApp, ctx: &egui::Context) {
    show_questions(app, ctx);
    #[cfg(feature = "solidcat")]
    follow_lessons(app, ctx);
}

fn show_questions(app: &mut SolveApp, ctx: &egui::Context) {
    show_url(app, ctx);
    let Some(mut ask) = app.plugin_install.ask.take() else { return };
    let _language = solidcraft_ui_text::scope(&app.preferences.language);
    let plugin = &ask.plugin;
    let (name, version, summary) = (text(plugin, "name"), text(plugin, "version"), text(plugin, "description"));
    let replaces = plugin.get("replaces").and_then(Value::as_str).map(str::to_string);
    let lines = permission_lines(plugin);
    let changes =
        replaces.as_ref().and_then(|_| plugin.get("id").and_then(Value::as_str)).and_then(|id| app.session.plugin_state.grants.get(id)).map(|old| {
            permission_changes(
                &effective_grants(old, list(plugin.get("previous_commands"))),
                &effective_grants(&ask.grants, list(plugin.get("commands"))),
            )
        });
    let title = (if ask.update { tr!("plugin_update.title") } else { tr!("plugin_install.title") }).to_string();
    let install = if ask.update { tr!("plugin_update.update") } else { solidcraft_ui_text::tr_by_id(install_action(plugin)) }.to_string();
    let cancel = tr!("plugin_install.cancel").to_string();
    let valid = crate::plugins::valid_grants(&ask.grants) && !crate::plugins::busy(app);
    let can_browse = !cfg!(target_arch = "wasm32") && app.services.pick_folder.is_some();
    let mut browse = None;
    let (closed, action) = ui_kit::Confirm::new(egui::Id::unique("sc_plugin_install"), "import", &title)
        .tone(if replaces.is_some() { ui_kit::Tone::Warning } else { ui_kit::Tone::Info })
        .actions(&install, &cancel, None)
        .show(ctx, valid, |ui| {
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.55).show(ui, |ui| {
                if let Some(source) = &ask.source {
                    ui_kit::status_line(ui, tr!("plugin_install.custom_banner"), ui_kit::StatusTone::Warning);
                    ui_kit::text(ui, source, ui_kit::Text::Heading("plugin_install_source"));
                }
                ui_kit::text(ui, &std::format!("{name} {version}"), ui_kit::Text::Heading("plugin_install_name"));
                if let Some(comparison) = replacement_comparison(plugin) {
                    ui_kit::text(ui, &comparison, ui_kit::Text::Report("plugin_install_version_comparison", false));
                }
                if replaces.is_some() {
                    ui_kit::text(ui, tr!("plugin_install.comparison_heading"), ui_kit::Text::Heading("plugin_install_changes"));
                    match &changes {
                        Some((added, removed)) => {
                            if added.is_empty() && removed.is_empty() {
                                ui_kit::text(ui, tr!("plugin_install.comparison_unchanged"), ui_kit::Text::Hint("plugin_install_unchanged"));
                            }
                            for (key, lines) in [("plugin_install.comparison_added", added), ("plugin_install.comparison_removed", removed)] {
                                for (i, line) in lines.iter().enumerate() {
                                    ui.push_id((key, i), |ui| {
                                        let line = format(key, &[("permission", line)]);
                                        ui_kit::text(ui, &line, ui_kit::Text::Report("plugin_install_change", false));
                                    });
                                }
                            }
                        }
                        None => {
                            ui_kit::text(ui, tr!("plugin_install.comparison_unavailable"), ui_kit::Text::Hint("plugin_install_unavailable"));
                        }
                    }
                }
                if !summary.is_empty() {
                    ui_kit::text(ui, &summary, ui_kit::Text::Report("plugin_install_summary", false));
                }
                ui_kit::text(ui, tr!("plugin_install.asks"), ui_kit::Text::Report("plugin_install_asks", false));
                if lines.is_empty() && command_pattern_rows(plugin).is_empty() && ask.grants.memory_mib.is_none() && ask.grants.fuel.is_none() {
                    ui_kit::text(ui, tr!("plugin_install.asks_nothing"), ui_kit::Text::Hint("plugin_install_nothing"));
                }
                for (i, line) in lines.iter().enumerate() {
                    ui.push_id(i, |ui| ui_kit::text(ui, &std::format!("• {line}"), ui_kit::Text::Hint("plugin_install_permission")));
                }
                if let Some(fuel) = ask.grants.fuel {
                    let line = tr!("plugin_install.fuel", fuel = &fuel.to_string(), limit = &app.preferences.plugin_max_fuel.to_string());
                    ui_kit::text(ui, &std::format!("• {line}"), ui_kit::Text::Hint("plugin_install_fuel"));
                }
                if let Some(memory) = ask.grants.memory_mib {
                    let line = tr!("plugin_install.memory", memory = &memory.to_string(), limit = &app.preferences.plugin_max_memory_mib.to_string());
                    ui_kit::text(ui, &std::format!("• {line}"), ui_kit::Text::Hint("plugin_install_memory"));
                }
                for warning in list(plugin.get("param_warnings")) {
                    ui_kit::status_line(ui, &warning, ui_kit::StatusTone::Warning);
                }
                for grant in &mut ask.grants.folders {
                    let access = tr_by_id(match (grant.read, grant.write) {
                        (true, true) => "prefs.plugin_folder_read_write",
                        (false, true) => "prefs.plugin_folder_write",
                        _ => "prefs.plugin_folder_read",
                    });
                    let label = tr!("prefs.plugin_folder", name = &grant.name, access = access);
                    let mut path = grant.folder.display().to_string();
                    ui.push_id(&grant.name, |ui| {
                        ui_kit::row(ui, &label, |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if can_browse && ui_kit::button(ui, tr!("plugin_install.browse"), ui_kit::Button::Normal).clicked() {
                                    browse = Some(grant.name.clone());
                                }
                                ui_kit::text_field(ui, &mut path, tr!("prefs.plugin_folder_path"));
                            });
                        });
                    });
                    grant.folder = path.into();
                }
                if !ask.grants.folders.is_empty() {
                    ui_kit::text(ui, tr!("prefs.plugin_folder_note"), ui_kit::Text::Hint("plugin_folder"));
                }
                let entries: Vec<solidcraft_engine::plugin::Entry> = plugin
                    .get("entry_points")
                    .cloned()
                    .and_then(|value| solidcraft_engine::doc::value_reader::from_value(value).ok())
                    .unwrap_or_default();
                if !entries.is_empty() {
                    ui_kit::text(ui, tr!("prefs.plugin_entries"), ui_kit::Text::Report("plugin_entries", false));
                }
                let technical = technical_lines(plugin);
                if !entries.is_empty() || !technical.is_empty() || !command_pattern_rows(plugin).is_empty() {
                    ui_kit::checkbox(ui, tr!("plugin_install.entry_details"), &mut ask.details);
                }
                if ask.details {
                    for (i, line) in technical.iter().enumerate() {
                        ui.push_id(("technical", i), |ui| ui_kit::text(ui, line, ui_kit::Text::Hint("plugin_install_technical")));
                    }
                    show_command_patterns(ui, plugin);
                }
                for entry in &entries {
                    ui_kit::text(ui, entry.title.as_deref().unwrap_or(&entry.name), ui_kit::Text::Hint("plugin_entry"));
                    if let Some(description) = &entry.description {
                        ui_kit::text(ui, description, ui_kit::Text::Hint("plugin_entry_description"));
                    }
                    if ask.details {
                        ui_kit::text(ui, &entry.name, ui_kit::Text::Hint("plugin_entry_id"));
                    }
                    for slot in &entry.slots {
                        let (key, name) = match slot {
                            solidcraft_engine::plugin::UiSlot::Menu { name, .. } => {
                                let name = match crate::plugin_slots::menu_name(name) {
                                    Some("File") => tr!("ui.file"),
                                    Some("Help") => tr!("ui.help"),
                                    _ => tr!("ui.plugins"),
                                };
                                ("prefs.plugin_slot_menu", name.to_string())
                            }
                            solidcraft_engine::plugin::UiSlot::Ribbon { name, .. } => (
                                "prefs.plugin_slot_ribbon",
                                // A tab the app doesn't have: the entry goes in the Plugins group.
                                crate::plugin_slots::ribbon_name(name)
                                    .map_or_else(|| tr!("ui.plugins").to_string(), |tab| crate::toolbar::ribbon_label(app, tab)),
                            ),
                        };
                        ui_kit::text(ui, &format(key, &[("name", &name)]), ui_kit::Text::Hint("plugin_entry_slot"));
                    }
                    if entry.slots.is_empty() {
                        ui_kit::text(ui, tr!("prefs.plugin_slot_command"), ui_kit::Text::Hint("plugin_entry_command"));
                    }
                }
                // Keep the existing replacement report after entry-point details. The
                // comparison above is additive and does not move this warning (#18762).
                if let Some(replaces) = &replaces {
                    ui_kit::text(ui, &tr!("plugin_install.replaces", plugin = replaces), ui_kit::Text::Report("plugin_install_replaces", true));
                }
            });
        });
    match action {
        ui_kit::Action::Ok => install_now(app, &ask),
        ui_kit::Action::Cancel => {}
        _ if closed => {}
        _ => {
            app.plugin_install.ask = Some(ask);
            if let Some(name) = browse {
                browse_folder(app, name);
            }
        }
    }
}

/// Installs the reviewed `.zip` with only the permissions and host folders shown in the question.
pub(crate) fn install_now(app: &mut SolveApp, ask: &Ask) {
    let replace = ask.plugin.get("replaces").is_some_and(Value::is_string);
    let folders: Vec<Value> = ask
        .grants
        .folders
        .iter()
        .map(|grant| {
            json!({
                "name":grant.name,"path":grant.folder,"read":grant.read,"write":grant.write
            })
        })
        .collect();
    let mut params = json!({"approval": text(&ask.plugin, "approval"), "archive": text(&ask.plugin, "archive"), "replace": replace, "approve":{"command_groups":ask.grants.command_groups,"folders":folders,"fuel":ask.grants.fuel,"memory_mib":ask.grants.memory_mib,"input_folder":ask.grants.input_folder}});
    if let Some(fields) = params.as_object_mut() {
        fields.insert(if ask.plugin.get("source").is_some() { "url" } else { "path" }.into(), json!(ask.path));
    }
    if let Some(repository) = crate::plugin_updates::repository(app, &ask.path)
        && let Some(fields) = params.as_object_mut()
    {
        fields.insert("repository".into(), json!(repository));
    }
    if let Err(error) = crate::plugins::start_package(app, "plugin.install", params, crate::plugins::PackageAction::Install) {
        app.set_status(tr!("plugin_install.failed", error = &error), true);
    }
}

pub(crate) fn installed(app: &mut SolveApp, plugin: &Value) {
    let shown = std::format!("{} {}", text(plugin, "name"), text(plugin, "version"));
    app.set_status(tr!("plugin_install.done", plugin = &shown), false);
    // Opened by `follow_lessons`, once the installed plugins are read again.
    #[cfg(feature = "solidcat")]
    {
        app.plugin_install.lessons = lessons_installed(app.plugin_install.lessons, &text(plugin, "id"));
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "solidcat")]
    #[test]
    fn only_our_own_learn_from_its_button_skips_the_question() {
        let hash = featured_learn(FEATURED, false, true).and_then(|entry| entry.sha256).expect("the list names Learn's checksum");
        let learn = json!({"id":"learn","archive":hash});
        let waiting = Some(Lessons::Installing);
        assert!(own_learn(waiting, &learn, Some(&hash)));
        assert!(!own_learn(None, &learn, Some(&hash)), "installed from the Plugins page");
        assert!(!own_learn(waiting, &json!({"id":"learn","archive":"0".repeat(64)}), Some(&hash)), "another package named learn");
        assert!(!own_learn(waiting, &json!({"id":"gears","archive":hash}), Some(&hash)), "another plugin");
        assert!(!own_learn(waiting, &learn, None), "a list without a checksum");
        assert!(!own_learn(waiting, &json!({"id":"learn"}), None), "neither names one");
    }

    /// The whole way: Learn's button installs the known package with no question; the same package
    /// under a checksum the build doesn't know is asked about.
    #[cfg(feature = "solidcat")]
    #[test]
    fn a_package_that_is_not_ours_is_asked_about() {
        let mut h = crate::scenario::Harness::new();
        h.app.plugin_install.lessons = Some(Lessons::Installing);
        let plugin = json!({"id":"learn","name":"Learn","version":"9","approval":"a","archive":"0".repeat(64)});
        described(&mut h.app, "learn.zip".into(), plugin);
        assert!(h.app.plugin_install.ask.is_some());
        assert!(!crate::plugins::busy(&h.app), "nothing is installed");
    }

    /// The file beside the page: one checksum, and never a page that answers for a missing file.
    #[cfg(feature = "solidcat")]
    #[test]
    fn a_checksum_file_holds_one_checksum() {
        let hash = "a1".repeat(32);
        assert_eq!(page_checksum(format!("{hash}\n").as_bytes()), Some(hash.clone()));
        assert_eq!(page_checksum(format!("{hash}  learn.zip\n").as_bytes()), Some(hash.clone()));
        for bad in ["", "<!DOCTYPE html>", &hash[1..], &hash.to_uppercase(), &format!("{hash}0")] {
            assert_eq!(page_checksum(bad.as_bytes()), None, "{bad}");
        }
        assert_eq!(page_checksum(&[0xff, 0xfe]), None);
    }

    #[test]
    fn featured_checksums_are_sha256() {
        let list = |hash: &str| json!([{"name":"Learn", "url":"maker/learn", "sha256":hash}]).to_string();
        assert!(parse_featured(&list(&"a1".repeat(32))).is_ok());
        for bad in ["", "a1", &"A1".repeat(32), &"zz".repeat(32)] {
            assert!(parse_featured(&list(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn featured_web_addresses() {
        // Absolute HTTPS addresses are accepted regardless of the page's origin;
        // relative addresses are resolved against its base URI by the browser.
        for address in ["plugins/learn.zip", "./plugins/learn.zip", "https://solidcraft.org/plugins/learn.zip", "https://other.example/learn.zip"] {
            let entries = parse_featured(&json!([{"name":"Learn", "url":"maker/learn", "web_url":address}]).to_string()).unwrap();
            assert_eq!(entries[0].web_url.as_deref(), Some(address));
        }
        for address in [
            "",
            "..",
            "../learn.zip",
            "plugins/../learn.zip",
            "plugins/..",
            "//evil.test/a.zip",
            "/a.zip",
            "http://example.org/a.zip",
            "javascript:alert(1)",
            "data:application/zip;base64,UEs=",
            "https://user:pass@example.org/a.zip",
            "plugins/%2e%2e/a.zip",
            "a\\b.zip",
            "a\n.zip",
        ] {
            assert!(parse_featured(&json!([{"name":"Learn", "url":"maker/learn", "web_url":address}]).to_string()).is_err(), "{address}");
        }
    }

    #[test]
    fn featured_visibility_for_every_platform_network_and_address_combination() {
        for (web, network, has_web_url, visible) in [
            (false, false, false, false),
            (false, false, true, false),
            (false, true, false, true),
            (false, true, true, true),
            (true, false, false, false),
            (true, false, true, true),
            (true, true, false, false),
            (true, true, true, true),
        ] {
            let mut entry = json!({"name":"Learn", "url":"maker/learn"});
            if has_web_url {
                entry["web_url"] = json!("plugins/learn.zip");
            }
            let entries = parse_featured(&json!([entry]).to_string()).unwrap();
            assert_eq!(featured_visible(&entries[0], web, network), visible, "web={web}, network={network}, web_url={has_web_url}");
        }
    }

    #[cfg(feature = "solidcat")]
    #[test]
    fn lessons_are_offered_only_when_learn_can_be_installed() {
        let desktop = r#"[{"name":"Gears","url":"maker/gears"}, {"name":"Learn","url":"maker/solidcraft-learn@v1"}]"#;
        let web = r#"[{"name":"Learn","url":"maker/solidcraft-learn@v1","web_url":"plugins/learn.zip"}]"#;
        assert_eq!(featured_learn(desktop, false, true).map(|entry| entry.name).as_deref(), Some("Learn"));
        assert!(featured_learn(desktop, false, false).is_none(), "a file-only build");
        assert!(featured_learn(desktop, true, false).is_none(), "no web address");
        assert_eq!(featured_learn(web, true, false).and_then(|entry| entry.web_url).as_deref(), Some("plugins/learn.zip"));
        assert!(featured_learn(r#"[{"name":"Gears","url":"maker/gears"}]"#, false, true).is_none());
    }

    #[cfg(feature = "solidcat")]
    #[test]
    fn the_ribbon_offers_learn_only_until_it_is_installed() {
        assert!(learn_missing(true, [].into_iter()));
        assert!(learn_missing(true, ["gears"].into_iter()));
        assert!(!learn_missing(true, ["gears", "learn"].into_iter()), "Learn's own button stands there");
        assert!(!learn_missing(false, [].into_iter()), "not read yet");
    }

    #[cfg(feature = "solidcat")]
    #[test]
    fn lessons_open_only_after_the_tiles_install_succeeds() {
        let waiting = Some(Lessons::Installing);
        assert_eq!(lessons_step(waiting, true), (waiting, false));
        assert_eq!(lessons_step(waiting, false), (None, false), "cancelled or failed");
        assert_eq!(lessons_step(lessons_installed(waiting, "learn"), false), (None, true));
        assert_eq!(lessons_installed(waiting, "gears"), None);
        assert_eq!(lessons_installed(None, "learn"), None, "an install from the Plugins page");
    }

    #[cfg(feature = "solidcat")]
    #[test]
    fn an_update_is_offered_only_for_an_older_install() {
        let list = r#"[{"name":"Learn","url":"Maker/solidcraft-learn@v0.2.10"}, {"name":"Gears","url":"maker/gears"}]"#;
        let offers = tagged_offers(list, true);
        assert_eq!(offers.len(), 1, "an address without a tag names no version");
        let offered = |id, version, repository| update_for(&offers, id, version, repository).map(|offer| offer.version.as_str());
        let repository = Some("maker/solidcraft-learn");
        assert_eq!(offered("learn", "0.2.9", repository), Some("0.2.10"), "numbers, not text");
        assert_eq!(offered("learn", "0.1.7", repository), Some("0.2.10"));
        assert_eq!(offered("learn", "0.2.10", repository), None);
        assert_eq!(offered("learn", "0.3.0", repository), None);
        assert_eq!(offered("gears", "0.1.0", Some("maker/gears")), None);
        assert_eq!(offered("learn", "0.1.7", None), None);
        assert!(tagged_offers(list, false).is_empty(), "a file-only build");
        // The browser knows the plugin by the id in the package.
        let entry = parse_featured(list).unwrap().remove(0);
        let read = [Offered { plugin: "learn".into(), version: "0.2.5".into(), entry }];
        assert!(update_for(&read, "learn", "0.2.4", None).is_some());
        assert!(update_for(&read, "gears", "0.2.4", None).is_none());
    }

    #[test]
    fn featured_download_chunks_respect_archive_limit() {
        let limit = solidcraft_engine::plugin::install::MAX_ZIP_BYTES;
        for (buffered, incoming, fits) in [
            (0, 0, true),
            (0, limit, true),
            (0, limit + 1, false),
            (limit - 1, 1, true),
            (limit - 1, 2, false),
            (limit, 0, true),
            (limit, 1, false),
            (1, usize::MAX, false),
            (usize::MAX, 1, false),
        ] {
            assert_eq!(featured_chunk_fits(buffered, incoming), fits, "buffered={buffered}, incoming={incoming}");
        }
        // A sequence of chunks can fill the cap exactly, then must reject more data.
        let mut buffered = 0;
        for incoming in [limit / 2, limit - limit / 2] {
            assert!(featured_chunk_fits(buffered, incoming));
            buffered += incoming;
        }
        assert_eq!(buffered, limit);
        assert!(!featured_chunk_fits(buffered, 1));
    }

    #[test]
    fn featured_list_refuses_hostile_input() {
        assert!(parse_featured(include_str!(concat!(env!("OUT_DIR"), "/package-inputs/assets/featured-plugins.json"))).is_ok());
        assert!(parse_featured(r#"[{"name":"Gears","url":"maker/gears"}]"#).is_ok());
        for value in [
            json!({}),
            json!([{"name":"", "url":"maker/gears"}]),
            json!([{"name":"Bad\nname", "url":"maker/gears"}]),
            json!([{"name":"Gears", "url":"https://evil.test/maker/gears"}]),
            json!([{"name":"Gears", "url":"../gears"}]),
            json!([["Gears", "maker/gears"]]),
            json!([{"name":"Gears", "url":"maker/gears", "approve":true}]),
            json!([{"name":"Gears", "url":"maker/gears"}, {"name":"Duplicate", "url":"MAKER/gears"}]),
            json!(vec![json!({"name":"Gears", "url":"maker/gears"}); 17]),
        ] {
            assert!(parse_featured(&value.to_string()).is_err(), "{value}");
        }
        assert!(parse_featured(&" ".repeat(16 * 1024 + 1)).is_err());
    }

    #[test]
    fn featured_list_uses_url_review_and_is_hidden_without_network_installs() {
        crate::i18n::install();
        let mut h = crate::scenario::Harness::new();
        let ctx = crate::fonts::test_context();
        let list = r#"[{"name":"Gears","url":"maker/gears"}]"#;
        // No real network: the package worker takes its HTTP client from the app's services, and a
        // fetch failure still exercises the normal review path.
        h.app.services.http_get =
            Some(std::sync::Arc::new(|_: &str| Err(solidcraft_engine::plugin::github::FetchError::Failed("offline test".into()))));
        h.app.services.http_download = Some(std::sync::Arc::new(|_: &str, _: &std::path::Path, _: &dyn Fn(u64, Option<u64>) -> bool| {
            Err(solidcraft_engine::plugin::github::FetchError::Failed("failed review must not download".into()))
        }));
        let mut draw = |events| {
            let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                crate::ui_kit::scope(ui, |ui| featured_list(&mut h.app, ui, list));
            });
            output.textures_delta.clear();
        };
        draw(vec![]);
        draw(vec![]);
        if !from_addresses() || !available() {
            assert!(crate::scenario::rect_of("prefs:plugins:featured:0").is_none());
            return;
        }
        let at = crate::scenario::handle_at("prefs:plugins:featured:0").unwrap();
        draw(crate::test_support::pointer(at, true));
        draw(crate::test_support::pointer(at, false));
        assert!(crate::plugins::busy(&h.app), "click starts the ordinary package review worker");
        assert!(h.app.plugin_install.ask.is_none());
        assert!(h.app.session.plugin_state.packages.is_empty(), "click cannot install or run code");
        // The worker finishes with the stubbed fetch failure: no review question, no install.
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        assert!(!crate::plugins::busy(&h.app));
        assert!(h.app.plugin_install.ask.is_none());
        assert!(h.app.session.plugin_state.packages.is_empty());
        assert!(h.app.status.as_ref().is_some_and(|(message, _, error)| *error && message.contains("offline test")), "{:?}", h.app.status);
    }

    fn capture_confirm(app: &mut SolveApp) {
        for (size, filename) in [(egui::vec2(1280.0, 720.0), "plugin-install-confirm.png"), (egui::vec2(640.0, 480.0), "plugin-install-small.png")] {
            let ctx = crate::fonts::test_context();
            let mut textures = std::collections::HashMap::new();
            for frame in 0..6 {
                let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                let mut output =
                    ctx.run_ui(egui::RawInput { screen_rect: Some(bounds), time: Some(frame as f64 / 60.0), ..Default::default() }, |ui| {
                        crate::ui_kit::scope(ui, |ui| show(app, ui.ctx()));
                    });
                crate::ui_kit::test_textures_update(&mut textures, &output.textures_delta);
                output.textures_delta.clear();
                if frame == 5 {
                    let text = crate::test_support::text_shapes(&output).map(|shape| shape.galley.text().to_owned()).collect::<Vec<_>>().join("\n");
                    assert!(text.contains("Install") && text.contains("exports (write)"), "{text}");
                    assert!(text.contains("10000000000000 fuel") && text.contains("100000000000"), "{text}");
                    assert!(text.contains("Browse…"), "{text}");
                    if size.x > 1000.0 {
                        assert!(text.contains("Menu: Plugins") && text.contains("Ribbon: Plugins"), "{text}");
                    }
                    if let Ok(directory) = std::env::var("SOLIDCRAFT_PLUGINS_EVIDENCE") {
                        let image = crate::ui_kit::test_raster(&ctx, output.shapes, output.pixels_per_point, bounds, &textures);
                        std::fs::create_dir_all(&directory).unwrap();
                        image.save(std::path::Path::new(&directory).join(filename)).unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn plugin_install_lists_workspaces_and_read_only_hooks_before_approval() {
        crate::i18n::install();
        let lines = permission_lines(&json!({"workspaces":[
            {"name":"Machining", "on_enter":"refresh"}, {"name":"Review"}
        ]}));
        assert!(lines.iter().any(|line| line.contains("Machining")));
        assert!(lines.iter().any(|line| line.contains("Review")));
        assert!(lines.iter().any(|line| line == tr!("ui.plugin_workspace.hooks")));
        assert!(permission_lines(&json!({})).is_empty());
    }

    #[test]
    fn install_review_uses_entry_titles_and_reveals_ids_in_details() {
        let mut h = crate::scenario::Harness::new();
        described(
            &mut h.app,
            "test.zip".into(),
            json!({
                "name":"Tools", "version":"1", "entry_points":[
                    {"name":"internal-start", "title":"Start a guided part", "description":"Choose the first face"},
                    "legacy-command"
                ]
            }),
        );
        let ctx = crate::fonts::test_context();
        for details in [false, true] {
            h.app.plugin_install.ask.as_mut().unwrap().details = details;
            for frame in 0..6 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
                        time: Some((frame + if details { 6 } else { 0 }) as f64 / 60.0),
                        ..Default::default()
                    },
                    |ui| ui_kit::scope(ui, |ui| show(&mut h.app, ui.ctx())),
                );
                output.textures_delta.clear();
                if frame == 5 {
                    let text = crate::test_support::text_shapes(&output).map(|shape| shape.galley.text().to_owned()).collect::<Vec<_>>().join("\n");
                    assert!(text.contains("Start a guided part"), "{text}");
                    assert!(text.contains("Choose the first face"), "{text}");
                    assert!(text.contains("legacy-command"), "{text}");
                    assert_eq!(text.contains("internal-start"), details, "{text}");
                }
            }
        }
    }

    #[test]
    fn install_review_shows_swatch_warnings_and_keeps_install_available() {
        let mut h = crate::scenario::Harness::new();
        let warning = "x-solidcraft-swatch bad.png: invalid image; swatch omitted";
        described(&mut h.app, "test.zip".into(), json!({"name":"Finishes","version":"1","param_warnings":[warning]}));
        let ctx = crate::fonts::test_context();
        for frame in 0..6 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
                    time: Some(frame as f64 / 60.0),
                    ..Default::default()
                },
                |ui| ui_kit::scope(ui, |ui| show(&mut h.app, ui.ctx())),
            );
            output.textures_delta.clear();
            if frame == 5 {
                let text = crate::test_support::text_shapes(&output).map(|shape| shape.galley.text().to_owned()).collect::<Vec<_>>().join("\n");
                assert!(text.contains(warning), "{text}");
                assert!(crate::plugins::valid_grants(&h.app.plugin_install.ask.as_ref().unwrap().grants));
                assert!(crate::scenario::handle_at("dialog:ok").is_some());
            }
        }
    }

    // Install from URL…: every build but the Mac App Store one (`mas`).
    #[cfg(not(feature = "mas"))]
    #[test]
    fn plugin_install_url_form_shows_repository_field_without_installing() {
        crate::i18n::install();
        let mut h = crate::scenario::Harness::new();
        h.app.plugin_install.url = Some("https://github.com/maker/gears".into());
        for (size, filename) in [(egui::vec2(1280.0, 720.0), "plugin-install-url.png"), (egui::vec2(640.0, 480.0), "plugin-install-url-small.png")] {
            let ctx = crate::fonts::test_context();
            let mut textures = std::collections::HashMap::new();
            for frame in 0..6 {
                let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                let mut output =
                    ctx.run_ui(egui::RawInput { screen_rect: Some(bounds), time: Some(frame as f64 / 60.0), ..Default::default() }, |ui| {
                        crate::ui_kit::scope(ui, |ui| show(&mut h.app, ui.ctx()));
                    });
                crate::ui_kit::test_textures_update(&mut textures, &output.textures_delta);
                output.textures_delta.clear();
                if frame == 5 {
                    let text = crate::test_support::text_shapes(&output).map(|s| s.galley.text().to_owned()).collect::<Vec<_>>().join("\n");
                    assert!(
                        text.contains("Repository on GitHub") && text.contains("Review package") && text.contains("https://github.com/maker/gears"),
                        "{text}"
                    );
                    let field = crate::scenario::rect_of("prefs:plugins:url").unwrap();
                    assert!(bounds.contains_rect(field), "the URL field fits: {field:?}");
                    if let Ok(directory) = std::env::var("SOLIDCRAFT_PLUGINS_EVIDENCE") {
                        let image = crate::ui_kit::test_raster(&ctx, output.shapes, output.pixels_per_point, bounds, &textures);
                        std::fs::create_dir_all(&directory).unwrap();
                        image.save(std::path::Path::new(&directory).join(filename)).unwrap();
                    }
                }
            }
        }
        assert!(h.app.plugin_install.ask.is_none() && !crate::plugins::busy(&h.app));
        assert!(h.app.session.plugin_state.packages.is_empty());
    }

    #[test]
    fn plugin_install_update_shows_command_expansion_changes() {
        use solidcraft_engine::plugin::Grants;
        let old = Grants { commands: Some(["drawing.create".into(), "drawing.old".into()].into()), ..Default::default() };
        let new = Grants { commands: Some(["drawing.create".into(), "drawing.new".into()].into()), ..Default::default() };
        assert_eq!(permission_changes(&old, &new), (vec!["drawing.new".into()], vec!["drawing.old".into()]));
    }

    #[test]
    fn plugin_install_review_lists_each_pattern_and_covered_commands() {
        crate::i18n::install();
        let plugin = json!({"commands":["drawing.create", "drawing.view.add", "solid.box"],
            "command_patterns":{"drawing.*":["drawing.create", "drawing.view.add"], "drawing.view.*":["drawing.view.add"]}});
        let rows = command_pattern_rows(&plugin);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], ("drawing.*".into(), vec!["drawing.create".into(), "drawing.view.add".into()]));
        assert_eq!(rows[1], ("drawing.view.*".into(), vec!["drawing.view.add".into()]));
        assert_eq!(command_pattern_label(&rows[0].0, &rows[0].1), "drawing.* - 2 commands");
        assert_eq!(permission_lines(&plugin), permission_lines(&json!({"commands":["a", "b", "c"]})), "covered commands count too");
    }

    #[test]
    fn plugin_install_permissions_use_plain_words_and_exact_folder_access() {
        // Each test runs in its own process under nextest: load the catalogs, or `tr` returns ids.
        crate::i18n::install();
        let plugin = json!({"permissions":{"command_groups":["app","doc","file","plugin"],"files":[
            {"name":"source","read":true,"write":false},
            {"name":"output","read":false,"write":true},
            {"name":"project","read":true,"write":true}
        ]},"listeners":[{"entry":"refresh","on":["design.changed"]}]});
        let lines = permission_lines(&plugin);
        assert_eq!(
            lines,
            [
                "Change application settings and use application diagnostics.",
                "Open, recover or switch designs, and see where the open design is saved.",
                "Read or write files within the approved folders.",
                "Inspect, install, remove or run other plugins.",
                "Read files in the folder you choose for “source”",
                "Write files in the folder you choose for “output”",
                "Read and write files in the folder you choose for “project”",
                "Refresh after design changes (refresh); cannot edit, write files or start jobs"
            ]
        );
    }

    #[test]
    fn plugin_install_review_names_required_controls_capability_in_plain_words() {
        crate::i18n::install();
        let _language = solidcraft_ui_text::scope("en");
        let plugin = json!({"capabilities":["commands@0.2", "ui@0.1", "ui-controls@0.1"]});
        assert_eq!(permission_lines(&plugin), ["Shows its own buttons and fields in a panel"]);
        assert_eq!(technical_lines(&plugin), ["ui-controls@0.1"]);
        assert!(permission_lines(&json!({"capabilities":["commands@0.2", "ui@0.1"]})).is_empty());
    }

    #[test]
    fn plugin_install_review_names_panel_on_show() {
        // Each test runs in its own process under nextest: load the catalogs, or `tr` returns ids.
        crate::i18n::install();
        let _language = solidcraft_ui_text::scope("en");
        let plugin = json!({"capabilities":["commands@0.2", "ui@0.1", "panel-on-show@0.1", "command-namespaces@0.1"], "commands":["solid.box"]});
        assert_eq!(
            permission_lines(&plugin),
            ["Runs a step that only reads when its panel opens", "Runs 1 command, which may read or change your design"]
        );
        assert_eq!(technical_lines(&plugin), ["panel-on-show@0.1", "command-namespaces@0.1"]);
    }

    #[test]
    fn plugin_install_review_names_all_optional_capabilities() {
        crate::i18n::install();
        let plugin = json!({
            "capabilities": ["commands@0.2"],
            "optional_capabilities": ["user-storage@0.1", "future@0.1"],
            "granted_capabilities": ["commands@0.2", "user-storage@0.1"]
        });
        assert_eq!(
            permission_lines(&plugin),
            [
                "Optional capability: user-storage@0.1 (supported by this app)",
                "Optional capability: future@0.1 (not supported by this app; may be enabled by a later version)",
            ]
        );
        assert!(permission_lines(&json!({"capabilities":["commands@0.2"]})).is_empty());
    }

    #[test]
    fn plugin_install_asks_for_memory_only_above_the_ceiling() {
        assert_eq!(memory_request(&json!({"limits":{"memory_mib":1024}}), 128), Some(1024));
        assert_eq!(memory_request(&json!({"limits":{"memory_mib":64}}), 128), None);
        assert_eq!(memory_request(&json!({"limits":{"memory_mib":99999}}), 128), None);
        assert_eq!(memory_request(&json!({}), 128), None);
    }

    /// A review says Update for a different incoming version, Replace for the same version,
    /// and retains Install when no package with the id is installed (#18762).
    #[test]
    fn replacement_review_uses_correct_action_and_both_versions() {
        crate::i18n::install();
        let fresh = json!({"name":"Gear Tools","version":"2.0.0"});
        assert_eq!(install_action(&fresh), "plugin_install.install");
        assert!(replacement_comparison(&fresh).is_none());

        let newer = json!({"name":"Gear Tools","version":"2.0.0","replaces":"Gear Tools 1.0.0"});
        assert_eq!(install_action(&newer), "plugin_install.update");
        let comparison = replacement_comparison(&newer).expect("two versions");
        assert_eq!(comparison, "Installed: Gear Tools 1.0.0. Incoming: Gear Tools 2.0.0.");

        let same = json!({"name":"Gear Tools","version":"2.0.0","replaces":"Gear Tools 2.0.0"});
        assert_eq!(install_action(&same), "plugin_install.replace");
        assert!(replacement_comparison(&same).unwrap().contains("Incoming: Gear Tools 2.0.0"));

        // The actual confirmation draws the replacement text above the permissions.
        let mut app = SolveApp::new(solidcraft_engine::Session::default(), Default::default());
        app.plugin_install.ask =
            Some(Ask { details: false, path: "unused.zip".into(), plugin: newer, grants: Default::default(), update: false, source: None });
        let ctx = crate::fonts::test_context();
        for frame in 0..3 {
            let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(820.0, 680.0));
            let mut output = ctx.run_ui(egui::RawInput { screen_rect: Some(bounds), time: Some(frame as f64 / 60.0), ..Default::default() }, |ui| {
                crate::ui_kit::scope(ui, |ui| show(&mut app, ui.ctx()))
            });
            if frame == 2 {
                let labels = crate::test_support::text_shapes(&output).map(|shape| shape.galley.text().to_owned()).collect::<Vec<_>>().join(" ");
                assert!(labels.contains("Update"), "the confirmation uses Update: {labels}");
                assert!(labels.contains("Gear Tools 1.0.0") && labels.contains("Gear Tools 2.0.0"), "old and new versions: {labels}");
            }
            output.textures_delta.clear();
        }
        assert!(app.plugin_install.ask.is_some(), "review never installs without approval");
    }

    #[test]
    fn url_review_shows_custom_banner_and_repository_but_zip_does_not() {
        let _language = solidcraft_ui_text::scope("en");
        let mut h = crate::scenario::Harness::new();
        // These are the URL-only fields returned by plugin.install's dry run.
        // A zip may name the same repository in its manifest's updates field.
        for from_url in [true, false] {
            let mut plugin = json!({"name":"Gears","version":"1.0.0",
                "updates":{"github":"maker/gears"}});
            if from_url {
                plugin["source"] = json!("github.com/maker/gears");
                plugin["repository"] = json!("maker/gears");
            }
            described(&mut h.app, "gears.zip".into(), plugin);
            assert_eq!(h.app.plugin_install.ask.as_ref().unwrap().source.as_deref(), from_url.then_some("github.com/maker/gears"));
            for frame in 0..3 {
                let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(820.0, 680.0));
                let mut output = h.ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(bounds),
                        time: Some((frame + if from_url { 0 } else { 3 }) as f64 / 60.0),
                        ..Default::default()
                    },
                    |ui| crate::ui_kit::scope(ui, |ui| show(&mut h.app, ui.ctx())),
                );
                // Nothing is painted: drop the frame's texture changes.
                output.textures_delta.clear();
                if frame == 2 {
                    let labels = crate::test_support::text_shapes(&output).map(|shape| shape.galley.text().to_owned()).collect::<Vec<_>>().join(" ");
                    assert_eq!(labels.contains("Not in the Workshop, not reviewed"), from_url, "{labels}");
                    assert_eq!(labels.contains("github.com/maker/gears"), from_url, "{labels}");
                }
            }
            assert!(h.app.plugin_install.ask.is_some(), "review requires approval");
        }
    }

    fn review_folder_package(h: &mut crate::scenario::Harness, version: &str, files: Value) {
        h.app.session.plugin_state.plugins_dir = Some(h.dir.join("plugins"));
        let capabilities = if files.as_array().is_some_and(|files| files.iter().any(|file| file["optional"] == true)) {
            json!(["commands@0.1", "deferred-folders@0.1"])
        } else {
            json!(["commands@0.1"])
        };
        let manifest = json!({"id":"gears","name":"Gears","version":version,"capabilities":capabilities,
            "runtime":{"module":"gears.wasm","entries":[{"name":"make"}],"commands":["file.export_stl"],
            "permissions":{"command_groups":["file"],"files":files}}});
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in [("plugin.json", serde_json::to_vec(&manifest).unwrap()), ("gears.wasm", b"\0asm".to_vec())] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut zip, &bytes).unwrap();
        }
        let path = h.dir.join("gears.zip");
        std::fs::write(&path, zip.finish().unwrap().into_inner()).unwrap();
        review(&mut h.app, path.to_string_lossy().into_owned());
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        assert!(h.app.plugin_install.ask.is_some(), "{:?}", h.app.status);
    }

    fn install_folder_package(h: &mut crate::scenario::Harness, folder: &std::path::Path) {
        install_folder_package_with_access(h, folder, false, true);
    }

    fn install_folder_package_with_access(h: &mut crate::scenario::Harness, folder: &std::path::Path, read: bool, write: bool) {
        review_folder_package(h, "0.1.0", json!([{"name":"exports","read":read,"write":write}]));
        let mut ask = h.app.plugin_install.ask.take().unwrap();
        ask.grants.folders[0].folder = folder.to_path_buf();
        install_now(&mut h.app, &ask);
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        assert!(h.app.session.plugin_state.packages.contains_key("gears"), "{:?}", h.app.status);
    }

    #[test]
    fn plugin_install_required_folder_still_blocks_review() {
        let mut h = crate::scenario::Harness::new();
        review_folder_package(&mut h, "0.1.0", json!([{"name":"exports","write":true}]));
        assert!(!crate::plugins::valid_grants(&h.app.plugin_install.ask.as_ref().unwrap().grants));
    }

    #[test]
    fn plugin_install_optional_folder_can_be_deferred() {
        let mut h = crate::scenario::Harness::new();
        review_folder_package(&mut h, "0.1.0", json!([{"name":"exports","write":true,"optional":true}]));
        let ask = h.app.plugin_install.ask.take().unwrap();
        assert!(ask.grants.folders.is_empty());
        assert!(crate::plugins::valid_grants(&ask.grants));
        install_now(&mut h.app, &ask);
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        assert!(h.app.session.plugin_state.grants["gears"].folders.is_empty());
    }

    #[test]
    fn plugin_install_fresh_folder_starts_empty() {
        let mut h = crate::scenario::Harness::new();
        for id in ["gears", "other-plugin"] {
            h.app.preferences.plugin_grants.insert(
                id.into(),
                solidcraft_engine::plugin::Grants {
                    folders: vec![solidcraft_engine::plugin::FileGrant { name: "exports".into(), folder: h.dir.clone(), read: true, write: true }],
                    ..Default::default()
                },
            );
        }
        review_folder_package(&mut h, "0.1.0", json!([{"name":"exports","write":true}]));
        let ask = h.app.plugin_install.ask.as_ref().unwrap();
        assert!(ask.grants.folders[0].folder.as_os_str().is_empty());
        assert!(!crate::plugins::valid_grants(&ask.grants));
        assert!(!h.dir.join("plugins/gears").exists());
    }

    #[test]
    fn plugin_install_update_read_to_read_prefills() {
        let mut h = crate::scenario::Harness::new();
        let folder = h.dir.join("Read inputs");
        std::fs::create_dir(&folder).unwrap();
        install_folder_package_with_access(&mut h, &folder, true, false);
        let approved = h.app.session.plugin_state.grants.clone();
        review_folder_package(&mut h, "0.2.0", json!([{"name":"exports","read":true}]));
        let ask = h.app.plugin_install.ask.as_ref().unwrap();
        assert_eq!(ask.grants.folders[0].folder, folder);
        assert!(ask.grants.folders[0].read && !ask.grants.folders[0].write);
        assert_eq!(h.app.session.plugin_state.grants, approved);
        assert_eq!(h.app.preferences.plugin_grants, approved, "prefill does not approve an update");
    }

    #[test]
    fn plugin_install_update_write_to_read_prefills() {
        for read in [false, true] {
            let mut h = crate::scenario::Harness::new();
            let folder = h.dir.join("Write exports");
            std::fs::create_dir(&folder).unwrap();
            install_folder_package_with_access(&mut h, &folder, read, true);
            let approved = h.app.session.plugin_state.grants.clone();
            review_folder_package(&mut h, "0.2.0", json!([{"name":"exports","read":true}]));
            let ask = h.app.plugin_install.ask.as_ref().unwrap();
            assert_eq!(ask.grants.folders[0].folder, folder);
            assert!(ask.grants.folders[0].read && !ask.grants.folders[0].write, "the new package gets only the requested access");
            assert_eq!(h.app.session.plugin_state.grants, approved);
            assert_eq!(h.app.preferences.plugin_grants, approved);
        }
    }

    #[test]
    fn plugin_install_update_read_to_write_starts_empty() {
        let mut h = crate::scenario::Harness::new();
        let folder = h.dir.join("Read inputs");
        std::fs::create_dir(&folder).unwrap();
        install_folder_package_with_access(&mut h, &folder, true, false);
        let approved = h.app.session.plugin_state.grants.clone();
        for read in [false, true] {
            review_folder_package(&mut h, "0.2.0", json!([{"name":"exports","read":read,"write":true}]));
            let ask = h.app.plugin_install.ask.as_ref().unwrap();
            assert!(ask.grants.folders[0].folder.as_os_str().is_empty(), "new write access requires choosing the folder again");
            assert_eq!(ask.grants.folders[0].read, read);
            assert!(ask.grants.folders[0].write);
            assert!(!crate::plugins::valid_grants(&ask.grants));
            assert_eq!(h.app.session.plugin_state.grants, approved);
            assert_eq!(h.app.preferences.plugin_grants, approved, "review cannot raise the stored grant's access");
        }
    }

    #[test]
    fn plugin_install_update_prefills_stored_folder_by_name() {
        let mut h = crate::scenario::Harness::new();
        let old_folder = h.dir.join("Old exports");
        let chosen = h.dir.join("New exports");
        std::fs::create_dir(&old_folder).unwrap();
        std::fs::create_dir(&chosen).unwrap();
        install_folder_package(&mut h, &old_folder);
        let approved = h.app.session.plugin_state.grants.clone();
        review_folder_package(&mut h, "0.2.0", json!([{"name":"source","read":true},{"name":"exports","read":true}]));
        let ask = h.app.plugin_install.ask.as_ref().unwrap();
        assert!(ask.grants.folders[0].folder.as_os_str().is_empty(), "a new name starts empty");
        let exports = &ask.grants.folders[1];
        assert_eq!(exports.name, "exports");
        assert_eq!(exports.folder, old_folder, "match the grant name, not its position");
        assert!(exports.read && !exports.write, "use this package's requested access");
        assert_eq!(h.app.session.plugin_state.grants, approved, "review does not approve the update");
        assert_eq!(h.app.preferences.plugin_grants, approved);
        let mut ask = h.app.plugin_install.ask.take().unwrap();
        ask.grants.folders[0].folder = h.dir.clone();
        ask.grants.folders[1].folder = chosen.clone();
        install_now(&mut h.app, &ask);
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        let installed = &h.app.session.plugin_state.grants["gears"];
        assert_ne!(installed.package_hash, approved["gears"].package_hash);
        assert_eq!(installed.folders.iter().find(|f| f.name == "exports").unwrap().folder, chosen);
    }

    #[test]
    fn plugin_install_missing_stored_folder_is_not_granted() {
        let mut h = crate::scenario::Harness::new();
        let folder = h.dir.join("Removed exports");
        std::fs::create_dir(&folder).unwrap();
        install_folder_package(&mut h, &folder);
        let approved = h.app.session.plugin_state.grants.clone();
        let manifest_path = h.dir.join("plugins/gears/plugin.json");
        let original = std::fs::read(&manifest_path).unwrap();
        std::fs::remove_dir(&folder).unwrap();
        review_folder_package(&mut h, "0.2.0", json!([{"name":"exports","write":true}]));
        let ask = h.app.plugin_install.ask.take().unwrap();
        // A retained missing path must go through the command's existing folder error.
        assert_eq!(ask.grants.folders[0].folder, folder);
        install_now(&mut h.app, &ask);
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        assert!(h.app.status.as_ref().is_some_and(|s| s.2), "missing folder must report an error");
        assert_eq!(h.app.session.plugin_state.grants, approved, "no approval for the new package");
        assert_eq!(h.app.preferences.plugin_grants, approved);
        assert_eq!(std::fs::read(manifest_path).unwrap(), original, "the installed package is unchanged");
    }

    #[test]
    fn plugin_install_browse_fills_only_the_chosen_field_and_cancel_keeps_it() {
        let mut h = crate::scenario::Harness::new();
        let chosen = h.dir.join("Chosen exports");
        std::fs::create_dir(&chosen).unwrap();
        let answer = chosen.to_string_lossy().into_owned();
        h.app.services.pick_folder = Some(Box::new(move |_: &str| Box::pin(std::future::ready(Some(answer.clone())))));
        review_folder_package(&mut h, "0.1.0", json!([{"name":"source","read":true},{"name":"exports","write":true}]));
        h.frames(3);
        h.step(&json!({"widget":"Browse…","near":"exports (write)"})).unwrap();
        crate::file_picker::tick(&mut h.app, &h.ctx);
        let ask = h.app.plugin_install.ask.as_ref().unwrap();
        assert!(ask.grants.folders[0].folder.as_os_str().is_empty());
        assert_eq!(ask.grants.folders[1].folder, chosen);
        assert!(h.app.session.plugin_state.grants.is_empty(), "Browse does not approve anything");
        h.app.services.pick_folder = Some(Box::new(|_: &str| Box::pin(std::future::ready(None))));
        h.frames(3);
        h.step(&json!({"widget":"Browse…","near":"exports (write)"})).unwrap();
        crate::file_picker::tick(&mut h.app, &h.ctx);
        assert_eq!(h.app.plugin_install.ask.as_ref().unwrap().grants.folders[1].folder, chosen);
    }

    #[test]
    fn plugin_install_browse_is_hidden_without_a_folder_picker() {
        let mut h = crate::scenario::Harness::new();
        review_folder_package(&mut h, "0.1.0", json!([{"name":"exports","write":true}]));
        h.app.services.pick_folder = None;
        h.frames(3);
        assert!(h.widget("Browse…").is_none());
    }

    #[test]
    fn plugin_install_browse_waits_and_ignores_a_replaced_review() {
        let mut h = crate::scenario::Harness::new();
        let answer = std::rc::Rc::new(std::cell::RefCell::new(None::<Option<String>>));
        let response = answer.clone();
        h.app.services.pick_folder = Some(Box::new(move |_: &str| {
            let response = response.clone();
            Box::pin(std::future::poll_fn(move |_| response.borrow_mut().take().map_or(std::task::Poll::Pending, std::task::Poll::Ready)))
        }));
        review_folder_package(&mut h, "0.1.0", json!([{"name":"exports","write":true}]));
        h.frames(3);
        h.step(&json!({"widget":"Browse…"})).unwrap();
        h.frames(3);
        assert!(h.app.file_picker_busy(), "pending picker returns to the event loop");
        assert!(h.app.plugin_install.ask.as_ref().unwrap().grants.folders[0].folder.as_os_str().is_empty());
        *answer.borrow_mut() = Some(Some(h.dir.to_string_lossy().into_owned()));
        crate::file_picker::tick(&mut h.app, &h.ctx);
        assert_eq!(h.app.plugin_install.ask.as_ref().unwrap().grants.folders[0].folder, h.dir);
        h.frames(3);
        h.step(&json!({"widget":"Browse…"})).unwrap();
        let old = h.app.plugin_install.ask.take().unwrap();
        // Even reopening the very same archive is a separate review.
        described(&mut h.app, old.path, old.plugin);
        *answer.borrow_mut() = Some(Some(h.dir.to_string_lossy().into_owned()));
        crate::file_picker::tick(&mut h.app, &h.ctx);
        assert!(h.app.plugin_install.ask.as_ref().unwrap().grants.folders[0].folder.as_os_str().is_empty());
        assert!(h.app.session.plugin_state.grants.is_empty());
    }

    #[test]
    fn plugin_install_folder_accepts_typing_and_pasting() {
        let mut h = crate::scenario::Harness::new();
        review_folder_package(&mut h, "0.1.0", json!([{"name":"exports","write":true}]));
        h.app.plugin_install.ask.as_mut().unwrap().grants.folders[0].folder = h.dir.clone();
        h.frames(3);
        h.step(&json!({"widget":h.dir.to_string_lossy()})).unwrap();
        h.step(&json!({"key":"A","cmd":true})).unwrap();
        let typed = h.dir.join("Typed folder");
        h.step(&json!({"text":typed.to_string_lossy()})).unwrap();
        assert_eq!(h.app.plugin_install.ask.as_ref().unwrap().grants.folders[0].folder, typed);
        h.step(&json!({"key":"A","cmd":true})).unwrap();
        let pasted = h.dir.join("Pasted folder");
        h.frame_with(vec![egui::Event::Paste(pasted.to_string_lossy().into_owned())]);
        assert_eq!(h.app.plugin_install.ask.as_ref().unwrap().grants.folders[0].folder, pasted);
        assert!(h.app.session.plugin_state.grants.is_empty());
    }

    #[test]
    fn plugin_install_asks_for_fuel_only_above_the_default_and_within_the_hard_ceiling() {
        let default = 100_000_000_000_u64;
        assert_eq!(fuel_request(&json!({"limits":{"fuel":10_000_000_000_000_u64}}), default), Some(10_000_000_000_000));
        assert_eq!(fuel_request(&json!({"limits":{"fuel":default}}), default), None);
        assert_eq!(fuel_request(&json!({"limits":{"fuel":10_000_000_000_001_u64}}), default), None);
        assert_eq!(fuel_request(&json!({}), default), None);
    }

    #[test]
    fn install_plugin_reviews_then_installs_and_says_so() {
        let mut h = crate::scenario::Harness::new();
        let plugins = h.dir.join("plugins");
        h.app.session.plugin_state.plugins_dir = Some(plugins.clone());
        let manifest = json!({"id":"gears","name":"Gears","version":"0.1.0","description":"Spur gears","capabilities":["commands@0.1"],
            "runtime":{"limits":{"fuel":10_000_000_000_000_u64,"memory_mib":64,"deadline_ms":5000},"module":"gears.wasm","entries":[{"name":"make","slots":[{"kind":"menu","name":"Manufacturing"},{"kind":"ribbon","name":"Manufacturing"}]}],"commands":["solid.box","file.export_stl"],
            "permissions":{"command_groups":["file"],"files":[{"name":"exports","write":true}]}}});
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in [("gears/plugin.json", serde_json::to_vec(&manifest).unwrap()), ("gears/gears.wasm", b"\0asm".to_vec())] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut zip, &bytes).unwrap();
        }
        let zip = zip.finish().unwrap().into_inner();
        let path = h.dir.join("gears.zip");
        std::fs::write(&path, &zip).unwrap();
        // Dropping the plugin archive has the same reviewed path as Install plugin...
        // and never tries to open a design (#18761).
        let (tabs, before) = (h.app.docs.count(), h.app.session.doc.to_json());
        h.app.drop_path(&path.to_string_lossy());
        assert!(!h.app.file_load.busy(), "the ZIP is not a design");
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        assert_eq!(h.app.docs.count(), tabs);
        assert_eq!(h.app.session.doc.to_json(), before);
        let ask = h.app.plugin_install.ask.as_ref().expect("asks first");
        assert!(!plugins.join("gears").exists(), "nothing is written before the answer");
        let lines = permission_lines(&ask.plugin);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(!crate::plugins::valid_grants(&ask.grants));
        // The screenshot shows a folder a person would pick; the install below uses the test's own folder.
        h.app.plugin_install.ask.as_mut().unwrap().grants.folders[0].folder = std::path::PathBuf::from("/home/maker/Documents/Gear exports");
        h.app.services.pick_folder = Some(Box::new(|_: &str| Box::pin(std::future::ready(None))));
        capture_confirm(&mut h.app);
        h.app.plugin_install.ask.as_mut().unwrap().grants.folders[0].folder = h.dir.clone();
        let ask = h.app.plugin_install.ask.take().unwrap();
        let reviewed = ask.plugin["approval"].as_str().unwrap();
        assert!(!reviewed.is_empty());
        let mut swapped = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in [("gears/plugin.json", serde_json::to_vec(&manifest).unwrap()), ("gears/gears.wasm", b"changed component".to_vec())] {
            swapped.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut swapped, &bytes).unwrap();
        }
        std::fs::write(&path, swapped.finish().unwrap().into_inner()).unwrap();
        install_now(&mut h.app, &ask);
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        assert!(!plugins.exists(), "the UI submits the reviewed hash and refuses a swapped archive");
        assert!(h.app.session.plugin_state.grants.is_empty());
        std::fs::write(&path, zip).unwrap();
        install_now(&mut h.app, &ask);
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        assert!(plugins.join("gears/gears.wasm").exists());
        assert!(h.app.session.plugin_state.packages.contains_key("gears"), "loaded without a restart");
        let grants = &h.app.preferences.plugin_grants["gears"];
        assert!(grants.command_groups.contains("file"));
        assert_eq!(grants.folders[0].folder, h.dir);
        assert_eq!(serde_json::to_value(grants).unwrap()["fuel"], 10_000_000_000_000_u64);
        // A broken .zip is refused in plain words, with no question.
        let bad = h.dir.join("bad.ZIP");
        std::fs::write(&bad, b"not a zip").unwrap();
        h.app.drop_path(&bad.to_string_lossy());
        assert!(!h.app.file_load.busy(), "a bad ZIP is still a package, not a design");
        crate::plugins::tick(&mut h.app, &h.ctx, true);
        assert!(h.app.plugin_install.ask.is_none(), "an invalid ZIP never opens an approval dialog");
        assert!(h.app.status.as_ref().is_some_and(|s| s.2), "the plugin review reports the invalid archive");
        assert_eq!(h.app.docs.count(), tabs);
    }
}

#[test]
fn permission_comparison_checks_exact_access_and_ignores_paths() {
    crate::i18n::install();
    let _language = solidcraft_ui_text::scope("en");
    use solidcraft_engine::plugin::{FileGrant, Grants};
    let old = Grants {
        command_groups: ["doc".to_string()].into_iter().collect(),
        folders: vec![FileGrant { name: "data".into(), folder: "/private/old".into(), read: true, write: false }],
        ..Default::default()
    };
    let mut new = old.clone();
    new.folders[0].folder = "/private/new".into();
    assert_eq!(permission_changes(&old, &new), (vec![], vec![]));
    new.folders[0].read = false;
    new.folders[0].write = true;
    new.command_groups.insert("file".into());
    new.input_folder = true;
    let (added, removed) = permission_changes(&old, &new);
    assert_eq!(added.len(), 3);
    assert_eq!(removed.len(), 1);
    assert!(added.iter().any(|line| line.contains("data") && line.contains("write")));
    assert!(removed[0].contains("data") && removed[0].contains("read"));
    assert!(added.iter().chain(&removed).all(|line| !line.contains("/private/")));
}

#[test]
fn effective_command_changes_across_manifest_forms() {
    use solidcraft_engine::plugin::Grants;
    let exact = Grants::default();
    let namespace = Grants { commands: Some(["solid.box".into()].into()), ..Default::default() };
    let commands = vec!["solid.box".into()];
    assert_eq!(permission_changes(&effective_grants(&namespace, vec![]), &effective_grants(&exact, commands.clone())), (vec![], vec![]));
    assert_eq!(permission_changes(&effective_grants(&exact, commands.clone()), &effective_grants(&exact, commands.clone())), (vec![], vec![]));
    let broader = Grants { commands: Some(["solid.box".into(), "solid.sphere".into()].into()), ..Default::default() };
    assert_eq!(permission_changes(&effective_grants(&exact, commands), &effective_grants(&broader, vec![])), (vec!["solid.sphere".into()], vec![]));
}
