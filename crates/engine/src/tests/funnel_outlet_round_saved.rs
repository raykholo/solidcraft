use super::*;

/// #43921: `funnel-outlet-round-0.77.0.sc`, saved by the 0.77.0 release CLI. A block of 60 x 60 x 48 mm with
/// a funnel from 40 to 24 mm square, 32 mm high, over an outlet of 24 x 24 x 16 mm, and a round of 3 mm on
/// one upright corner of the outlet. 0.77.0 stopped the round short on one sloping wall.
///
/// By hand the block without the round is 172,800 - 32/3 (1,600 + 576 + 960) - 9,216 = 130,133.3333 mm^3. The
/// round adds 28.8140 (derived in `a_round_in_a_funnel_s_square_outlet_reaches_both_sloping_walls`), and the
/// saved shape has 25.7257 of it.
#[test]
fn a_round_in_a_funnel_outlet_0_77_0_cut_short_reaches_both_walls() {
    let measured = |s: &mut Session, want: f64, tolerance: f64, when: &str| {
        let m = run(s, "inspect.measure", json!({}));
        let bodies = m["bodies"].as_array().unwrap();
        assert_eq!(bodies.len(), 1, "{when}: {m}");
        let found = bodies[0]["volume_mm3"].as_f64().unwrap();
        assert!((found - want).abs() < tolerance, "{when}: {found}, {want}");
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/funnel-outlet-round-0.77.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let saved = 130_159.059_0;
    measured(&mut s, saved, 1e-3, "shown as saved");
    let said = s.settle_recheck(true).join(" ");
    assert!(said.contains("came out differently"), "{said}");
    measured(&mut s, saved, 1e-3, "kept as saved");
    run(&mut s, "edit.undo", json!({}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()), "{:?}", s.model.results);
    measured(&mut s, 130_162.147_3, 1e-3, "rebuilt");
}
