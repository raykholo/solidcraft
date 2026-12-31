use super::*;

/// A boss of radius 20, 60 high, on a plate 120 by 120 by 40, with a flat 16 from its axis that leans 1 in 40,
/// also through the plate's front, and a chamfer of 2.8 along the boss by 3.8 along the flat on the edge at +X
/// (#45398). 0.78.0 took 514.966 mm3 off with nothing said. By hand it is 200.583465: the contacts at
/// the angle `t` about the axis follow from the two distances in the plane square to both faces, the chamfer is the
/// ruled surface of the lines between them, and Green's theorem gives its slice at each height. The part before
/// it is 576000 - 120 * 44.5 * 40 for the plate and the boss's level sections less their segments.
#[test]
fn a_chamfer_beside_a_leaning_flat_on_a_boss_saved_by_0_78_0_opens_as_saved() {
    let measured = |s: &mut Session, want: f64, tolerance: f64, when: &str| {
        let m = run(s, "inspect.measure", json!({}));
        let bodies = m["bodies"].as_array().unwrap();
        assert_eq!(bodies.len(), 1, "{when}: {m}");
        let found = bodies[0]["volume_mm3"].as_f64().unwrap();
        assert!((found - want).abs() < tolerance, "{when}: {found}, {want}");
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/boss_leaning_flat_chamfer_0_78_0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let saved = 434_374.859_443_414_5;
    measured(&mut s, saved, 1e-6, "shown as saved");
    let said = s.settle_recheck(true).join(" ");
    assert!(said.contains("came out differently"), "{said}");
    measured(&mut s, saved, 1e-6, "kept as saved");
    run(&mut s, "edit.undo", json!({}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()), "{:?}", s.model.results);
    measured(&mut s, 434_689.242_084, 1e-3, "rebuilt");
}
