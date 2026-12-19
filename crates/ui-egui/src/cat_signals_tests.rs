//! SolidCat: the host's numbers for the overlay cat, slot by slot.
use super::*;

const NONE: [f32; 8] = [-1.0; 8];

fn at(signals: &CatSignals, now: f64) -> [f32; SLOTS] {
    values(&NONE, signals, now, 12.0, 0)
}

#[test]
fn nothing_has_happened_yet() {
    let v = at(&CatSignals::default(), 1000.0);
    assert_eq!(v[..8], NONE, "slots 0 to 7 are the anchors, as they are");
    assert_eq!((v[8], v[9], v[10], v[11], v[12]), (-1.0, -1.0, -1.0, -1.0, 0.0));
    assert_eq!((v[14], v[15]), (0.0, 0.0));
}

#[test]
fn the_anchors_pass_through_unchanged() {
    let anchors = [10.0, 20.0, 30.0, 40.0, 1.0, 50.0, 60.0, 0.0];
    assert_eq!(values(&anchors, &CatSignals::default(), 0.0, 0.0, 0)[..8], anchors);
}

#[test]
fn saved_age_counts_seconds_since_the_save_and_stops_at_sixty() {
    let mut s = CatSignals::default();
    s.saved(100.0);
    assert_eq!(at(&s, 100.0)[8], 0.0);
    assert_eq!(at(&s, 112.5)[8], 12.5);
    assert_eq!(at(&s, 160.0)[8], 60.0);
    assert_eq!(at(&s, 5000.0)[8], 60.0, "clamped, not forgotten");
    assert_eq!(at(&s, 99.0)[8], 0.0, "a clock that steps back reads 0, never negative");
    s.saved(200.0);
    assert_eq!(at(&s, 201.0)[8], 1.0, "the latest save counts");
}

#[test]
fn refused_age_and_place_follow_the_refusal() {
    let mut s = CatSignals::default();
    s.refused(50.0);
    let v = at(&s, 53.0);
    assert_eq!((v[9], v[10], v[11]), (3.0, -1.0, -1.0), "refused, message not seen yet: no place");
    s.message_at(Some(Pos2::new(640.0, 80.5)));
    let v = at(&s, 53.0);
    assert_eq!((v[10], v[11]), (640.0, 80.5));
    assert_eq!(at(&s, 500.0)[9], 60.0);
    s.refused(60.0);
    let v = at(&s, 61.0);
    assert_eq!((v[9], v[10], v[11]), (1.0, -1.0, -1.0), "a new refusal forgets the old message's place");
}

#[test]
fn a_message_with_no_refusal_is_not_a_refusal() {
    let mut s = CatSignals::default();
    s.message_at(Some(Pos2::new(1.0, 2.0)));
    let v = at(&s, 5.0);
    assert_eq!((v[9], v[10], v[11]), (-1.0, -1.0, -1.0));
}

#[test]
fn the_spin_follows_the_yaw_rate_smoothed_and_clamped() {
    let mut s = CatSignals::default();
    s.orbit(0.0, 0.0);
    assert_eq!(s.spin_at(0.0), 0.0, "one sample is no rate");
    // Turning right at a quarter turn a second, 60 frames a second.
    for frame in 1..=60 {
        s.orbit(f64::from(frame) / 60.0, FULL_SPIN * f64::from(frame) / 60.0);
    }
    assert!(s.spin_at(1.0) > 0.95 && s.spin_at(1.0) <= 1.0, "full right: {}", s.spin_at(1.0));
    // Faster than full is still 1.
    let mut s = CatSignals::default();
    s.orbit(0.0, 0.0);
    for frame in 1..=60 {
        s.orbit(f64::from(frame) / 60.0, 10.0 * FULL_SPIN * f64::from(frame) / 60.0);
    }
    assert!(s.spin_at(1.0) <= 1.0 && s.spin_at(1.0) > 0.95);
    // Left is negative, and symmetric.
    let mut s = CatSignals::default();
    s.orbit(0.0, 0.0);
    for frame in 1..=60 {
        s.orbit(f64::from(frame) / 60.0, -FULL_SPIN * f64::from(frame) / 60.0);
    }
    assert!(s.spin_at(1.0) < -0.95 && s.spin_at(1.0) >= -1.0);
    // Half speed reads about half.
    let mut s = CatSignals::default();
    s.orbit(0.0, 0.0);
    for frame in 1..=60 {
        s.orbit(f64::from(frame) / 60.0, 0.5 * FULL_SPIN * f64::from(frame) / 60.0);
    }
    assert!((s.spin_at(1.0) - 0.5).abs() < 0.05, "{}", s.spin_at(1.0));
}

#[test]
fn the_spin_eases_to_still_and_a_steady_camera_reads_zero() {
    let mut s = CatSignals::default();
    s.orbit(0.0, 0.0);
    for frame in 1..=30 {
        s.orbit(f64::from(frame) / 60.0, FULL_SPIN * f64::from(frame) / 60.0);
    }
    let last = 0.5;
    assert!(s.spin_at(last) > 0.5);
    assert!(s.spin_at(last + 0.2) < s.spin_at(last), "easing off with no more frames");
    assert_eq!(s.spin_at(last + 3.0), 0.0, "and still after a while");
    let mut still = CatSignals::default();
    for frame in 0..120 {
        still.orbit(f64::from(frame) / 60.0, 1.234);
    }
    assert_eq!(still.spin_at(2.0), 0.0);
}

#[test]
fn the_spin_takes_the_short_way_over_the_half_turn_and_forgets_a_gap() {
    let mut s = CatSignals::default();
    let pi = std::f64::consts::PI;
    s.orbit(0.0, pi - 0.01);
    s.orbit(1.0 / 60.0, -pi + 0.01);
    assert!(s.spin_at(1.0 / 60.0) > 0.0, "across the seam it is a small right turn, not a big left one");
    let mut s = CatSignals::default();
    s.orbit(0.0, 0.0);
    s.orbit(0.5, 0.4);
    assert!(s.spin_at(0.5) > 0.0);
    s.orbit(5.0, 3.0);
    assert_eq!(s.spin_at(5.0), 0.0, "a sample after a long gap says nothing about the rate");
}

#[test]
fn the_local_hour_is_the_time_of_day_in_the_offsets_zone_and_below_24() {
    let day = 86_400_000.0;
    assert_eq!(local_hour(0.0, 0), 0.0);
    assert_eq!(local_hour(13.5 * 3_600_000.0, 0), 13.5);
    assert_eq!(local_hour(day * 19_000.0 + 3_600_000.0 * 22.0, 0), 22.0, "any day");
    assert_eq!(local_hour(10.0 * 3_600_000.0, 120), 12.0, "two hours east of UTC");
    assert_eq!(local_hour(1.0 * 3_600_000.0, -300), 20.0, "five hours west: the evening before");
    assert_eq!(local_hour(-3_600_000.0, 0), 23.0, "before 1970 too");
    assert_eq!(local_hour(day - 1.0, 0), MAX_HOUR, "the last millisecond of the day stays under 24");
    for ms in [0.0, 1.0e9, 1.7e12, -5.0e11] {
        for offset in [-720, -60, 0, 330, 840] {
            let h = local_hour(ms, offset);
            assert!((0.0..24.0).contains(&h), "{h}");
        }
    }
}

#[test]
fn the_mask_has_a_bit_for_each_behaviour() {
    assert_eq!(mask(false, false, false, false, false), 0);
    assert_eq!(mask(true, false, false, false, false), 1);
    assert_eq!(mask(false, true, false, false, false), 2);
    assert_eq!(mask(false, false, true, false, false), 4);
    assert_eq!(mask(false, false, false, true, false), 8);
    assert_eq!(mask(false, false, false, false, true), 16);
    assert_eq!(mask(true, true, true, true, true), 31);
}

#[test]
fn the_hour_and_the_mask_land_in_their_slots_and_slot_15_stays_zero() {
    let s = CatSignals::default();
    let v = values(&NONE, &s, 0.0, 17.25, 23);
    assert_eq!((v[13], v[14], v[15]), (17.25, 23.0, 0.0));
    assert_eq!(values(&NONE, &s, 0.0, 99.0, 0)[13], MAX_HOUR, "an hour out of range is clamped");
    assert_eq!(values(&NONE, &s, 0.0, -3.0, 0)[13], 0.0);
}

#[test]
fn the_default_mask_is_23_under_solidcat_and_each_switch_flips_its_bit() {
    let mut h = crate::scenario::Harness::new();
    #[cfg(feature = "solidcat")]
    assert_eq!(mask_of(&h.app), 23, "all on but paw prints");
    #[cfg(not(feature = "solidcat"))]
    assert_eq!(mask_of(&h.app), 0, "SolidCraft: all off");
    h.app.preferences.cat_stretch_after_saving = false;
    h.app.preferences.cat_react_when_refused = false;
    h.app.preferences.cat_watch_view_turn = false;
    h.app.preferences.cat_paw_prints = false;
    h.app.preferences.cat_night_naps = false;
    assert_eq!(mask_of(&h.app), 0);
    h.app.preferences.cat_stretch_after_saving = true;
    assert_eq!(mask_of(&h.app), 1);
    h.app.preferences.cat_stretch_after_saving = false;
    h.app.preferences.cat_react_when_refused = true;
    assert_eq!(mask_of(&h.app), 2);
    h.app.preferences.cat_react_when_refused = false;
    h.app.preferences.cat_watch_view_turn = true;
    assert_eq!(mask_of(&h.app), 4);
    h.app.preferences.cat_watch_view_turn = false;
    h.app.preferences.cat_paw_prints = true;
    assert_eq!(mask_of(&h.app), 8);
    h.app.preferences.cat_paw_prints = false;
    h.app.preferences.cat_night_naps = true;
    assert_eq!(mask_of(&h.app), 16);
    // And the slot carries the mask as it is now.
    assert_eq!(current(&h.app)[14], 16.0);
}

#[test]
fn a_refused_command_and_a_save_are_noticed_by_the_app() {
    let mut h = crate::scenario::Harness::new();
    h.app.preferences.language = "en".into();
    assert_eq!(current(&h.app)[9], -1.0, "no refusal yet");
    h.app.set_status("it didn't work", true);
    let v = current(&h.app);
    assert!((0.0..1.0).contains(&v[9]), "a shown error is a refusal: {}", v[9]);
    h.app.set_status("a plain note", false);
    assert!(current(&h.app)[9] >= 0.0, "a note does not clear it");
    assert_eq!(current(&h.app)[8], -1.0, "no save yet");
    let dir = h.dir.clone();
    h.app.services.pick_save = Some(Box::new(move |name, _| Box::pin(std::future::ready(Some(dir.join(name).to_string_lossy().into_owned())))));
    h.app.run("file.new", serde_json::json!({"name": "Cat"})).unwrap();
    h.app.session.execute("solid.box", &serde_json::json!({"length": 10, "width": 10, "height": 10})).unwrap();
    h.step(&serde_json::json!({"key":"S","cmd":true})).unwrap();
    h.settle();
    h.frames(3);
    let saved = current(&h.app)[8];
    assert!((0.0..60.0).contains(&saved), "Ctrl+S is a successful save: {saved}");
}

#[test]
fn agent_pointer_mask_tracks_mode_clicks_and_timeout() {
    let mut h = crate::scenario::Harness::new();
    // Exercise the explicit mode independently of the profile's theme default.
    h.app.preferences.cat_agent = "cat".into();
    h.app.ui.agent_cursor.show = true;
    h.app.now = 10.0;
    h.app.agent.follow_input(egui::pos2(120.0, 140.0), true, 10.0);
    assert_eq!(agent_mask(&h.app), AGENT_CAT | AGENT_CLICK);
    h.app.now = 10.3;
    assert_eq!(agent_mask(&h.app), AGENT_CAT);
    for mode in ["chase", "ignore"] {
        h.app.preferences.cat_agent = mode.into();
        assert_eq!(agent_mask(&h.app), 0);
    }
    h.app.preferences.cat_agent = "cat".into();
    h.app.now = 12.01;
    assert_eq!(agent_mask(&h.app), 0);
}

#[test]
fn yarn_times_out_two_minutes_after_last_touch() {
    let mut signals = CatSignals::default();
    signals.toggle_yarn(10.0);
    assert!(signals.yarn_out(129.9));
    signals.touch_yarn(129.0);
    assert!(signals.yarn_out(130.0));
    assert!(!signals.yarn_out(249.0));
    signals.toggle_yarn(250.0);
    assert!(signals.yarn_out(250.0));
    signals.toggle_yarn(251.0);
    assert!(!signals.yarn_out(251.0));
    signals.touch_yarn(252.0);
    assert!(!signals.yarn_out(252.0));
}

#[test]
fn spin_easing_matches_the_exponential_curve() {
    // A full-speed sample lasting one time constant gives 1 - e^-1.
    let mut s = CatSignals::default();
    s.orbit(0.0, 0.0);
    s.orbit(SPIN_EASE, FULL_SPIN * SPIN_EASE);
    let initial = 1.0 - std::f64::consts::E.recip();
    assert!((s.spin_at(SPIN_EASE) - initial as f32).abs() <= f32::EPSILON);
    for (elapsed, decay) in [(0.2, std::f64::consts::E.recip()), (0.4, 1.0 / (std::f64::consts::E * std::f64::consts::E))] {
        assert!((s.spin_at(SPIN_EASE + elapsed) - (initial * decay) as f32).abs() <= f32::EPSILON);
    }
}
