use super::*;

/// The volume and face count of the design's one body.
fn measured(s: &mut Session) -> (f64, u64) {
    let m = run(s, "inspect.measure", json!({}));
    assert_eq!(m["body_count"], 1, "{m}");
    (m["bodies"][0]["volume_mm3"].as_f64().unwrap(), m["bodies"][0]["faces"].as_u64().unwrap())
}

/// The design of `graze-ball-wedge-<operation>-0.69.0.sc`: the wedge with the section (10, 0),
/// (50, 0), (50, -20), (0, -20) in x and z, 0 <= y <= 100, and a ball of radius 10 about
/// (0, 50, 0), combined. The ball touches the wedge's top face z = 0 only at (10, 50, 0), on its
/// side x = 10, from outside, and the wedge's slanted face cuts into the ball there.
fn wedge_touched_by_a_ball(s: &mut Session, operation: &str) {
    run(s, "sketch.create", json!({"plane": "XZ"}));
    let corners = [[10, 0], [50, 0], [50, -20], [0, -20]];
    for (i, from) in corners.iter().enumerate() {
        run(s, "sketch.line", json!({"points": [from, corners[(i + 1) % 4]]}));
    }
    run(s, "sketch.finish", json!({}));
    run(s, "solid.extrude", json!({"distance": 100, "body_name": "B"}));
    run(s, "solid.sphere", json!({"radius": 10, "center": [0, 50, 0], "body_name": "S"}));
    run(s, "solid.combine", json!({"target": "B", "tools": ["S"], "operation": operation}));
}

/// #33610: a section that touches a side of a bounded plane from outside keeps its touch point,
/// and the boolean family's pending result version (`boolean-curve-grazing-plane-side-touch.txt`)
/// rebuilds saved booleans once on open. The combines SolidCraft 0.69.0 saved of
/// [`wedge_touched_by_a_ball`] rebuild to the same bodies, with nothing said and nothing unsaved.
/// By hand: the wedge holds 90000, and its slanted face 2x - z = 20 stands 20 / sqrt 5 from the
/// ball's centre, so it takes a cap of height h = 10 - 20 / sqrt 5 off the ball,
/// `pi h^2 (30 - h) / 3`.
#[test]
fn combines_touching_a_side_from_outside_saved_by_0_69_0_reopen_as_saved() {
    let h = 10.0 - 20.0 / 5f64.sqrt();
    let cap = PI * h * h * (30.0 - h) / 3.0;
    for (operation, want) in [("cut", 90000.0 - cap), ("join", 90000.0 + 4000.0 * PI / 3.0 - cap)] {
        let mut fresh = Session::default();
        wedge_touched_by_a_ball(&mut fresh, operation);
        let built = measured(&mut fresh);
        assert!(rel(built.0, want) < 1e-9, "{operation} built here: {built:?} against {want}");

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("src/tests/fixtures/graze-ball-wedge-{operation}-0.69.0.sc"));
        let mut opened = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
        run(&mut opened, "doc.open", json!({"path": path}));
        let saved = measured(&mut opened);
        assert!(rel(saved.0, want) < 1e-9 && saved.1 == built.1, "{operation} as 0.69.0 saved it: {saved:?} against {want}");
        let said = opened.settle_recheck(true);
        assert!(said.is_empty() && !opened.is_dirty(), "{operation}, the same body: {said:?}");
        let rebuilt = measured(&mut opened);
        assert!(rel(rebuilt.0, want) < 1e-9 && rebuilt.1 == built.1, "{operation} rebuilt: {rebuilt:?} against {want}");
    }
}

/// #29630: `grazing-cylinder-cut-refused-0.69.0.sc`, saved by SolidCraft 0.69.0: a prism 100 long on
/// the triangle a (-2.3934, -7.5499), b (2.3928, -7.5501), c (8.2373, -3.7476) (`Prism`), cut by a
/// cylinder along x that ends inside it at x = 6.5 (Cylinder1). The cylinder's diameter, `Bore`, was
/// then changed from 15.09 to 15.1, so its lowest line passes within 0.0001 of the bottom face.
/// 0.69.0 refused that cut and saved the prism whole.
///
/// The prism holds 100 times the triangle's area, 910.03472. The cut takes the integral of
/// `2 sqrt(r^2 - y^2)` over the part of the triangle with x < 6.5 and |y| < r. With
/// `F(y) = y sqrt(r^2 - y^2) + r^2 asin(y / r)`, constant below -r, that is the integral over x of
/// F on the side ac less F on the sides ab and bc: 63.971480995781, which leaves 846.063239004219.
#[test]
fn a_grazing_cylinder_cut_refused_by_0_69_0_builds_when_its_design_is_opened() {
    let (a, b, c) = ([-2.3934, -7.5499], [2.3928, -7.5501], [8.2373, -3.7476]);
    let whole = 50.0 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]));
    let left = whole - 63.971480995781;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/grazing-cylinder-cut-refused-0.69.0.sc");
    let mut opened = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut opened, "doc.open", json!({"path": path}));
    let saved = measured(&mut opened);
    assert!(rel(saved.0, whole) < 1e-9 && saved.1 == 5, "as 0.69.0 saved it: {saved:?} against {whole}");
    let refused = opened.model.results.iter().find(|r| r.name == "Cylinder1").unwrap();
    assert!(refused.error.is_some(), "0.69.0 refused it");
    let said = opened.settle_recheck(true).join(" ");
    assert!(said.contains("Prism came out differently"), "{said}");
    let kept = measured(&mut opened);
    assert!(rel(kept.0, whole) < 1e-9 && kept.1 == 5, "kept as saved: {kept:?} against {whole}");
    run(&mut opened, "edit.undo", json!({}));
    assert!(opened.model.results.iter().all(|r| r.error.is_none()), "{:?}", opened.model.results);
    let rebuilt = measured(&mut opened);
    assert!((rebuilt.0 - left).abs() < 1e-6, "rebuilt: {rebuilt:?} against {left}");
}
