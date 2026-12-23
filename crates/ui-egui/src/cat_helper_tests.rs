//! SolidCat: Purrcy helps with nothing, comes when she may and never gets in the way.
use serde_json::json;

use super::*;
use crate::scenario::{Harness, rect_of};

fn harness() -> Harness {
    // SolidCat's Purrcy speaks from the overlay cat, so the thread registers the built-in cat.
    #[cfg(feature = "solidcat")]
    crate::cat_overlay::register();
    let mut h = Harness::new();
    h.app.preferences.language = "en".into();
    h.app.preferences.cat_helper = true;
    h.call("ui.resize", json!({"width":1600,"height":900}));
    h.app.home.open = false;
    h.settle();
    #[cfg(feature = "solidcat")]
    stand_in_cat(&mut h);
    h
}

/// The overlay cat as its shader would have placed it, at rest in the corner of the view: a test has
/// no GPU to run the shader and read its placement back.
#[cfg(feature = "solidcat")]
fn stand_in_cat(h: &mut Harness) {
    h.app.preferences.overlay_shader = crate::cat_overlay::ANIMATED.into();
    h.frames(2);
    let corner = cat_corner(h);
    put_cat(h, corner);
    h.frames(45);
}

/// Where a cat's box goes for it to rest in the corner, in view points.
#[cfg(feature = "solidcat")]
fn cat_corner(h: &Harness) -> egui::Pos2 {
    let view = crate::plugin_overlay::cat_view(&h.ctx).expect("the view was drawn");
    let floor = corner(view, &[], noted(&h.ctx, "view_actions"), noted(&h.ctx, "history_strip"));
    floor - view.min.to_vec2() - egui::vec2(120.0, 77.0)
}

/// Puts the stand-in cat's box at `at`, in view points.
#[cfg(feature = "solidcat")]
fn put_cat(h: &mut Harness, at: egui::Pos2) {
    h.app.preferences.overlay_shader = crate::cat_overlay::ANIMATED.into();
    h.app.plugin_shaders.overlay_input = crate::plugin_shaders::OverlayInput {
        key: crate::cat_overlay::ANIMATED.into(),
        sprites: vec![solidcraft_engine::plugin::shader::Sprite { rect: [at.x, at.y, 120.0, 80.0], show: true, clicks: true }],
        ..Default::default()
    };
}

fn click(h: &mut Harness, handle: &str) {
    assert!(rect_of(handle).is_some(), "{handle} is on screen");
    h.step(&json!({"click":{"handle": handle}})).unwrap();
    h.frames(3);
}

/// One focused, quiet second at a time.
fn quiet(helper: &mut Helper, greeted: &mut bool, from: f64, seconds: usize) -> f64 {
    for s in 1..=seconds {
        helper.tick(Frame { now: from + s as f64, focused: true, input: false, blocked: false, enabled: true }, greeted);
    }
    from + seconds as f64
}

#[test]
fn purrcy_comes_on_the_first_launch_and_then_once_after_two_quiet_minutes() {
    let (mut helper, mut greeted) = (Helper::default(), false);
    helper.tick(Frame { now: 0.0, focused: true, input: false, blocked: false, enabled: true }, &mut greeted);
    let now = quiet(&mut helper, &mut greeted, 0.0, 2);
    assert!(!helper.open && !greeted, "not before {FIRST_AFTER} s of use");
    let now = quiet(&mut helper, &mut greeted, now, 2);
    assert!(helper.open && greeted && helper.visited(), "the first launch greets");
    helper.answer(Answer::NotNow, now);
    assert!(!helper.open);
    quiet(&mut helper, &mut greeted, now, 600);
    assert!(!helper.open, "Not now: she does not come back this run");

    // A later run, with her already greeted: she waits for the quiet.
    let (mut helper, mut greeted) = (Helper::default(), true);
    let now = quiet(&mut helper, &mut greeted, 0.0, 100);
    assert!(!helper.open, "not at once on a later launch, and not before about two quiet minutes");
    // Input starts the quiet again.
    helper.tick(Frame { now: now + 1.0, focused: true, input: true, blocked: false, enabled: true }, &mut greeted);
    let now = quiet(&mut helper, &mut greeted, now + 1.0, 100);
    assert!(!helper.open, "100 s after the last input");
    let now = quiet(&mut helper, &mut greeted, now, 25);
    assert!(helper.open, "after {IDLE_AFTER} s without input");
    helper.close();
    quiet(&mut helper, &mut greeted, now, 1000);
    assert!(!helper.open, "at most once a run");
}

#[test]
fn she_says_nothing_while_a_lesson_is_open() {
    let mut h = harness();
    let open = |id: &str| Some(std::collections::BTreeSet::from([id.to_owned()]));
    h.app.session.plugin_state.timer_open_plugins = open("gears");
    assert!(!learning(&h.app), "another plugin's panel is not a lesson");
    h.app.session.plugin_state.timer_open_plugins = open("learn");
    let helper = &mut h.app.help.cat_helper;
    (helper.open, helper.visited, helper.place, helper.nudge_minutes) = (true, true, Some(MessagePlace::Toast), Some(10));
    let ctx = h.ctx.clone();
    show(&mut h.app, &ctx);
    let helper = &h.app.help.cat_helper;
    assert!(!helper.open && helper.place.is_none() && helper.nudge_minutes.is_none(), "the message goes away");
    assert!(!helper.visited(), "a visit the lesson cut short comes again");

    // The lesson closes: she comes as on any launch, after her usual wait.
    let (helper, mut greeted) = (&mut h.app.help.cat_helper, false);
    let from = helper.previous.unwrap();
    let now = quiet(helper, &mut greeted, from, 2);
    assert!(!helper.open, "not at once");
    quiet(helper, &mut greeted, now, 2);
    assert!(helper.open);
}

#[test]
fn an_unfocused_window_is_not_quiet_time() {
    let (mut helper, mut greeted) = (Helper::default(), true);
    for s in 0..400 {
        helper.tick(Frame { now: f64::from(s), focused: false, input: false, blocked: false, enabled: true }, &mut greeted);
    }
    assert!(!helper.open && helper.active() == 0.0);
}

#[test]
fn she_waits_while_something_is_in_the_way() {
    let (mut helper, mut greeted) = (Helper::default(), false);
    for s in 0..30 {
        helper.tick(Frame { now: f64::from(s), focused: true, input: false, blocked: true, enabled: true }, &mut greeted);
    }
    assert!(!helper.open && !greeted, "blocked: the first launch's visit waits");
    helper.tick(Frame { now: 31.0, focused: true, input: false, blocked: false, enabled: true }, &mut greeted);
    assert!(helper.open && greeted, "and comes when it is clear");
}

#[test]
fn pet_me_plays_the_frames_once_at_ten_a_second_and_then_closes() {
    let mut helper = Helper { open: true, ..Helper::default() };
    assert_eq!(helper.pet_frame(5.0), None);
    helper.answer(Answer::Pet, 10.0);
    assert!(helper.open && helper.petting(10.0));
    for (at, frame) in [(10.0, 0), (10.09, 0), (10.12, 1), (10.55, 5), (11.45, 14), (11.49, 14), (20.0, 14)] {
        assert_eq!(helper.pet_frame(at), Some(frame), "at {at}");
    }
    assert!(helper.petting(11.45) && !helper.petting(11.5), "15 frames at 10 a second last 1.5 s");
    helper.answer(Answer::Pet, 10.25);
    assert_eq!(helper.pet_frame(10.25), Some(2), "Pet me again does not restart it");
    let mut greeted = true;
    helper.tick(Frame { now: 11.5, focused: true, input: false, blocked: false, enabled: true }, &mut greeted);
    assert!(helper.open, "she lingers a moment on the last frame");
    helper.tick(Frame { now: 10.0 + 1.5 + PET_LINGER, focused: true, input: false, blocked: false, enabled: true }, &mut greeted);
    assert!(!helper.open && helper.pet_frame(13.0).is_none());
}

#[test]
fn feed_me_and_not_now_close_the_card() {
    for answer in [Answer::Feed, Answer::NotNow] {
        let mut helper = Helper { open: true, ..Helper::default() };
        helper.answer(answer, 1.0);
        assert!(!helper.open, "{answer:?}");
    }
    let mut h = crate::scenario::Harness::new();
    on_pet(&mut h.app);
    assert!(h.app.session.plugin_state.shader_values.get(crate::cat_overlay::ID)[15] > 0.0);
    on_feed(&mut h.app);
    assert!(h.app.session.plugin_state.shader_values.get(crate::cat_overlay::ID)[15] < 0.0);
}

#[test]
fn the_off_switch_holds() {
    let (mut helper, mut greeted) = (Helper::default(), false);
    for s in 0..600 {
        helper.tick(Frame { now: f64::from(s), focused: true, input: false, blocked: false, enabled: false }, &mut greeted);
    }
    assert!(!helper.open && !helper.visited() && !greeted, "off: she never comes");
    helper.open = true;
    helper.tick(Frame { now: 601.0, focused: true, input: false, blocked: false, enabled: false }, &mut greeted);
    assert!(!helper.open, "switching it off removes the card");
}

#[test]
fn the_card_shows_with_a_face_and_its_buttons_work_in_one_click() {
    let _language = solidcraft_ui_text::scope("en");
    let mut h = harness();
    h.app.help.cat_helper.visit_now();
    h.frames(4);
    assert!(rect_of("cat_helper:face").is_some(), "Purrcy shows, with her face");
    assert!(h.widget(crate::tr!("cat.helper.hello")).is_some());
    assert!(h.app.preferences.cat_helper_greeted, "the first launch is remembered");
    click(&mut h, "cat_helper:pet");
    assert!(h.app.help.cat_helper.open, "Pet me plays the animation first, then closes");
    assert!(h.app.help.cat_helper.pet_frame(0.0).is_some(), "the animation has started");
}

#[test]
fn not_now_and_feed_me_close_it_for_the_run() {
    let _language = solidcraft_ui_text::scope("en");
    for handle in ["cat_helper:not_now", "cat_helper:feed"] {
        let mut h = harness();
        h.app.help.cat_helper.visit_now();
        h.frames(4);
        click(&mut h, handle);
        assert!(!h.app.help.cat_helper.open, "{handle}");
        h.app.help.cat_helper.visit_now();
        h.frames(4);
        assert!(!h.app.help.cat_helper.open, "she does not come back this run after {handle}");
    }
}

#[test]
fn she_does_not_come_over_a_window_or_while_a_command_runs() {
    let _language = solidcraft_ui_text::scope("en");
    let mut h = harness();
    h.app.help.cat_helper.visit_now();
    h.app.help.about = true;
    h.frames(4);
    assert!(!h.app.help.cat_helper.open, "not over a window");
    h.app.help.about = false;
    // A command waits for the rebuild while the design shown is the provisional one.
    h.app.session.provisional = true;
    h.app.rebuild_queue.push((h.app.docs.current_tab(), "view.fit".into(), json!({})));
    h.frames(4);
    assert!(!h.app.help.cat_helper.open, "not while a command waits for its rebuild");
    h.app.session.provisional = false;
    h.app.rebuild_queue.clear();
    h.frames(4);
    assert!(h.app.help.cat_helper.open && rect_of("cat_helper").is_some(), "and she comes when it is clear");
}

#[test]
fn switching_the_helper_off_removes_the_card() {
    let _language = solidcraft_ui_text::scope("en");
    let mut h = harness();
    h.app.help.cat_helper.visit_now();
    h.frames(4);
    assert!(h.app.help.cat_helper.open);
    h.app.preferences.cat_helper = false;
    h.frames(3);
    assert!(!h.app.help.cat_helper.open);
    h.app.help.cat_helper.visit_now();
    h.frames(4);
    assert!(!h.app.help.cat_helper.open, "off holds");
}

#[test]
fn the_card_sits_bottom_right_and_on_screen_in_german_too() {
    let _language = solidcraft_ui_text::scope("de");
    let mut h = harness();
    h.app.preferences.language = "de".into();
    h.app.help.cat_helper.visit_now();
    h.frames(4);
    let card = rect_of("cat_helper").expect("Purrcy shows");
    assert!(card.left() > 800.0 && card.bottom() < 900.0, "bottom right and on screen: {card:?}");
}

#[test]
fn the_art_decodes_into_a_face_and_fifteen_frames() {
    let face = decode(FACE_64);
    assert_eq!(face.resolution(), [64, 64]);
    assert_eq!(decode(FACE_32).resolution(), [32, 32]);
    let pet = frames(&decode(crate::cat_pictures::bytes(crate::cat_pictures::PET).unwrap()));
    assert_eq!(pet.len(), PET_FRAMES);
    assert!(pet.iter().all(|f| f.resolution() == [64, 64] && f.pixels().iter().any(|p| p.a() > 0)), "every frame has a cat in it");
}

#[test]
fn preferences_cancel_waits_for_fresh_quiet_time_before_greeting() {
    let mut h = harness();
    h.call("ui.prefs", json!({"open":"Layout"}));
    h.app.help.cat_helper.visit_now();
    h.frames(240);
    assert!(!h.app.help.cat_helper.open && !h.app.preferences.cat_helper_greeted);
    h.call("ui.prefs", json!({"button":"cancel"}));
    assert!(
        !h.app.help.cat_helper.open && !h.app.preferences.cat_helper_greeted,
        "Cancel restores preferences without immediately recording a greeting"
    );
    h.app.help.cat_helper.visit_now();
    h.frames(4);
    assert!(h.app.help.cat_helper.open && h.app.preferences.cat_helper_greeted, "the greeting can still happen once Preferences has closed");
}

#[test]
fn corner_reserves_only_the_toasts_that_are_present() {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0));
    let t = solidcraft_theme::Tokens::get();
    let empty = corner(screen, &[], None, None);
    assert_eq!(empty, screen.right_bottom() - egui::vec2(t.space_8, t.space_8));
    let toast = egui::Rect::from_min_max(egui::pos2(1250.0, 780.0), empty);
    let stacked = corner(screen, &[toast], None, None);
    assert_eq!(stacked.x, empty.x);
    assert_eq!(stacked.y, toast.top() - t.space_8);
    assert_eq!(corner(screen, &[], None, None), empty);
}

#[test]
fn helper_buttons_queue_real_overlay_actions() {
    let mut helper = Helper::default();
    helper.answer(Answer::Pet, 1.0);
    assert_eq!(helper.signal.take(), Some(true));
    helper.answer(Answer::Feed, 2.0);
    assert_eq!(helper.signal.take(), Some(false));
    helper.answer(Answer::NotNow, 3.0);
    assert_eq!(helper.signal.take(), None);
}

/// Ray: the card sits above the History strip, its bottom level with the view actions bar's.
#[test]
fn the_card_lines_up_with_the_view_actions_above_the_history_strip() {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    let actions = egui::Rect::from_min_max(egui::pos2(700.0, 900.0), egui::pos2(900.0, 930.0));
    let strip = egui::Rect::from_min_max(egui::pos2(0.0, 940.0), egui::pos2(1600.0, 980.0));
    assert_eq!(corner(screen, &[], Some(actions), Some(strip)).y, 930.0);
    // A taller strip that reaches up past the bar still keeps the card above it.
    let tall = egui::Rect::from_min_max(egui::pos2(0.0, 920.0), egui::pos2(1600.0, 980.0));
    assert!(corner(screen, &[], Some(actions), Some(tall)).y < 920.0);
}

#[test]
fn bubble_tail_targets_the_head_on_every_side() {
    let body = egui::Rect::from_min_size(egui::pos2(200.0, 200.0), egui::vec2(350.0, 150.0));
    for head in [egui::pos2(175.0, 250.0), egui::pos2(575.0, 250.0), egui::pos2(300.0, 175.0), egui::pos2(300.0, 375.0)] {
        assert_eq!(super::bubble_tail(body, head)[1], head);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 800.0));
        assert!(screen.contains_rect(super::bubble_rect(screen, head, body.size())));
    }
}

#[test]
fn bubble_footnote_uses_one_line_at_the_default_font() {
    let _language = solidcraft_ui_text::scope("en");
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let ctx = ui.ctx();
        let font = egui::TextStyle::Small.resolve(&ctx.global_style());
        let galley = ctx.fonts_mut(|f| f.layout_no_wrap(crate::tr!("cat.helper.parody").to_string(), font, egui::Color32::WHITE));
        assert_eq!(galley.rows.len(), 1);
        assert!(galley.size().x > 0.0);
    });
    // The fonts atlas is uploaded on the first frame; nothing renders it here.
    out.textures_delta.clear();
}

#[test]
fn save_nudge_respects_dirty_state_preference_and_snooze() {
    use super::nudge_due;
    assert!(nudge_due(true, 10.0, true, 10, 600.0, 0.0));
    assert!(!nudge_due(true, 9.9, true, 10, 600.0, 0.0));
    assert!(!nudge_due(true, 20.0, true, 10, 1199.0, 1200.0));
    assert!(nudge_due(true, 20.0, true, 10, 1200.0, 1200.0));
    assert!(!nudge_due(false, 20.0, true, 10, 1200.0, 0.0));
    assert!(!nudge_due(true, 20.0, false, 10, 1200.0, 0.0));
}

#[test]
fn resting_floor_tracks_the_actions_and_bubble_stays_inside_two_windows() {
    for (width, height) in [(1600.0, 1000.0), (1000.0, 700.0)] {
        // Nonzero origin also checks screen points -> view points conversion.
        let view = egui::Rect::from_min_size(egui::pos2(20.0, 40.0), egui::vec2(width, height));
        let baseline = view.bottom() - 55.0;
        let actions = egui::Rect::from_min_size(egui::pos2(view.center().x, baseline - 30.0), egui::vec2(200.0, 30.0));
        let strip = egui::Rect::from_min_size(egui::pos2(view.left(), baseline + 8.0), egui::vec2(width, 40.0));
        let floor = super::floor_edge(view, Some(actions), Some(strip));
        assert_eq!(view.top() + floor.rect[1], actions.bottom());
        let sprite = egui::Rect::from_min_size(egui::pos2(view.right() - 178.0, baseline - 110.0), egui::vec2(170.0, 110.0));
        for facing in [0.2, 0.8] {
            let head = egui::pos2(sprite.left() + sprite.width() * facing, sprite.top() + sprite.height() * 0.22);
            let bubble = super::bubble_rect(view.shrink(8.0), head, egui::vec2(350.0, 150.0));
            assert!(view.contains_rect(bubble));
            assert!(bubble.right() < head.x);
            assert!(bubble.bottom() < sprite.top());
        }
    }
}

#[cfg(feature = "solidcat")]
#[test]
fn yarn_button_sets_and_clears_mask() {
    let mut h = harness();
    h.app.help.cat_helper.open = true;
    h.frames(2);
    click(&mut h, "cat_helper:yarn");
    assert_ne!(crate::cat_signals::current(&h.app)[14] as u32 & crate::cat_signals::YARN, 0);
    click(&mut h, "cat_helper:yarn");
    assert_eq!(crate::cat_signals::current(&h.app)[14] as u32 & crate::cat_signals::YARN, 0);
}

#[test]
fn invalid_art_uses_a_transparent_animation_frame() {
    let image = decode(b"invalid PNG");
    assert_eq!(image.resolution(), [1, 1]);
    assert_eq!(image.pixels(), [egui::Color32::TRANSPARENT]);
    assert_eq!(frames(&image).len(), 1);
}

#[test]
fn the_cat_is_still_only_after_it_kept_its_place() {
    let at = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(120.0, 80.0));
    let mut rest = Rest::default();
    assert_eq!(rest.follow(Some(at), 0.0), None, "it just arrived");
    assert_eq!(rest.follow(Some(at), 0.5), None);
    assert_eq!(rest.follow(Some(at), 0.7), Some(at));
    // A shift within a step of the same place neither moves the box nor ends the rest.
    assert_eq!(rest.follow(Some(at.translate(egui::vec2(1.0, 0.0))), 0.8), Some(at));
    assert_eq!(rest.follow(Some(at.translate(egui::vec2(4.0, 0.0))), 0.9), None, "it walks");
    assert_eq!(rest.follow(None, 2.0), None, "it left");
    assert_eq!(rest.follow(Some(at), 2.1), None, "and has to settle again");
}

#[test]
fn the_box_is_only_for_a_still_cat_in_the_corner() {
    let corner = egui::pos2(1592.0, 910.0);
    let cat = |right: f32, bottom: f32| egui::Rect::from_min_max(egui::pos2(right - 112.0, bottom - 72.0), egui::pos2(right, bottom));
    let resting = cat(1592.0, 913.0);
    assert_eq!(message_place(None, Some(resting), Some(corner)), MessagePlace::Box(resting));
    assert_eq!(message_place(None, None, Some(corner)), MessagePlace::Toast, "walking, or out of sight");
    assert_eq!(message_place(None, Some(cat(900.0, 913.0)), Some(corner)), MessagePlace::Toast, "still, but mid floor");
    assert_eq!(message_place(None, Some(cat(1592.0, 500.0)), Some(corner)), MessagePlace::Toast, "still, but on a panel");
    assert_eq!(message_place(None, Some(resting), None), MessagePlace::Toast, "no view");
    // It walks off with the box open: the message moves to the toast, and stays there when it comes back.
    assert_eq!(message_place(Some(MessagePlace::Box(resting)), None, Some(corner)), MessagePlace::Toast);
    assert_eq!(message_place(Some(MessagePlace::Toast), Some(resting), Some(corner)), MessagePlace::Toast);
}

#[cfg(feature = "solidcat")]
#[test]
fn a_walking_cat_speaks_in_the_toast_and_the_toast_holds_still() {
    let _language = solidcraft_ui_text::scope("en");
    let mut h = harness();
    let rest = cat_corner(&h);
    h.app.help.cat_helper.visit_now();
    h.frames(4);
    assert!(rect_of("cat_helper").is_some() && rect_of("cat_helper:toast").is_none(), "beside the resting cat");
    let mut seen = Vec::new();
    for step in 1..60 {
        put_cat(&mut h, rest - egui::vec2(step as f32 * 12.0, 0.0));
        h.frame();
        if step > 3 {
            seen.push(rect_of("cat_helper:toast").expect("a walking cat's message is the toast"));
        }
    }
    let first = seen[seen.len() / 2];
    assert!(seen[seen.len() / 2..].iter().all(|rect| *rect == first), "the toast does not follow the cat");
    assert!(first.right() > 1200.0 && first.bottom() > 500.0, "bottom right: {first:?}");
    // Back in the corner, the message stays where the person is reading it.
    put_cat(&mut h, rest);
    h.frames(60);
    assert!(rect_of("cat_helper:toast").is_some());
    click(&mut h, "cat_helper:not_now");
    assert!(!h.app.help.cat_helper.open);
    assert!(rect_of("cat_helper").is_none(), "answered, it is gone");
}

#[cfg(feature = "solidcat")]
#[test]
fn a_cat_out_of_sight_speaks_in_the_toast_and_every_button_works() {
    let _language = solidcraft_ui_text::scope("en");
    for handle in ["cat_helper:pet", "cat_helper:feed", "cat_helper:yarn", "cat_helper:not_now", "cat_helper:close"] {
        let mut h = harness();
        h.app.plugin_shaders.overlay_input.sprites.clear();
        h.app.help.cat_helper.visit_now();
        h.frames(4);
        let toast = rect_of("cat_helper:toast").expect("the message shows without a cat");
        for button in ["cat_helper:pet", "cat_helper:feed", "cat_helper:yarn", "cat_helper:not_now"] {
            assert!(toast.contains_rect(rect_of(button).expect(button)), "{button} is inside the toast");
        }
        h.step(&json!({"click":{"handle": handle}})).unwrap();
        h.frames(3);
        let yarn = crate::cat_signals::current(&h.app)[14] as u32 & crate::cat_signals::YARN != 0;
        assert_eq!(yarn, handle == "cat_helper:yarn", "{handle}");
        assert_eq!(h.app.help.cat_helper.open, matches!(handle, "cat_helper:pet" | "cat_helper:yarn"), "{handle}");
    }
}

#[cfg(feature = "solidcat")]
#[test]
fn a_cat_that_is_switched_off_says_nothing() {
    let mut h = harness();
    h.app.preferences.overlay_shader.clear();
    h.app.help.cat_helper.visit_now();
    h.frames(4);
    assert!(rect_of("cat_helper").is_none());
}
