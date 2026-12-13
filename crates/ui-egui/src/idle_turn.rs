//! The idle view turn (`docs/plugin-shaders.md`, "Turning the view while idle"): an overlay that
//! asks for it may have the host turn the view slowly while nobody is using the app, and the view
//! is put back exactly on the first input.
//!
//! The turn runs only while all of these hold: the person has switched it on under the overlay
//! (`overlay_idle_turn`), its manifest asked, nothing was pressed, moved, scrolled, or touched for
//! [`IDLE_SECS`], the window is in front, no tool, command, dialog, or menu is open, reduced
//! motion is off, and the overlay's `idle_turn()` answered something other than 0. The speed is
//! clamped to [`MAX_DEGREES_PER_SECOND`] and the turn ends by itself after [`MAX_TOTAL_DEGREES`].
//!
//! The camera moves through `navigation` (the one camera path, [`crate::navigation::idle_orbit`],
//! called from `navigation::handle`). The exact camera is saved when a turn begins and restored
//! before the first input is handled (the start of `SolveApp::logic`) and before any command runs
//! (`SolveApp::run`). The turn is not a design edit: nothing here touches the document, its undo
//! stacks or its saved views.

use solidcraft_viewport::{Camera, UpAxis};

use crate::SolveApp;

/// Seconds without any input before the view may turn.
pub(crate) const IDLE_SECS: f64 = 300.0;
/// The fastest turn, whatever the overlay answers.
pub(crate) const MAX_DEGREES_PER_SECOND: f32 = 30.0;
/// The turn stops by itself after this many degrees: two full turns.
pub(crate) const MAX_TOTAL_DEGREES: f64 = 720.0;
/// The longest stretch of time one frame turns for, so a stalled frame never jumps the view.
const MAX_STEP_SECS: f64 = 0.1;

/// An overlay's answer to `idle_turn()` as the host uses it: finite and at most 30 degrees a second
/// either way.
pub(crate) fn clamp_speed(degrees_per_second: f32) -> f32 {
    if degrees_per_second.is_finite() { degrees_per_second.clamp(-MAX_DEGREES_PER_SECOND, MAX_DEGREES_PER_SECOND) } else { 0.0 }
}

/// What a turn puts back: the camera as it was when the turn began.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Saved {
    /// Position, target, up direction, projection, and zoom all live in the camera.
    cam: Camera,
    perspective: bool,
    up_axis: UpAxis,
}

/// The turn's state: when anything last happened, and the turn under way.
pub(crate) struct IdleTurn {
    /// Seconds without input before a turn may begin. A field so tests set the clock, not sleep.
    pub(crate) threshold: f64,
    /// The time of the last input (or command), `None` before the first frame.
    last_input: Option<f64>,
    /// The camera to put back; `Some` exactly while the view is turned away from it.
    saved: Option<Saved>,
    /// Degrees turned since the last input, counted either way.
    turned: f64,
    /// The time of the last step, to turn by the time that passed.
    last_step: Option<f64>,
}

impl Default for IdleTurn {
    fn default() -> Self {
        IdleTurn { threshold: IDLE_SECS, last_input: None, saved: None, turned: 0.0, last_step: None }
    }
}

impl IdleTurn {
    /// The view is turned away from where the person left it.
    pub(crate) fn turning(&self) -> bool {
        self.saved.is_some()
    }

    /// Degrees turned since the last input.
    #[cfg(test)]
    pub(crate) fn degrees(&self) -> f64 {
        self.turned
    }
}

/// An event that counts as someone being there: a pointer move or button, the wheel, a key, text,
/// a touch or a pinch. A window gaining or losing focus does not.
fn is_input(event: &egui::Event) -> bool {
    !matches!(event, egui::Event::WindowFocused(_) | egui::Event::PointerGone | egui::Event::AccessKitActionRequest(_))
}

/// The start of every frame, before anything handles its input: the first input of any kind puts
/// the view back before it is handled.
pub(crate) fn begin_frame(app: &mut SolveApp, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    let input = ctx.input(|i| i.raw.events.iter().any(is_input));
    note(app, now, input);
}

/// `begin_frame` with the time and whether input arrived given.
fn note(app: &mut SolveApp, now: f64, input: bool) {
    if input {
        restore(app);
        let state = &mut app.plugin_shaders.idle_turn;
        state.last_input = Some(now);
        state.turned = 0.0;
        state.last_step = None;
    } else {
        // Time starts at the first frame; a clock that went backwards starts again.
        let state = &mut app.plugin_shaders.idle_turn;
        if state.last_input.is_none_or(|at| at > now) {
            state.last_input = Some(now);
        }
    }
}

/// Puts the camera back as it was when the turn began, bit for bit; nothing when no turn is under
/// way. Called before any input is handled and before any command runs, so a render, an export or
/// a print never sees a turned view.
pub(crate) fn restore(app: &mut SolveApp) {
    let state = &mut app.plugin_shaders.idle_turn;
    state.last_step = None;
    if let Some(saved) = state.saved.take() {
        app.cam = saved.cam;
        app.ui.perspective = saved.perspective;
        app.ui.up_axis = saved.up_axis;
    }
}

/// A command ran (a person's, a script's, or an agent's): the view is put back first. It is not
/// taken for someone being there, so a background command does not hold the turn off for good.
pub(crate) fn before_command(app: &mut SolveApp) {
    if app.plugin_shaders.idle_turn.turning() {
        restore(app);
    }
}

/// Whether everything that lets the view turn holds at `now`, other than the turn's own limit.
/// The speed it may turn at, in degrees a second (negative turns the other way).
fn allowed(app: &SolveApp, ctx: &egui::Context, now: f64) -> Option<f32> {
    let state = &app.plugin_shaders.idle_turn;
    let speed = clamp_speed(app.plugin_shaders.overlay_input.idle_turn);
    let overlay_on = !app.preferences.overlay_shader.is_empty() && app.plugin_shaders.overlay_input.key == app.preferences.overlay_shader;
    let quiet = state.last_input.is_some_and(|at| now - at >= state.threshold);
    let nothing_open = app.tool.is_none()
        && app.dialog.is_none()
        && !app.control_waits()
        && !crate::plugins::busy(app)
        && !crate::ui_kit::Menu::any_open(ctx)
        && !ctx.any_popup_open()
        && !app.plugin_menu.open
        && app.viewport.context_menu.is_none();
    let still = app.cam_anim.is_none() && app.pending_fit.is_none();
    let calm = solidcraft_theme::panel_motion_duration(ctx, false) > 0.0;
    (app.preferences.overlay_idle_turn
        && overlay_on
        && quiet
        && ctx.input(|i| i.focused)
        && nothing_open
        && still
        && calm
        && speed != 0.0)
        .then_some(speed)
}

/// One frame of the turn, called from `navigation::handle` for the view that orbits. Starts the
/// turn when it may begin, turns by the time since the last step, stops at the limit, and puts the
/// view back if what let it turn no longer holds.
pub(crate) fn step(app: &mut SolveApp, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    step_at(app, ctx, now);
}

/// [`step`] at time `now`, for tests that set the clock.
pub(crate) fn step_at(app: &mut SolveApp, ctx: &egui::Context, now: f64) {
    let Some(speed) = allowed(app, ctx, now) else {
        // Something stopped holding (the window lost focus, a menu opened): back to where it was.
        before_command(app);
        return;
    };
    let state = &mut app.plugin_shaders.idle_turn;
    let remaining = MAX_TOTAL_DEGREES - state.turned;
    if remaining <= 0.0 {
        // Two full turns done: the view stays where it ended until the first input puts it back.
        return;
    }
    let dt = state.last_step.map_or(0.0, |at| (now - at).clamp(0.0, MAX_STEP_SECS));
    state.last_step = Some(now);
    let degrees = (f64::from(speed.abs()) * dt).min(remaining);
    if state.saved.is_none() {
        state.saved = Some(Saved { cam: app.cam, perspective: app.ui.perspective, up_axis: app.ui.up_axis });
    }
    state.turned += degrees;
    crate::navigation::idle_orbit(app, degrees.to_radians().copysign(f64::from(speed)));
    ctx.request_repaint();
}

#[cfg(test)]
mod tests;
