use super::*;

/// #43013: `leaning-pin-clipped-by-its-end-0.80.0.sc`, saved by the 0.80.0 release CLI. A thin square
/// pin leans on a low step, one corner of its starting end stands out above the step, and the
/// step's edge has a round wider than the step is high. 0.80.0 put a straight post under the pin.
///
/// The design opens as saved, the rebuild says that it came out differently, and Undo shows the
/// rebuilt one: the pin runs on along its lean to the round. Its volume by hand is that of the
/// rounded step and of the pin outside the round, 33767.28416 mm³ (worked out at
/// `a_leaning_pins_exposed_starting_cap_does_not_clip_its_continuation` in `blend_room.rs`).
#[test]
fn a_leaning_pin_0_80_0_saved_on_a_straight_post_rebuilds_along_its_lean() {
    let measured = |s: &mut Session, want: f64, tolerance: f64, when: &str| {
        let m = run(s, "inspect.measure", json!({}));
        let bodies = m["bodies"].as_array().unwrap();
        assert_eq!(bodies.len(), 1, "{when}: {m}");
        let found = bodies[0]["volume_mm3"].as_f64().unwrap();
        assert!((found - want).abs() < tolerance, "{when}: {found}, {want}");
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/leaning-pin-clipped-by-its-end-0.80.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let saved = 33_767.343_858_2;
    measured(&mut s, saved, 1e-5, "shown as saved");
    let said = s.settle_recheck(true).join(" ");
    assert!(said.contains("came out differently"), "{said}");
    measured(&mut s, saved, 1e-5, "kept as saved");
    run(&mut s, "edit.undo", json!({}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()), "{:?}", s.model.results);
    measured(&mut s, 33_767.284_16, 2e-4, "rebuilt");
}
