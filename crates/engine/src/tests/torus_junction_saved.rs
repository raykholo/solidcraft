use super::*;

/// `torus-touching-box-edge-0.69.0.sc`, saved by 0.69.0: a 30 x 20 x 10 block joined with a torus
/// whose top circle touches the block's top edge at one point, where branches of their
/// intersection meet, and the block's far end moved out by 2. A trace that stops just short of
/// such a junction now ends at it (the boolean, blend, offset and split families' pending result
/// versions, `*-trace-reaches-junction-just-ahead.txt`). Opened, the part is shown as saved and
/// rebuilt once as the same solid, so nothing is said and nothing is unsaved, and the step after
/// the join still finds its face.
#[test]
fn a_torus_touching_a_box_edge_saved_by_0_69_0_reopens_as_the_same_solid() {
    let saved_volume = 6896.340739028525;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/torus-touching-box-edge-0.69.0.sc");
    let mut opened = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut opened, "doc.open", json!({"path": path}));
    assert!((volume(&mut opened) - saved_volume).abs() < 1e-7, "shown as saved: {}", volume(&mut opened));
    let said = opened.settle_recheck(true);
    assert!(said.is_empty() && !opened.is_dirty(), "{said:?}");
    assert!((volume(&mut opened) - saved_volume).abs() < 1e-7, "rebuilt: {}", volume(&mut opened));
    assert_eq!(run(&mut opened, "inspect.measure", json!({}))["bodies"][0]["faces"], 9);
    assert!(opened.model.results.iter().all(|r| r.error.is_none()), "{:?}", opened.model.results);
}

/// #31840: `ball-tangent-cylinder-far-out-refused-0.69.0.sc`, saved by 0.69.0: a ball of radius
/// R = 0.1 at (100000, -200000, 50000) (`Ball`) intersected with a cylinder 0.3 high (`Rod`) whose
/// axis stands R / 2 beside the ball's centre. The cylinder's radius, `Size`, was then changed from
/// 0.04 to 0.05, so it touches the ball from inside, where the branches of their intersection meet.
/// 0.69.0 refused that curve so far from the origin, and saved the two bodies apart.
///
/// The ball holds `4 pi R^3 / 3` and the cylinder `pi (R / 2)^2 0.3`. They share the integral of
/// `2 sqrt(R^2 - q^2)` over the circle `q = R cos a`: `R^3 (2 pi / 3 - 8 / 9)`.
#[test]
fn a_cylinder_touching_a_small_ball_inside_far_out_refused_by_0_69_0_intersects_on_open() {
    let cube = 0.1 * 0.1 * 0.1;
    let (ball, rod) = (4.0 / 3.0 * PI * cube, PI * 0.05 * 0.05 * 0.3);
    let shared = cube * (2.0 * PI / 3.0 - 8.0 / 9.0);
    let holds = |s: &mut Session, when: &str, want: &[(&str, f64)]| {
        let m = run(s, "inspect.measure", json!({}));
        let got: Vec<(&str, f64)> =
            m["bodies"].as_array().unwrap().iter().map(|b| (b["name"].as_str().unwrap(), b["volume_mm3"].as_f64().unwrap())).collect();
        let same = got.len() == want.len() && want.iter().all(|w| got.iter().any(|g| g.0 == w.0 && rel(g.1, w.1) < 1e-8));
        assert!(same, "{when}: {got:?} against {want:?}");
    };

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/ball-tangent-cylinder-far-out-refused-0.69.0.sc");
    let mut opened = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut opened, "doc.open", json!({"path": path}));
    holds(&mut opened, "shown as saved", &[("Ball", ball), ("Rod", rod)]);
    let refused = opened.model.results.iter().find(|r| r.name == "Combine1").unwrap();
    assert!(refused.error.is_some(), "0.69.0 refused it");
    let said = opened.settle_recheck(true).join(" ");
    assert!(said.contains("Ball came out differently"), "{said}");
    holds(&mut opened, "kept as saved", &[("Ball", ball), ("Rod", rod)]);
    run(&mut opened, "edit.undo", json!({}));
    assert!(opened.model.results.iter().all(|r| r.error.is_none()), "{:?}", opened.model.results);
    holds(&mut opened, "rebuilt", &[("Ball", shared)]);
}
