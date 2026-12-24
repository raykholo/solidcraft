use super::*;
use crate::scenario::Harness;

const VIEW: egui::Vec2 = egui::vec2(1000.0, 600.0);

fn seen(floor: &Floor, now: f64) -> Seen<'_> {
    Seen { now, floor, pointer: None, changed: false, pace: 0.9, can_walk: false, saved: false, night: false, spin: 0.0 }
}

/// Runs `cat` from `from` to `to` seconds at 20 frames a second.
fn run(cat: &mut Cat, floor: &Floor, from: f64, to: f64, change: impl Fn(&mut Seen)) {
    let mut now = from;
    while now < to {
        let mut frame = seen(floor, now);
        change(&mut frame);
        assert!(cat.update(&frame));
        now += 0.05;
    }
}

#[test]
fn the_poses_and_the_size_are_the_packages_own() {
    let layout: serde_json::Value = serde_json::from_str(include_str!("../../../vendor/solidcat/art/atlas-layout.json")).unwrap();
    let find = |name: &str| layout["animations"].as_array().unwrap().iter().find(|a| a["name"] == name).unwrap().clone();
    for (name, (first, count, rate)) in
        [("walk", WALK), ("sit", SIT), ("loaf", LOAF), ("stretch", STRETCH), ("nap", NAP), ("watch", WATCH), ("eat", EAT)]
    {
        let animation = find(name);
        assert_eq!((animation["first"].as_u64().unwrap(), animation["frames"].as_u64().unwrap()), (first as u64, count as u64), "{name}");
        assert_eq!(animation["fps"].as_f64().unwrap(), rate, "{name}");
    }
    let walk = find("walk");
    assert!((walk["speed"].as_f64().unwrap() - f64::from(WALK_SPEED)).abs() < 1e-3);
    assert!((walk["speed"].as_f64().unwrap() * WALK.1 as f64 / WALK.2 - f64::from(WALK_STRIDE)).abs() < 1e-3);
    crate::cat_overlay::register();
    let manifest = crate::builtin_plugins::manifest(crate::cat_overlay::ID).unwrap();
    let size = manifest.shaders[0].settings.iter().find(|setting| setting.id == "size").unwrap();
    assert_eq!(size.default, SIZE);
}

#[test]
fn the_floor_is_the_bar_along_the_bottom_and_panels_are_in_the_way() {
    // A bar along the bottom, a panel at the left from top to bottom, and buttons in the middle.
    let edges = [[0.0, 560.0, 1000.0, 40.0], [0.0, 0.0, 200.0, 600.0], [450.0, 520.0, 120.0, 30.0]];
    let floor = Floor::new(VIEW, 0.66, &edges);
    assert!((floor.top + GROUND * 0.66 - 560.0).abs() < 1e-3, "the paws are on the bar");
    let home = floor.free_near(0.0).unwrap();
    let half = CELL_PT[0] * 0.5 * 0.66;
    assert!(home - half >= 200.0 && home + half < 450.0, "beside the panel, at the left: {home}");
    assert!(!floor.free_at(500.0));
    let far = floor.free_near(900.0).unwrap();
    assert!(far - half > 570.0 && !floor.way_free(home, far), "the buttons are between them");
    assert!(Floor::new(egui::vec2(60.0, 600.0), 0.66, &[]).free_near(0.0).is_none(), "no room at all");
}

#[test]
fn it_sits_lies_down_sleeps_and_wakes_up_when_the_design_changes() {
    let floor = Floor::new(VIEW, 0.66, &[]);
    let mut cat = Cat::new(0.0, floor.free_near(0.0).unwrap(), 1);
    run(&mut cat, &floor, 0.0, 44.0, |_| {});
    assert_eq!(cat.mode, Mode::Sit);
    run(&mut cat, &floor, 44.0, 46.0, |_| {});
    assert_eq!(cat.mode, Mode::Loaf);
    run(&mut cat, &floor, 46.0, 62.0, |_| {});
    assert_eq!(cat.mode, Mode::Nap);
    run(&mut cat, &floor, 62.0, 600.0, |_| {});
    assert_eq!(cat.mode, Mode::Nap, "nothing changed");
    assert!(cat.update(&Seen { changed: true, ..seen(&floor, 600.0) }));
    assert_eq!(cat.mode, Mode::GetUp);
    run(&mut cat, &floor, 600.05, 601.5, |_| {});
    assert_eq!(cat.mode, Mode::Stretch);
    run(&mut cat, &floor, 601.5, 606.0, |_| {});
    assert_eq!(cat.mode, Mode::Sit);
}

#[test]
fn it_walks_to_another_free_place_without_crossing_a_panel() {
    let edges = [[600.0, 400.0, 100.0, 200.0]];
    let floor = Floor::new(VIEW, 0.66, &edges);
    for luck in 0..20 {
        let home = floor.free_near(0.0).unwrap();
        let mut cat = Cat::new(0.0, home, luck);
        let mut now = 0.0;
        let (mut walked, mut fastest) = (false, 0.0_f32);
        while now < 120.0 {
            let before = cat.x;
            let awake = now % 10.0 < 0.05;
            assert!(cat.update(&Seen { can_walk: true, changed: awake, ..seen(&floor, now) }));
            assert!(floor.free_at(cat.x) && cat.x < 600.0, "at {}", cat.x);
            fastest = fastest.max((cat.x - before).abs() / 0.05);
            walked |= cat.mode == Mode::Walk;
            now += 0.05;
        }
        assert!(walked);
        assert!((fastest - WALK_SPEED * 0.9 * 0.66).abs() < 1.0, "{fastest} points a second");
    }
}

#[test]
fn it_waits_for_its_walking_pictures() {
    let floor = Floor::new(VIEW, 0.66, &[]);
    let mut cat = Cat::new(0.0, 200.0, 3);
    run(&mut cat, &floor, 0.0, 44.0, |_| {});
    assert_eq!((cat.mode, cat.x), (Mode::Sit, 200.0));
}

#[test]
fn it_looks_toward_a_pointer_that_is_near() {
    let floor = Floor::new(VIEW, 0.66, &[]);
    let mut cat = Cat::new(0.0, 500.0, 1);
    cat.seed = 0.5;
    let floor_y = floor.top + GROUND * 0.66;
    let look = |cat: &mut Cat, x: f32, y: f32| {
        let frame = Seen { pointer: Some(egui::pos2(x, y)), ..seen(&floor, 0.1) };
        assert!(cat.update(&frame));
        (cat.face, cat.shown(&frame).cell)
    };
    assert_eq!(look(&mut cat, 380.0, floor_y - 10.0), (-1.0, SIT.0 + 7), "it turns round, its ears to the front");
    assert_eq!(look(&mut cat, 620.0, floor_y - 10.0), (1.0, SIT.0 + 7));
    assert_eq!(look(&mut cat, 500.0, floor_y - 200.0), (1.0, WATCH.0 + 1), "straight up");
    assert_eq!(look(&mut cat, 600.0, floor_y - 160.0), (1.0, WATCH.0 + 2), "up ahead");
    assert_eq!(look(&mut cat, 100.0, floor_y).0, 1.0, "one far off doesn't matter");
}

/// Every picture is in the drawing, and the next one is never due at once: a cat that sits asks for a
/// few frames a second, not for sixty.
#[test]
fn it_asks_for_a_frame_only_when_its_next_picture_is_due() {
    let floor = Floor::new(VIEW, 0.66, &[]);
    let known = |cell: usize| AHEAD.iter().any(|(first, count, _)| (*first..first + count).contains(&cell));
    for mode in [Mode::Sit, Mode::Loaf, Mode::Nap, Mode::GetUp, Mode::Stretch, Mode::Walk, Mode::Pet, Mode::Eat] {
        let mut cat = Cat::new(0.0, 500.0, 7);
        cat.mode = mode;
        let (mut now, mut frames) = (0.0, 0);
        while now < 60.0 {
            let frame = seen(&floor, now);
            let Shown { cell, due } = cat.shown(&frame);
            assert!(known(cell), "{mode:?} shows {cell}");
            assert!((0.0..=11.0).contains(&due), "{mode:?}: due in {due}");
            if matches!(mode, Mode::Sit | Mode::Loaf | Mode::Nap) {
                assert_eq!(cat.shown(&seen(&floor, now + due * 0.9)).cell, cell, "{mode:?} at {now}: the same until then");
            }
            now += due + 0.002;
            frames += 1;
            if matches!(mode, Mode::GetUp | Mode::Stretch | Mode::Walk | Mode::Pet | Mode::Eat) {
                break;
            }
        }
        assert!(frames <= 60 * 5, "{mode:?} asked for {frames} frames in a minute");
    }
}

#[test]
fn its_habits_follow_the_switches() {
    let floor = Floor::new(VIEW, 0.66, &[]);
    let mut cat = Cat::new(0.0, 500.0, 1);
    assert!(cat.update(&Seen { saved: true, ..seen(&floor, 1.0) }));
    assert_eq!(cat.mode, Mode::Stretch, "after a save");
    let mut cat = Cat::new(0.0, 500.0, 1);
    run(&mut cat, &floor, 0.0, 12.0, |frame| frame.night = true);
    assert_eq!(cat.mode, Mode::Loaf, "it lies down early at night");
}

fn with_the_simple_cat() -> Harness {
    crate::i18n::install();
    crate::cat_overlay::register();
    // Unpacked before, so no frame waits for the thread.
    assert!(crate::cat_pictures::sheet(ATLAS).is_some() && crate::cat_pictures::sheet(MASK).is_some());
    let mut h = Harness::new();
    h.app.cat_overlay.pretend_simple = true;
    h.app.home.open = false;
    h.app.preferences.overlay_shader = crate::cat_overlay::ANIMATED.into();
    h
}

#[test]
fn it_shows_in_the_view_and_goes_when_the_cat_is_switched_off() {
    let mut h = with_the_simple_cat();
    h.frames(20);
    assert!(crate::cat_overlay::running(&h.app), "it counts as the running cat");
    let view = crate::plugin_overlay::cat_view(&h.ctx).unwrap();
    let cat = crate::plugin_overlay::cat_sprite(&h.app, &h.ctx).unwrap();
    assert!(view.contains_rect(cat) && cat.center().x < view.center().x, "{cat:?} in {view:?}");
    let sprites = &h.app.plugin_shaders.overlay_input.sprites;
    assert!(solidcraft_engine::plugin::shader::validate_sprites(sprites).is_ok());
    assert!(sprites[1].clicks && sprites[1].rect[2] < sprites[0].rect[2], "only the cat itself takes clicks");
    crate::cat_overlay::set_on(&mut h.app, false, false);
    h.frames(2);
    assert!(!crate::cat_overlay::running(&h.app) && h.app.cat_overlay.simple.pictures.is_empty());
    assert!(h.app.plugin_shaders.overlay_input.sprites.is_empty());
}

#[test]
fn reduced_motion_leaves_it_curled_up_in_one_place() {
    let mut h = with_the_simple_cat();
    h.app.cat_overlay.os_reduced_motion = true;
    h.frames(20);
    let first = crate::plugin_overlay::cat_sprite(&h.app, &h.ctx).unwrap();
    h.frames(20);
    assert_eq!(crate::plugin_overlay::cat_sprite(&h.app, &h.ctx), Some(first));
    let simple = &h.app.cat_overlay.simple;
    assert_eq!(simple.last.as_ref().unwrap().0, CURLED);
    assert_eq!(simple.pictures.keys().copied().collect::<Vec<_>>(), [CURLED], "and paints nothing else");
}

#[test]
fn a_new_coat_replaces_the_old_one_when_it_is_painted() {
    let mut h = with_the_simple_cat();
    h.frames(20);
    let old = h.app.cat_overlay.simple.last.as_ref().unwrap().1.id();
    h.app.preferences.cat_coat = "tuxedo".into();
    h.frame();
    assert_eq!(h.app.cat_overlay.simple.last.as_ref().unwrap().1.id(), old, "no gap between the two");
    h.frames(200);
    assert_ne!(h.app.cat_overlay.simple.last.as_ref().unwrap().1.id(), old);
}
