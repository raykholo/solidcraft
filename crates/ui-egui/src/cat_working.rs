//! SolidCat: "Working…" and a moving cat while a job that takes a while computes beside the page,
//! so nobody thinks the app hangs.
//!
//! It keeps no jobs of its own: each frame it asks what the app already runs ([`busy`]), which is
//! the history's commands ([`crate::deferred`]), a sample picked on the start page, and in the
//! browser the Form CAD worker's checks and previews. It only paints, so it never takes a click.

use std::time::Duration;

use solidcraft_theme::Tokens;

use crate::SolveApp;

/// Seconds a job runs before the note shows, so short ones don't flash it.
pub const DELAY: f64 = 0.3;
/// Between the frames of the moving cat.
const MOVING_REDRAW: Duration = Duration::from_millis(80);
/// Between looks for the job's end while nothing moves.
const STILL_REDRAW: Duration = Duration::from_millis(100);
/// The cat's side, in points.
const SIDE: f32 = 32.0;

/// The note's state, kept with the cat's.
#[derive(Default)]
pub(crate) struct State {
    /// When the app was first seen busy (the frames' clock, in seconds).
    since: Option<f64>,
    /// The pet animation's frames, loaded the first time a cat shows. Without its picture the text
    /// shows alone.
    pictures: Vec<egui::TextureHandle>,
    /// What this frame drew, for the tests.
    #[cfg_attr(not(test), allow(dead_code))]
    shown: Option<Shown>,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(test), allow(dead_code))]
struct Shown {
    rect: egui::Rect,
    cat: Cat,
}

/// The cat beside the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cat {
    /// Switched off: the text alone.
    Off,
    /// Reduced motion.
    Still,
    Moving(usize),
}

/// Whether something the person may be waiting for is computing.
fn busy(app: &SolveApp) -> bool {
    #[cfg(target_arch = "wasm32")]
    if app.browser_form_check.as_ref().is_some_and(|worker| worker.busy()) {
        return true;
    }
    app.computing_since().is_some() || !app.deferred_queue.is_empty() || app.applying.is_some() || app.home.opening_sample()
}

/// Every frame, after the app is drawn.
pub(crate) fn show(app: &mut SolveApp, ctx: &egui::Context) {
    // Before the first job, so its picture is here by then.
    if !crate::cat_overlay::switched_off(app) {
        crate::cat_pictures::ask(crate::cat_pictures::PET);
    }
    let working = busy(app);
    let now = ctx.input(|i| i.time);
    app.cat_overlay.working.shown = None;
    if !working {
        app.cat_overlay.working.since = None;
        return;
    }
    let since = *app.cat_overlay.working.since.get_or_insert(now);
    let shown_for = now - since - DELAY;
    if shown_for < 0.0 {
        ctx.request_repaint_after(Duration::from_secs_f64(-shown_for));
        return;
    }
    let cat = if crate::cat_overlay::switched_off(app) {
        Cat::Off
    } else if crate::cat_overlay::reduced_motion(app, ctx) {
        Cat::Still
    } else {
        Cat::Moving((shown_for * crate::cat_helper::PET_FPS) as usize % crate::cat_helper::PET_FRAMES)
    };
    // The start page has its tiles from the top down; over a design, the bottom has the navigation
    // bar, the toasts, and the operations.
    let home = app.home.open;
    let view = if home { None } else { crate::plugin_overlay::cat_view(ctx) }.unwrap_or_else(|| ctx.content_rect());
    let state = &mut app.cat_overlay.working;
    if cat != Cat::Off && state.pictures.is_empty() {
        state.pictures = crate::cat_helper::pet_textures(ctx, "cat_working");
    }
    let picture = match cat {
        Cat::Off => None,
        Cat::Still => state.pictures.first(),
        Cat::Moving(frame) => state.pictures.get(frame % state.pictures.len().max(1)),
    };

    let t = Tokens::get();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("sc_cat_working")));
    let text = painter.layout_no_wrap(crate::tr!("ui.working").to_string(), egui::FontId::proportional(t.font_label), t.text);
    let pad = t.space_4;
    let (side, gap) = if picture.is_some() { (SIDE, pad) } else { (0.0, 0.0) };
    let size = egui::vec2(2.0 * pad + side + gap + text.size().x, pad + side.max(text.size().y));
    let top = if home { view.bottom() - t.space_8 - size.y } else { view.top() + t.space_8 };
    let rect = egui::Rect::from_min_size(egui::pos2(view.center().x - size.x * 0.5, top), size);
    painter.rect(rect, t.radius_sm, t.overlay, t.control_border_stroke(t.border), egui::StrokeKind::Inside);
    if let Some(picture) = picture {
        let at = egui::Rect::from_min_size(egui::pos2(rect.left() + pad, rect.center().y - SIDE * 0.5), egui::vec2(SIDE, SIDE));
        let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(picture.id(), at, whole, egui::Color32::WHITE);
    }
    painter.galley(egui::pos2(rect.left() + pad + side + gap, rect.center().y - text.size().y * 0.5), text, t.text);
    state.shown = Some(Shown { rect, cat });
    ctx.request_repaint_after(if matches!(cat, Cat::Moving(_)) { MOVING_REDRAW } else { STILL_REDRAW });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deferred::Deferred;
    use crate::scenario::Harness;

    /// A design in front, with `command` computing until the returned sender goes.
    fn computing(command: &str) -> (Harness, std::sync::mpsc::Sender<Option<solidcraft_engine::Evaluated>>) {
        let mut h = Harness::new();
        h.app.home.open = false;
        h.frames(2);
        assert!(h.app.cat_overlay.working.shown.is_none(), "nothing computes");
        let (job, sender) = Deferred::never_done(command, serde_json::json!({}), h.app.session.revision);
        h.app.deferred = Some(job);
        (h, sender)
    }

    fn cat(h: &Harness) -> Option<Cat> {
        h.app.cat_overlay.working.shown.map(|shown| shown.cat)
    }

    #[test]
    fn it_shows_after_the_delay_moves_and_goes_when_the_job_is_done() {
        let (mut h, _sender) = computing("timeline.roll_to");
        h.frames(10);
        assert_eq!(cat(&h), None, "not before the delay");
        h.frames(20);
        let first = cat(&h).expect("shown after the delay");
        assert!(matches!(first, Cat::Moving(_)), "{first:?}");
        h.frames(12);
        assert_ne!(cat(&h), Some(first), "the cat moves");
        let rect = h.app.cat_overlay.working.shown.expect("still shown").rect;
        assert!(rect.width() > SIDE && rect.height() >= SIDE, "{rect:?}");
        h.app.cancel_computing();
        h.frames(1);
        assert_eq!(cat(&h), None, "gone with the job");
    }

    #[test]
    fn it_goes_when_the_job_fails() {
        // Nothing to undo: the command fails once its evaluation is given up.
        let (mut h, sender) = computing("edit.undo");
        h.frames(30);
        assert!(cat(&h).is_some());
        drop(sender);
        h.frames(3);
        assert_eq!(cat(&h), None);
    }

    #[test]
    fn with_reduced_motion_the_cat_sits_still() {
        let (mut h, _sender) = computing("timeline.roll_to");
        h.app.cat_overlay.os_reduced_motion = true;
        h.frames(30);
        assert_eq!(cat(&h), Some(Cat::Still));
        h.frames(12);
        assert_eq!(cat(&h), Some(Cat::Still));
    }

    #[test]
    fn with_the_cat_switched_off_the_text_shows_alone() {
        let (mut h, _sender) = computing("timeline.roll_to");
        crate::cat_overlay::set_on(&mut h.app, false, false);
        h.frames(30);
        assert_eq!(cat(&h), Some(Cat::Off));
    }

    #[test]
    fn until_its_picture_is_here_the_text_shows_alone() {
        crate::cat_pictures::beside_the_page();
        let (mut h, _sender) = computing("timeline.roll_to");
        h.frames(30);
        let text = h.app.cat_overlay.working.shown.expect("the text doesn't wait").rect;
        assert!(h.app.cat_overlay.working.pictures.is_empty());
        assert!(crate::cat_pictures::fetch_for_test() > 0);
        h.frames(1);
        assert_eq!(h.app.cat_overlay.working.pictures.len(), crate::cat_helper::PET_FRAMES);
        let both = h.app.cat_overlay.working.shown.expect("still shown").rect;
        assert!(both.width() > text.width() + SIDE * 0.5, "{both:?} has a cat beside the text of {text:?}");
    }

    #[test]
    fn a_sample_being_opened_from_the_start_page_counts() {
        let mut h = Harness::new();
        assert!(!busy(&h.app));
        crate::home::open_sample(&mut h.app, 0);
        assert!(busy(&h.app));
        // Left behind for a design: nobody waits for it there.
        h.app.home.open = false;
        assert!(!busy(&h.app));
    }
}
