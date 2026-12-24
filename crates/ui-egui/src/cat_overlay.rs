//! The cat edition's built-in cat: the `vendor/solidcat` package, compiled into the app, and always
//! installed, through the same plugin paths an installed package takes (`builtin_plugins`). Its
//! animated overlay is on in a new profile; Preferences turns it off and
//! on. A person's choice is kept in the preferences.
//!
//! What the preferences hold: the overlay choice (`overlay_shader`) says whether the cat shows. A
//! plugin id nobody has, [`CHOSEN`], in `disabled_plugins` says the person has chosen, so the
//! default no longer turns the cat on by itself. That list is stored and checked already, which
//! keeps the stock preferences as they are.
use crate::SolveApp;
use crate::builtin_plugins::Package;
use crate::ui_kit::BackingTooltipExt as _;

/// The package's id, as its manifest, and its folder name it.
pub const ID: &str = "cat-chases-mouse";
/// The animated overlay's preference key (`plugin/shader`).
pub const ANIMATED: &str = "cat-chases-mouse/pointer-cat";
/// The still overlay's key: what shows when the person asks for reduced motion.
pub const STILL: &str = "cat-chases-mouse/cat-still";
/// Not a plugin: its presence in `disabled_plugins` records that the person has chosen for or
/// against the cat, so a profile that did is never given the default again.
// Keep the stored marker so existing profiles retain their choice.
const CHOSEN: &str = "sc3000-cat-chosen";

/// The package as `vendor/solidcat/build.sh` made it (committed under `dist/pkg`), but for its two
/// large pictures ([`PICTURES`]).
const FILES: &[(&str, &[u8])] = &[
    ("cursor-32.png", include_bytes!("../../../vendor/solidcat/dist/pkg/cursor-32.png")),
    ("plugin.json", include_bytes!("../../../vendor/solidcat/dist/pkg/plugin.json")),
    ("pointer-cat.wgsl", include_bytes!("../../../vendor/solidcat/dist/pkg/pointer-cat.wgsl")),
    ("cat-still.wgsl", include_bytes!("../../../vendor/solidcat/dist/pkg/cat-still.wgsl")),
    ("day.json", include_bytes!("../../../vendor/solidcat/dist/pkg/day.json")),
    ("night.json", include_bytes!("../../../vendor/solidcat/dist/pkg/night.json")),
];

/// The package's pictures, which the browser gets when a design opens ([`crate::cat_pictures`]).
const PICTURES: [&str; 2] = [crate::cat_pictures::ATLAS, crate::cat_pictures::MASK];

/// The picture `file` of the package `id`, when it is one of the cat's and it is here.
pub(crate) fn picture(id: &str, file: &str) -> Option<&'static [u8]> {
    (id == ID && PICTURES.contains(&file)).then(|| crate::cat_pictures::bytes(file)).flatten()
}

/// Asks for the package's pictures, for a cat that is about to be drawn.
pub(crate) fn ask_for_pictures() {
    PICTURES.into_iter().for_each(crate::cat_pictures::ask);
}

/// Whether the cat can be drawn: its pictures are here. Until then it isn't loaded, which would fail.
pub(crate) fn pictures_here() -> bool {
    PICTURES.into_iter().all(|name| crate::cat_pictures::bytes(name).is_some())
}

/// Makes the cat an installed plugin, on every platform. Once, when the app starts.
pub(crate) fn register() {
    crate::builtin_plugins::register(Package { id: ID, files: FILES });
}

/// The cat's own state, kept with the app.
#[derive(Default)]
pub struct State {
    /// The system asks for reduced motion (the browser's `prefers-reduced-motion`): set by the host
    /// that can ask, each frame. The app's own animation setting counts as well.
    pub os_reduced_motion: bool,
    /// The overlay as this last saw it, to tell a change made elsewhere (the Plugins page) from its own.
    seen: Option<String>,
    pub(crate) action: i16,
    /// Whether reduced motion was on the last time this looked.
    reduced: Option<bool>,
    /// The state the log last reported, so each change is written once.
    logged: Option<String>,
    /// Why the built-in package can't be read, checked once (`Some(None)`: it reads).
    unreadable: Option<Option<String>>,
    /// The "Working…" note ([`crate::cat_working`]).
    #[cfg(feature = "solidcat")]
    pub(crate) working: crate::cat_working::State,
    /// The cat the app draws itself where there are no compute shaders ([`crate::cat_simple`]).
    pub(crate) simple: crate::cat_simple::State,
    /// The tests' window has no graphics device: as if it had one without compute shaders.
    #[cfg(test)]
    pub(crate) pretend_simple: bool,
}

pub(crate) fn ours(key: &str) -> bool {
    key == ANIMATED || key == STILL
}

fn variant(reduced: bool) -> &'static str {
    if reduced { STILL } else { ANIMATED }
}

fn chosen(app: &SolveApp) -> bool {
    app.preferences.disabled_plugins.contains(CHOSEN)
}

fn mark_chosen(app: &mut SolveApp) {
    if app.preferences.disabled_plugins.len() < crate::plugins::MAX_DISABLED {
        app.preferences.disabled_plugins.insert(CHOSEN.to_owned());
    }
}

/// Whether the cat shows: its overlay is the chosen one and its plugin is on.
pub(crate) fn is_on(app: &SolveApp) -> bool {
    ours(&app.preferences.overlay_shader) && crate::plugins::enabled(app, ID)
}

/// Whether the person turned the cat off. Not the same as not [`is_on`]: where the overlay cannot
/// run, nobody has said no to the cat.
#[cfg(feature = "solidcat")]
pub(crate) fn switched_off(app: &SolveApp) -> bool {
    !crate::plugins::enabled(app, ID) || (chosen(app) && !is_on(app))
}

/// Whether reduced motion is asked for, by the system, or by the app's own animation setting.
pub(crate) fn reduced_motion(app: &SolveApp, ctx: &egui::Context) -> bool {
    app.cat_overlay.os_reduced_motion || solidcraft_theme::panel_motion_duration(ctx, false) == 0.0
}

/// Whether the cat's shader can bring the desktop app down on this graphics device. On an Intel HD 4600
/// it hung the OpenGL driver until the device was lost, and it crashed Windows' software renderer
/// (d3d10warp.dll), each within seconds of the cat's first frame. The browser keeps its own check.
pub(crate) fn unsafe_on(adapter: &egui_wgpu::wgpu::Adapter) -> bool {
    let info = adapter.get_info();
    cfg!(not(target_arch = "wasm32")) && unsafe_kind(info.backend, info.device_type)
}

fn unsafe_kind(backend: egui_wgpu::wgpu::Backend, device: egui_wgpu::wgpu::DeviceType) -> bool {
    backend == egui_wgpu::wgpu::Backend::Gl || device == egui_wgpu::wgpu::DeviceType::Cpu
}

/// Whether the graphics card runs the compute shader an overlay's placement needs: `None` before the
/// window has a device. The browser's WebGL2 has none, and there SolidCat draws a simpler cat itself
/// ([`simple`]). Where the cat's shader is not safe ([`unsafe_on`]) it stays off.
fn compute(app: &SolveApp) -> Option<bool> {
    app.plugin_shaders
        .render_state()
        .map(|rs| rs.adapter.get_downlevel_capabilities().flags.contains(egui_wgpu::wgpu::DownlevelFlags::COMPUTE_SHADERS) && !unsafe_on(&rs.adapter))
}

/// Whether the app draws the cat itself ([`crate::cat_simple`]): SolidCat, on a graphics device without
/// compute shaders.
pub(crate) fn simple(app: &SolveApp) -> bool {
    #[cfg(test)]
    if app.cat_overlay.pretend_simple {
        return true;
    }
    crate::edition::SOLIDCAT
        && app
            .plugin_shaders
            .render_state()
            .is_some_and(|rs| !rs.adapter.get_downlevel_capabilities().flags.contains(egui_wgpu::wgpu::DownlevelFlags::COMPUTE_SHADERS))
}

/// Whether a cat can be drawn here, with its shader or without: `None` before the window has a device.
fn runs(app: &SolveApp) -> Option<bool> {
    if simple(app) { Some(true) } else { compute(app) }
}

/// Why the cat can't run here, for the places a person looks for it; `None` where it can.
fn cannot_run(app: &SolveApp) -> Option<&'static str> {
    why_not(app, runs(app))
}

fn why_not(app: &SolveApp, runs: Option<bool>) -> Option<&'static str> {
    (runs == Some(false)).then(|| app.tr_by_id("cat.overlay.no_compute"))
}

/// Every frame, before the view is drawn: gives a new profile the cat, follows reduced motion, and
/// notices when the person turned the overlay off or changed it elsewhere.
pub(crate) fn sync(app: &mut SolveApp, ctx: &egui::Context) {
    // Unit tests opt into the built-in package on their own thread, just as they do in
    // SolveApp::new. An ordinary harness has no cat to sync or report as broken.
    #[cfg(test)]
    if !crate::builtin_plugins::packages().iter().any(|package| package.id == ID) {
        return;
    }
    move_calm_to_playful(app);
    let (reduced, runs) = (reduced_motion(app, ctx), runs(app));
    apply(app, reduced, runs);
    want_pictures(app, runs);
    log_state(app, runs);
    tell(app);
}

/// Asks for the pictures of a cat that is on, where it can run, once a design is on the screen: a
/// person without the cat doesn't download it, and the start page, which shows none, doesn't wait
/// for it. What draws the cat elsewhere (its settings) asks for itself, and so does the simple cat
/// for its mask, which the cat as it was drawn doesn't need.
fn want_pictures(app: &SolveApp, runs: Option<bool>) {
    if runs != Some(true) || !is_on(app) || !crate::toolbar::design_shown(app) {
        return;
    }
    if simple(app) {
        crate::cat_pictures::ask(crate::cat_pictures::ATLAS);
    } else {
        ask_for_pictures();
    }
}

/// Once in SolidCat: a cat saved as calm, the old default at which it only naps, becomes playful,
/// the default now, so it follows the pointer. Picking calm again afterwards sticks.
fn move_calm_to_playful(app: &mut SolveApp) {
    if !crate::edition::SOLIDCAT || app.preferences.cat_energy_playful_moved {
        return;
    }
    app.preferences.cat_energy_playful_moved = true;
    if app.preferences.cat_energy == "calm" {
        app.preferences.cat_energy = "playful".into();
        log::info!("cat: energy calm -> playful (the new default)");
    }
}

/// Why the cat shows or does not, in words for the log.
fn state(app: &SolveApp, compute: Option<bool>) -> String {
    let overlay = app.preferences.overlay_shader.as_str();
    if let Some(Some(error)) = &app.cat_overlay.unreadable {
        format!("disabled because its built-in plugin is unreadable: {error}")
    } else if !crate::plugins::enabled(app, ID) {
        "disabled because its plugin is turned off on the Plugins page".to_owned()
    } else if ours(overlay) && simple(app) {
        if crate::cat_pictures::bytes(crate::cat_pictures::ATLAS).is_some() {
            format!("running without compute shaders ({overlay})")
        } else {
            format!("chosen ({overlay}), waiting for its pictures")
        }
    } else if ours(overlay) {
        match compute {
            Some(false) => "disabled because this graphics card cannot run it".to_owned(),
            None => format!("chosen ({overlay}), waiting for the graphics device"),
            Some(true) if !pictures_here() => format!("chosen ({overlay}), waiting for its pictures"),
            Some(true) => format!("running ({overlay})"),
        }
    } else if !overlay.is_empty() {
        format!("disabled because another overlay is chosen ({overlay})")
    } else if chosen(app) {
        "disabled because it was turned off (Cat in the title-bar menu turns it on)".to_owned()
    } else {
        match compute {
            Some(false) => "disabled because this graphics card cannot run it".to_owned(),
            _ => "waiting for the graphics device".to_owned(),
        }
    }
}

/// Writes `cat: <state>` to the log when the state changes.
fn log_state(app: &mut SolveApp, compute: Option<bool>) {
    if app.cat_overlay.unreadable.is_none() {
        let error = crate::builtin_plugins::manifest(ID).err();
        if let Some(error) = &error {
            // Say it where it is seen, not only in the log: the cat can't run until the app is fixed.
            app.set_status(format!("The built-in cat could not be loaded: {error}"), true);
        }
        app.cat_overlay.unreadable = Some(error);
    }
    let now = state(app, compute);
    if app.cat_overlay.logged.as_deref() != Some(now.as_str()) {
        // A graphics card that can't run the cat is no fault of the start: its settings say so.
        if now.starts_with("disabled") && compute != Some(false) {
            log::warn!("cat: {now}");
        } else {
            log::info!("cat: {now}");
        }
        app.cat_overlay.logged = Some(now);
    }
}

/// Gives the cat its 16 values (`sc_value(i)`, the manifest's `values` in this order): the cat
/// tree's anchors and what the app noticed ([`crate::cat_signals::values`]).
fn tell(app: &SolveApp) {
    if !crate::plugins::enabled(app, ID) {
        return;
    }
    let store = &app.session.plugin_state.shader_values;
    for (index, value) in crate::cat_signals::current(app).into_iter().enumerate() {
        // Every value is finite and small, so the store keeps each one.
        let value = if index == 15 { f32::from(app.cat_overlay.action) } else { value };
        let _ = store.set(ID, index, f64::from(value));
    }
}

fn apply(app: &mut SolveApp, reduced: bool, compute: Option<bool>) {
    let current = app.preferences.overlay_shader.clone();
    let seen = app.cat_overlay.seen.take();
    // The cat was shown and the choice is now another: the person switched it off or chose another.
    if seen.as_deref().is_some_and(ours) && seen.as_deref() != Some(current.as_str()) {
        mark_chosen(app);
    }
    let was = app.cat_overlay.reduced.replace(reduced);
    let enabled = crate::plugins::enabled(app, ID);
    let mut now = current.clone();
    if ours(&current) {
        // Reduced motion shows the still cat; when it ends, the animated one comes back.
        if reduced && current == ANIMATED {
            now = STILL.to_owned();
        } else if was == Some(true) && !reduced && current == STILL {
            now = ANIMATED.to_owned();
        }
    } else if current.is_empty() && enabled && !chosen(app) && compute == Some(true) {
        // A new profile: the cat is on.
        now = variant(reduced).to_owned();
    }
    if now != current {
        app.preferences.overlay_shader.clone_from(&now);
    }
    app.cat_overlay.seen = Some(now);
}

/// Turns the cat on or off, and keeps the person's say.
pub(crate) fn set_on(app: &mut SolveApp, on: bool, reduced: bool) {
    mark_chosen(app);
    if on {
        app.preferences.disabled_plugins.remove(ID);
        app.preferences.overlay_shader = variant(reduced).to_owned();
    } else if ours(&app.preferences.overlay_shader) {
        app.preferences.overlay_shader.clear();
    }
    app.cat_overlay.seen = Some(app.preferences.overlay_shader.clone());
    // Turned on where it can't walk: say why, now that the person looks for it.
    if on && let Some(why) = cannot_run(app) {
        app.set_status(why, false);
    }
}

/// The overlay's own key when it is the cat that is drawn.
pub(crate) fn report(app: &SolveApp, rect: egui::Rect) {
    if crate::plugin_overlay::drawing(app).is_some_and(ours) {
        crate::scenario::publish_target("cat_overlay:on", rect);
    } else if !is_on(app) {
        crate::scenario::publish_target("cat_overlay:off", rect);
    }
}

/// The cat's settings, on the SolidCraft 3000 page, or otherwise the Plugins page. Its size is the one
/// setting its manifest has.
// TODO: "Idle spin" and "Hiding" switches come with a later cat archive. When its manifest has
// those settings, they are drawn here next to the size, from the manifest (`size_slider` shows
// how), and nothing in the shaders' inputs is added for them in the app.
pub(crate) fn settings(app: &mut SolveApp, ui: &mut egui::Ui) {
    let title = app.tr_by_id("cat.overlay.title");
    let (label, help) = (app.tr_by_id("cat.overlay.on"), app.tr_by_id("cat.overlay.help"));
    let reduced = reduced_motion(app, ui.ctx());
    crate::ui_kit::settings_page(ui, |ui| {
        crate::ui_kit::settings_section(ui, "cat_overlay", title, |ui| {
            let mut on = is_on(app);
            let was = on;
            let switch = crate::ui_kit::checkbox(ui, label, &mut on).backing_on_hover_text(help);
            crate::scenario::publish_target("cat_overlay:switch", switch.rect);
            if on != was {
                set_on(app, on, reduced);
            }
            ui.horizontal_wrapped(|ui| crate::ui_kit::settings_inline_note(ui, help));
            if let Some(why) = cannot_run(app) {
                ui.horizontal_wrapped(|ui| crate::ui_kit::settings_inline_note(ui, why));
            }
            if is_on(app) {
                size_slider(app, ui);
            }
        });
    });
}

/// The size slider, from the manifest's `size` setting. The setting is stored for both overlays, so
/// reduced motion does not change the size.
fn size_slider(app: &mut SolveApp, ui: &mut egui::Ui) {
    let Ok(manifest) = crate::builtin_plugins::manifest(ID) else { return };
    let shown = app.preferences.overlay_shader.clone();
    let Some(setting) = manifest
        .shaders
        .iter()
        .find(|shader| shown.rsplit('/').next() == Some(shader.id.as_str()))
        .and_then(|shader| shader.settings.iter().find(|setting| setting.id == "size"))
    else {
        return;
    };
    let stored = format!("{shown}/{}", setting.id);
    let mut value = app
        .preferences
        .shader_settings
        .get(&stored)
        .copied()
        .filter(|v| v.is_finite())
        .map_or(setting.default, |v| v.clamp(setting.min, setting.max));
    let response = ui
        .horizontal(|ui| {
            ui.label(&setting.name);
            crate::ui_kit::slider(ui, &mut value, setting.min..=setting.max, crate::ui_kit::Slider::default())
        })
        .inner
        .backing_on_hover_text(app.tr_by_id("cat.overlay.size_tip"));
    crate::scenario::publish_target("cat_overlay:size", response.rect);
    if response.changed() {
        for key in [ANIMATED, STILL] {
            app.preferences.shader_settings.insert(format!("{key}/{}", setting.id), value);
        }
    }
}

#[cfg(test)]
#[path = "cat_overlay_tests.rs"]
mod tests;

/// Signed sequence in value slot 15: positive pet, negative treat. Bounded for half floats.
pub(crate) fn action(app: &mut SolveApp, pet: bool) -> bool {
    let next = app.cat_overlay.action.abs() % 1000 + 1;
    app.cat_overlay.action = if pet { next } else { -next };
    tell(app);
    let what = if pet { "pet" } else { "treat" };
    if running(app) {
        log::info!("cat: {what} -> ok");
        return true;
    }
    let off = !is_on(app);
    log::warn!("cat: {what} -> no cat running ({})", if off { "it is off" } else { "it is on but its overlay is not drawing" });
    let message = cannot_run(app).unwrap_or_else(|| app.tr_by_id(if off { "cat.overlay.asleep" } else { "cat.overlay.not_running" }));
    app.set_status(message, false);
    false
}

/// Whether the cat's overlay is the one drawing in the view now.
pub(crate) fn running(app: &SolveApp) -> bool {
    crate::plugin_overlay::drawing(app).is_some_and(ours)
}
