//! A second finger in the view, where one finger draws or picks (SolidCat).
//!
//! A browser reports every finger twice: as a pointer press of its own (`pointerdown`) and as a
//! touch. egui has one pointer, so a second finger makes that pointer jump to it and press there,
//! and its lift lets go of the first finger's press. With a tool open that drew a stray corner or
//! finished the shape. Here the second finger ends what the first one had started, as if it had
//! never pressed, and until every finger is up the pointer stays out of the frame: touchscreen
//! navigation ([`crate::navigation::TouchNavigation`]) reads the touches themselves.
//!
//! Stock SolidCraft takes its input as before: [`crate::edition::SOLIDCAT`] turns all of this on.

use egui::{Event, PointerButton, Pos2, RawInput, vec2};

use crate::SolveApp;
use crate::input_sources::Source;

/// How far away a cancelled press is taken before it is let go, in points: too far for a click.
const AWAY: f32 = 1000.0;
/// How long a finger may rest with a tool open and still draw or click, in seconds. egui makes a
/// touch held for its click time a right-click, which ends the tool.
const TOOL_HOLD: f64 = 3600.0;

/// The fingers on the view, from the first press to the last lift.
#[derive(Debug, Default)]
pub(crate) struct Gate {
    /// Whether the first finger went down in the open view; `None` with no finger down. Asked as
    /// it lands: what it draws can put a value box under it a frame later.
    first_in_view: Option<bool>,
    /// Two fingers have the view: the pointer stays out until they are all up.
    engaged: bool,
    /// A finger was down with a tool open in the last frame.
    tool_hold: bool,
    /// egui's own click time, while a finger with a tool open has [`TOOL_HOLD`].
    click_time: Option<f64>,
}

/// Whether a finger made the latest pointer event.
pub(crate) fn finger(app: &SolveApp) -> bool {
    matches!(app.pointers.latest(), Some((Source::Touch, _)))
}

/// The first finger turns touchscreen navigation on, as the first pen does: with no mouse there is
/// no other way to turn the model. A setting the user made themselves stays.
pub(crate) fn turns_on_touch(prefs: &mut crate::prefs::Prefs, input: &crate::input_sources::PointerFrame) {
    let landed = input.events.iter().any(|e| e.source == Source::Touch && e.phase == crate::input_sources::Phase::Down);
    if crate::edition::SOLIDCAT && landed && !prefs.touchscreen_navigation_set_by_user {
        prefs.touchscreen_navigation = true;
    }
}

/// How far beside a small control a finger still taps it, in points.
const REACH: f32 = 8.0;

/// After a finger, what is tapped is at least [`solidcraft_theme::TOUCH_TARGET`] tall; after a
/// mouse it is as it was. A pen changes nothing, so a hand and a pen can take turns without the
/// window moving, and neither does anything while a press is down or in the frame it ends: what is
/// under the finger stays there until its tap has been judged.
pub(crate) fn sizes(app: &SolveApp, ctx: &egui::Context) {
    if !crate::edition::SOLIDCAT {
        return;
    }
    let before = solidcraft_theme::touch();
    let touch = match app.pointers.latest() {
        Some((Source::Touch, _)) => true,
        Some((Source::Mouse, _)) => false,
        Some(_) => before,
        None => app.touch_first,
    };
    if touch == before || !app.pointers.contacts().is_empty() || ctx.input(|i| i.pointer.any_down()) {
        return;
    }
    if ctx.input(|i| i.pointer.any_released()) {
        ctx.request_repaint();
        return;
    }
    solidcraft_theme::set_touch(touch);
    let radius = if touch { REACH } else { egui::style::Interaction::default().interact_radius };
    // Both styles, or the reach would be lost when the theme goes from dark to light.
    ctx.all_styles_mut(|s| s.interaction.interact_radius = radius);
    ctx.request_repaint();
}

/// Before the frame, once the platform's pointer events are read: take the second finger's
/// presses, moves and lifts out of it, and end what the first finger had started.
pub(crate) fn filter(app: &mut SolveApp, ctx: &egui::Context, raw: &mut RawInput, lost: bool) {
    if !crate::edition::SOLIDCAT {
        return;
    }
    // Where each finger is now, and where it landed, first finger first.
    let fingers: Vec<(Pos2, Pos2)> =
        app.pointers.contacts().iter().filter(|c| c.source == Source::Touch && !lost).map(|c| (c.start, c.last.pos)).collect();
    tool_hold(app, ctx, !fingers.is_empty());
    if finger(app) {
        drop_spare_releases(ctx, raw);
    }
    let Some((first, second)) = fingers.first().copied().map(|first| (first, fingers.get(1).copied())) else {
        let gate = &mut app.viewport.two_fingers;
        gate.first_in_view = None;
        if std::mem::take(&mut gate.engaged) {
            // The last lift: egui let go of its button when the second finger landed.
            raw.events.retain(|e| !primary(e) && !matches!(e, Event::PointerMoved(_)));
        }
        return;
    };
    let first_in_view = match app.viewport.two_fingers.first_in_view {
        Some(known) => known,
        None => {
            let here = crate::pencil::in_view(app, ctx, first.0);
            app.viewport.two_fingers.first_in_view = Some(here);
            here
        }
    };
    if app.viewport.two_fingers.engaged {
        raw.events.retain(|e| !pointer(e));
        return;
    }
    // Pencil mode keeps finger presses out of the view itself, a pen's press is not a finger's to
    // end, and a second finger on a selection box being drawn picks what the box takes.
    if !app.preferences.touchscreen_navigation
        || app.preferences.pencil_mode
        || app.pointers.pen_down()
        || crate::select_other::drawing_box(app)
        || !first_in_view
        || !second.is_some_and(|(start, _)| crate::pencil::in_view(app, ctx, start))
    {
        return;
    }
    app.viewport.two_fingers.engaged = true;
    cancel(app);
    raw.events.retain(|e| !pointer(e));
    let at = first.1;
    if ctx.input(|i| i.pointer.primary_down()) {
        // Away and back before the release: egui then counts no click, and what still follows the
        // pointer ends where the first finger is.
        raw.events.extend([
            Event::PointerMoved(at + vec2(AWAY, AWAY)),
            Event::PointerMoved(at),
            Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: ctx.input(|i| i.modifiers) },
        ]);
    } else {
        raw.events.push(Event::PointerMoved(at));
    }
}

/// An egui event of the one pointer, which a finger's touch also makes.
fn pointer(e: &Event) -> bool {
    primary(e) || matches!(e, Event::PointerMoved(_) | Event::PointerGone)
}

fn primary(e: &Event) -> bool {
    matches!(e, Event::PointerButton { button: PointerButton::Primary, .. })
}

/// The browser lets go of a finger twice (`pointerup`, then `touchend`): the second release has no
/// press left to end, and would close a menu the first one opened.
fn drop_spare_releases(ctx: &egui::Context, raw: &mut RawInput) {
    let mut down = ctx.input(|i| i.pointer.primary_down());
    raw.events.retain(|e| match e {
        Event::PointerButton { button: PointerButton::Primary, pressed, .. } => {
            let keep = *pressed || down;
            down = *pressed;
            keep
        }
        _ => true,
    });
}

/// While a finger is down with a tool open, resting it neither ends the tool nor the press. The
/// time comes back once the frame that lifted the finger has judged its click.
fn tool_hold(app: &mut SolveApp, ctx: &egui::Context, down: bool) {
    let holds = down && app.tool.is_some();
    let gate = &mut app.viewport.two_fingers;
    let wanted = holds || gate.tool_hold;
    gate.tool_hold = holds;
    match (wanted, gate.click_time) {
        (true, None) => {
            gate.click_time = Some(ctx.options(|o| o.input_options.max_click_duration));
            ctx.options_mut(|o| o.input_options.max_click_duration = TOOL_HOLD);
        }
        (false, Some(before)) => {
            gate.click_time = None;
            ctx.options_mut(|o| o.input_options.max_click_duration = before);
        }
        _ => {}
    }
}

/// Undo what the first finger's press had begun. A point an earlier tap placed stays.
fn cancel(app: &mut SolveApp) {
    app.viewport.tool_click = false;
    app.viewport.boxsel = None;
    if app.viewport.draw_drag.take().is_some()
        && let Some(tool) = app.tool.as_mut().filter(|t| t.pts.len() == 1)
    {
        tool.pts.clear();
        crate::sketch_dims::reset(tool);
    }
    if std::mem::take(&mut app.viewport.trim_drag) {
        crate::sketch_tools::trim_drag_cancel(app);
    }
    crate::sketch_line_arc::cancel_drag(app);
    crate::select_other::cancel_press(app);
}
