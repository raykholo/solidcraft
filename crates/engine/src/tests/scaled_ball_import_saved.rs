use super::*;

/// #42952: `import-scaled-ball-without-corner-0.76.0.sc`, saved by the 0.76.0 release CLI, holds one
/// imported STEP solid: a ball of radius 19.387 with one corner cut out, scaled 1.05 times along Y.
/// 0.76.0 left the ball's own face out, so it saved an open body of the three flat faces alone. Each
/// is a quarter of an ellipse: `π r² (1 + 2 * 1.05) / 4` together.
///
/// The design opens as saved, the rebuild says that it came out differently, and Undo shows the
/// rebuilt one: seven eighths of the ball, `7/8 * 4/3 π r³ * 1.05`.
#[test]
fn a_scaled_ball_0_76_0_saved_open_after_its_import_rebuilds_closed() {
    let r: f64 = 19.387;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/import-scaled-ball-without-corner-0.76.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let shown_as_saved = |s: &mut Session, when: &str| {
        let m = run(s, "inspect.measure", json!({}));
        let bodies = m["bodies"].as_array().unwrap();
        assert_eq!(bodies.len(), 1, "{when}: {m}");
        assert!(bodies[0]["closed"] == false && bodies[0]["faces"] == 3, "{when}: {m}");
        assert!(rel(bodies[0]["area_mm2"].as_f64().unwrap(), PI * r * r * 3.1 / 4.0) < 1e-6, "{when}: {m}");
    };
    shown_as_saved(&mut s, "shown as 0.76.0 saved it");
    let said = s.settle_recheck(true).join(" ");
    assert!(said.contains("came out differently"), "{said}");
    shown_as_saved(&mut s, "kept as saved");
    run(&mut s, "edit.undo", json!({}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()), "{:?}", s.model.results);
    let m = run(&mut s, "inspect.measure", json!({}));
    let bodies = m["bodies"].as_array().unwrap();
    assert_eq!(bodies.len(), 1, "{m}");
    assert!(bodies[0]["closed"] == true && bodies[0]["faces"] == 4, "one closed solid: {m}");
    assert!(rel(bodies[0]["volume_mm3"].as_f64().unwrap(), 7.0 / 6.0 * PI * r * r * r * 1.05) < 1e-7, "{m}");
}
