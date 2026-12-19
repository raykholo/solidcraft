use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::scenario::Harness;

/// A harness with a design, a camera of its own, and the clock started; returns it with the time of
/// its last input.
fn ready(speed: f32) -> (Harness, f64) {
    let mut h = Harness::new();
    h.app.run("solid.box", json!({"length": 10, "width": 10, "height": 10})).unwrap();
    h.frames(4);
    h.app.cam_anim = None;
    h.app.pending_fit = None;
    h.app.cam = Camera { yaw: 0.7, pitch: 0.4, roll: 0.1, distance: 123.5, target: cad_values::Vec3::new(1.0, 2.0, 3.0), ..Camera::default() };
    h.frame();
    let t0 = h.app.plugin_shaders.idle_turn.last_input.expect("the first frame starts the clock");
    choose(&mut h, speed);
    (h, t0)
}

/// The overlay `demo/dot` is on and answers `speed`, and the person switched the turn on. (A frame
/// drawn with no such plugin installed drops the overlay again, so a test sets this last.)
fn choose(h: &mut Harness, speed: f32) {
    h.app.preferences.overlay_idle_turn = true;
    h.app.preferences.overlay_shader = "demo/dot".into();
    h.app.plugin_shaders.overlay_input.key = "demo/dot".into();
    h.app.plugin_shaders.overlay_input.idle_turn = speed;
}

/// Two steps `after` seconds past the last input, 0.1 s apart: the first starts a turn, the second moves the view.
fn two_steps(h: &mut Harness, t0: f64, after: f64) {
    for at in [after, after + 0.1] {
        step_at(&mut h.app, &h.ctx, t0 + at);
    }
}

fn bits(cam: &Camera) -> Vec<u64> {
    [cam.target.x, cam.target.y, cam.target.z, cam.yaw, cam.pitch, cam.roll, cam.distance, cam.fov].map(f64::to_bits).to_vec()
}

#[test]
fn the_speed_an_overlay_asks_for_is_clamped() {
    assert_eq!(clamp_speed(1000.0), 30.0);
    assert_eq!(clamp_speed(-1000.0), -30.0);
    assert_eq!(clamp_speed(20.0), 20.0);
    assert_eq!(clamp_speed(f32::NAN), 0.0);
    assert_eq!(clamp_speed(f32::INFINITY), 0.0);
}

#[test]
fn the_idle_turn_does_not_start_before_five_minutes_without_input() {
    let (mut h, t0) = ready(20.0);
    let before = h.app.cam;
    two_steps(&mut h, t0, 299.0);
    assert!(!h.app.plugin_shaders.idle_turn.turning());
    assert_eq!(h.app.cam, before);
    two_steps(&mut h, t0, 300.0);
    assert!(h.app.plugin_shaders.idle_turn.turning());
    assert_ne!(h.app.cam.yaw, before.yaw, "after five minutes it turns");
    assert_eq!(h.app.cam.pitch, before.pitch, "about the vertical axis only");
    assert_eq!(h.app.cam.target, before.target, "through the orbit centre");
}

#[test]
fn the_threshold_is_a_field_not_a_sleep() {
    let (mut h, t0) = ready(20.0);
    h.app.plugin_shaders.idle_turn.threshold = 2.0;
    two_steps(&mut h, t0, 1.0);
    assert!(!h.app.plugin_shaders.idle_turn.turning());
    two_steps(&mut h, t0, 2.0);
    assert!(h.app.plugin_shaders.idle_turn.turning());
}

#[test]
fn the_idle_turn_waits_while_a_tool_is_open() {
    let (mut h, t0) = ready(20.0);
    h.app.tool = crate::tools::Tool::for_command("sketch.line");
    assert!(h.app.tool.is_some());
    two_steps(&mut h, t0, 400.0);
    assert!(!h.app.plugin_shaders.idle_turn.turning());
}

#[test]
fn the_idle_turn_waits_while_a_menu_is_open() {
    let (mut h, t0) = ready(20.0);
    h.app.viewport.context_menu = Some(egui::pos2(300.0, 300.0));
    two_steps(&mut h, t0, 400.0);
    assert!(!h.app.plugin_shaders.idle_turn.turning());
}

#[test]
fn the_idle_turn_waits_with_reduced_motion_on() {
    let (mut h, t0) = ready(20.0);
    h.ctx.global_style_mut(|s| s.animation_time = 0.0);
    two_steps(&mut h, t0, 400.0);
    assert!(!h.app.plugin_shaders.idle_turn.turning());
}

#[test]
fn the_idle_turn_waits_with_the_switch_off_or_nothing_asked() {
    let (mut h, t0) = ready(20.0);
    h.app.preferences.overlay_idle_turn = false;
    two_steps(&mut h, t0, 400.0);
    assert!(!h.app.plugin_shaders.idle_turn.turning(), "the switch is off");
    h.app.preferences.overlay_idle_turn = true;
    h.app.plugin_shaders.overlay_input.idle_turn = 0.0;
    two_steps(&mut h, t0, 400.0);
    assert!(!h.app.plugin_shaders.idle_turn.turning(), "idle_turn() answers 0 (or the manifest did not ask)");
    h.app.plugin_shaders.overlay_input.idle_turn = 20.0;
    h.app.preferences.overlay_shader.clear();
    two_steps(&mut h, t0, 400.0);
    assert!(!h.app.plugin_shaders.idle_turn.turning(), "no overlay is chosen");
}

#[test]
fn the_idle_turn_waits_while_the_window_is_not_in_front() {
    let (mut h, t0) = ready(20.0);
    h.window_unfocused = true;
    h.frame();
    choose(&mut h, 20.0);
    two_steps(&mut h, t0 + 1.0, 400.0);
    assert!(!h.app.plugin_shaders.idle_turn.turning());
}

#[test]
fn the_idle_turn_is_capped_at_thirty_degrees_a_second_and_stops_after_two_turns() {
    let (mut h, t0) = ready(1000.0);
    let start = h.app.cam;
    // The first step starts the turn; the next ten seconds turn at 30 degrees a second at most.
    step_at(&mut h.app, &h.ctx, t0 + 400.0);
    for k in 1..=100 {
        step_at(&mut h.app, &h.ctx, t0 + 400.0 + f64::from(k) * 0.1);
    }
    let turned = h.app.plugin_shaders.idle_turn.degrees();
    assert!((turned - 300.0).abs() < 1e-6, "{turned} degrees in 10 s");
    // Then it runs out, and stays out however long the frames keep coming.
    for k in 101..=1000 {
        step_at(&mut h.app, &h.ctx, t0 + 400.0 + f64::from(k) * 0.1);
        assert!(h.app.plugin_shaders.idle_turn.degrees() <= MAX_TOTAL_DEGREES + 1e-9);
    }
    assert!((h.app.plugin_shaders.idle_turn.degrees() - 720.0).abs() < 1e-9);
    let ended = h.app.cam;
    step_at(&mut h.app, &h.ctx, t0 + 900.0);
    assert_eq!(h.app.cam, ended, "stopped");
    assert!(h.app.plugin_shaders.idle_turn.turning(), "the view stays until the first input puts it back");
    assert!(
        (ended.yaw - start.yaw)
            .rem_euclid(std::f64::consts::TAU)
            .min(std::f64::consts::TAU - (ended.yaw - start.yaw).rem_euclid(std::f64::consts::TAU))
            < 1e-6,
        "two full turns"
    );
}

#[test]
fn a_stalled_frame_does_not_jump_the_view() {
    let (mut h, t0) = ready(30.0);
    step_at(&mut h.app, &h.ctx, t0 + 400.0);
    step_at(&mut h.app, &h.ctx, t0 + 460.0);
    assert!(h.app.plugin_shaders.idle_turn.degrees() <= 3.0 + 1e-9, "one frame turns for at most 0.1 s");
}

#[test]
fn one_input_puts_the_camera_back_bit_for_bit_and_changes_nothing_else() {
    let (mut h, t0) = ready(20.0);
    let camera = h.app.cam;
    let doc = h.app.session.doc.clone();
    let (undo, redo, revision) = (h.app.session.undo.len(), h.app.session.redo.len(), h.app.session.revision);
    assert!(undo > 0, "there is history to keep");
    let dirty = h.app.session.is_dirty();
    let (perspective, up_axis) = (h.app.ui.perspective, h.app.ui.up_axis);
    for k in 0..200 {
        step_at(&mut h.app, &h.ctx, t0 + 400.0 + f64::from(k) * 0.1);
    }
    assert!(h.app.plugin_shaders.idle_turn.turning());
    assert_ne!(bits(&h.app.cam), bits(&camera), "the view is turned");
    h.frame_with(vec![egui::Event::PointerMoved(egui::pos2(300.0, 300.0))]);
    assert!(!h.app.plugin_shaders.idle_turn.turning());
    assert_eq!(bits(&h.app.cam), bits(&camera), "restored exactly");
    assert_eq!(h.app.cam, camera);
    assert_eq!((h.app.ui.perspective, h.app.ui.up_axis), (perspective, up_axis));
    assert_eq!((h.app.session.undo.len(), h.app.session.redo.len(), h.app.session.revision), (undo, redo, revision), "never enters undo");
    assert_eq!(h.app.session.is_dirty(), dirty, "never marks the design changed");
    assert!(Arc::ptr_eq(&doc, &h.app.session.doc), "the document, its saved, and named views, is untouched");
}

#[test]
fn every_kind_of_input_puts_the_view_back_first() {
    let key = |pressed| egui::Event::Key { key: egui::Key::A, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    let events = [
        egui::Event::PointerMoved(egui::pos2(10.0, 10.0)),
        egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::MouseWheel {
            source: egui::MouseWheelSource::Unknown,
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 1.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        },
        key(true),
        egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase: egui::TouchPhase::Start,
            pos: egui::pos2(10.0, 10.0),
            force: None,
        },
    ];
    for event in events {
        let (mut h, t0) = ready(20.0);
        let camera = h.app.cam;
        two_steps(&mut h, t0, 400.0);
        assert_ne!(h.app.cam, camera);
        // The input is seen by this frame's `logic`, before anything handles it.
        note(&mut h.app, t0 + 401.0, is_input(&event));
        assert_eq!(h.app.cam, camera, "{event:?}");
        assert_eq!(h.app.plugin_shaders.idle_turn.last_input, Some(t0 + 401.0), "and the five minutes start again");
        two_steps(&mut h, t0, 402.0);
        assert!(!h.app.plugin_shaders.idle_turn.turning(), "{event:?}");
    }
}

#[test]
fn a_window_focus_change_is_not_input() {
    assert!(!is_input(&egui::Event::WindowFocused(true)));
    assert!(!is_input(&egui::Event::PointerGone));
    assert!(is_input(&egui::Event::Text("a".into())));
}

#[test]
fn a_command_restores_the_view_before_it_runs() {
    let (mut h, t0) = ready(20.0);
    let camera = h.app.cam;
    two_steps(&mut h, t0, 400.0);
    assert_ne!(h.app.cam, camera);
    h.app.run("solid.box", json!({"length": 5, "width": 5, "height": 5})).unwrap();
    assert_eq!(h.app.cam, camera, "a render, an export, or a print would have seen the turned view");
    assert!(!h.app.plugin_shaders.idle_turn.turning());
}

#[test]
fn losing_what_let_the_view_turn_puts_it_back() {
    let (mut h, t0) = ready(20.0);
    let camera = h.app.cam;
    two_steps(&mut h, t0, 400.0);
    h.app.tool = crate::tools::Tool::for_command("sketch.line");
    step_at(&mut h.app, &h.ctx, t0 + 401.0);
    assert_eq!(h.app.cam, camera);
}

/// A render, whatever way it was asked for, is a command: it meets the camera the person left, and
/// the turn has ended by the time it runs.
#[test]
fn a_render_like_command_dispatched_during_a_turn_sees_the_saved_camera() {
    for id in ["render.start", "render.preflight"] {
        let (mut h, t0) = ready(20.0);
        let camera = h.app.cam;
        two_steps(&mut h, t0, 400.0);
        assert!(h.app.plugin_shaders.idle_turn.turning());
        assert_ne!(bits(&h.app.cam), bits(&camera));
        // Its own result (a refusal, with nothing to render) does not matter: what matters is the view it started from.
        let _ = h.app.run(id, json!({}));
        assert!(!h.app.plugin_shaders.idle_turn.turning(), "{id}: the turn has ended");
        assert_eq!(bits(&h.app.cam), bits(&camera), "{id}: the saved camera");
    }
}
