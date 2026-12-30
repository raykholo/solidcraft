use super::*;

/// #42385: `recess-corner-0.77.0.sc`, saved by the 0.77.0 release CLI. A plate of 40 x 40 x 4 with a recess of
/// 30 x 30 x 3 that is open on two sides: 6,400 - 2,700 = 3,700 mm^3. One Fillet of 3 mm, set to reduce its
/// radius to fit, rounds the recess's two rims and the upright edge between them. 0.77.0 took 2.999 mm.
///
/// By hand, at 3 mm: with q = (1 - pi/4) 3^2 the upright edge gains 3 q, and the rims lose q along the
/// 2 (30 - 3) mm the upright round leaves of them. Between them the round turns a quarter about the upright
/// round's axis and takes (pi/2) 3^3 (3/2 - pi/2 + 1/3) = 11.1346 (Pappus): 3,590.3632 mm^3 stay.
#[test]
fn a_fillet_0_77_0_reduced_to_fit_a_recess_corner_gets_its_full_radius() {
    let measured = |s: &mut Session, want: f64, tolerance: f64, when: &str| {
        let m = run(s, "inspect.measure", json!({}));
        let bodies = m["bodies"].as_array().unwrap();
        assert_eq!(bodies.len(), 1, "{when}: {m}");
        let found = bodies[0]["volume_mm3"].as_f64().unwrap();
        assert!((found - want).abs() < tolerance, "{when}: {found}, {want}");
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/recess-corner-0.77.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let saved = 3_590.436_096;
    measured(&mut s, saved, 1e-5, "shown as saved");
    let said = s.settle_recheck(true).join(" ");
    assert!(said.contains("came out differently"), "{said}");
    measured(&mut s, saved, 1e-5, "kept as saved");
    run(&mut s, "edit.undo", json!({}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()), "{:?}", s.model.results);
    measured(&mut s, 3_590.363_2, 1e-3, "rebuilt");
}
