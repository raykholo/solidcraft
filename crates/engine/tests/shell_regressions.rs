//! Shell regressions found by the robustness fuzzer (docs/robustness.md).
//!
//! The box-on-box designs below have a saddle corner: where the top box's left face meets the
//! lower box's back face, four planar faces meet with convex and concave edges in turn (the
//! top box overhangs the lower box's back face). A shell splits that corner into two corners
//! joined by a new edge.
//!
//! Lower box `[0, 25] × [0, 17.5] × [0, 35]`, top box `[7.5, 22.5] × [0, 17.5 + o] × [35, 42.5]`.
//! With the bottom face open, a shell of thickness `t` leaves this cavity (for `o < 17.5 − 2t`):
//!
//! - in the lower box: `[t, 25 − t] × [t, 17.5 − t] × [0, 35 − t]`
//! - in the top box, over the lower box: `[7.5 + t, 22.5 − t] × [t, 17.5 − t] × [35 − t, 42.5 − t]`
//! - in the overhang: `[7.5 + t, 22.5 − t] × [17.5 − t, 17.5 + o − t] × [35 + t, 42.5 − t]`
//!
//! The shell's volume is the solid's volume less those three boxes.
use serde_json::json;
use solidcraft_engine::Session;

fn run(s: &mut Session, id: &str, p: serde_json::Value) {
    if let Err(e) = s.execute(id, &p) {
        panic!("{id} {p}: {e}");
    }
}

/// The box on a box, overhanging the lower box's back face by `o`.
fn box_on_box(o: f64) -> Session {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"height": 35.0, "length": 25.0, "width": 17.5}));
    run(&mut s, "solid.box", json!({"corner": [7.5, 0.0, 35.0], "height": 7.5, "length": 15.0, "operation": "join", "width": 17.5 + o}));
    s
}

/// The shell's volume with the bottom face open (see the module comment).
fn open_bottom_shell_volume(o: f64, t: f64) -> f64 {
    let solid = 25.0 * 17.5 * 35.0 + 15.0 * (17.5 + o) * 7.5;
    let lower = (25.0 - 2.0 * t) * (17.5 - 2.0 * t) * (35.0 - t);
    let above = (15.0 - 2.0 * t) * (17.5 - 2.0 * t) * 7.5;
    let overhang = (15.0 - 2.0 * t) * o * (7.5 - 2.0 * t);
    solid - lower - above - overhang
}

/// Seed 83 (minimised): the overhang is 2.5 mm, and the shell opens the top box's left face.
/// The shell refused the saddle corner (`a corner whose faces don't meet the same way`).
#[test]
fn shell_box_on_box_overhanging_saddle_corner() {
    let mut s = box_on_box(2.5);
    run(&mut s, "solid.shell", json!({"faces": [[7.5, 17.5, 38.75]], "thickness": 1.5}));
    sound(&s);
    // The bottom closed and the top box's left face x = 7.5 open, so the cavity in the top box
    // runs out to it: [1.5, 23.5] × [1.5, 16] × [1.5, 33.5] in the lower box,
    // [7.5, 21] × [1.5, 16] × [33.5, 41] over it and [7.5, 21] × [16, 18.5] × [36.5, 41] in the
    // overhang, out of the solid's 25 × 17.5 × 35 + 15 × 20 × 7.5.
    let want = 25.0 * 17.5 * 35.0 + 15.0 * 20.0 * 7.5 - 22.0 * 14.5 * 32.0 - 13.5 * 14.5 * 7.5 - 13.5 * 2.5 * 4.5;
    let got = volume(&s);
    assert!((got - want).abs() < 1e-6 * want, "shell volume {got}, want {want}");
}

/// The same saddle corner with the bottom open: every face round the corner moves, and the
/// volume is exact.
#[test]
fn shell_saddle_corner_volume_is_exact() {
    for t in [1.0, 1.5] {
        let mut s = box_on_box(2.5);
        run(&mut s, "solid.shell", json!({"faces": [[12.5, 8.75, 0.0]], "thickness": t}));
        sound(&s);
        let (got, want) = (volume(&s), open_bottom_shell_volume(2.5, t));
        assert!((got - want).abs() < 1e-6 * want, "thickness {t}: shell volume {got}, want {want}");
    }
}

/// An overhang (1 mm) thinner than the wall (1.5 mm): the overhang's cavity is only 1 mm deep.
/// A corner landing outside the solid, or a wall left thin, would change the volume.
#[test]
fn shell_saddle_corner_with_an_overhang_thinner_than_the_wall() {
    let mut s = box_on_box(1.0);
    run(&mut s, "solid.shell", json!({"faces": [[12.5, 8.75, 0.0]], "thickness": 1.5}));
    sound(&s);
    let (got, want) = (volume(&s), open_bottom_shell_volume(1.0, 1.5));
    assert!((got - want).abs() < 1e-6 * want, "shell volume {got}, want {want}");
}

fn volume(s: &Session) -> f64 {
    s.model.state().bodies.iter().map(|b| solidcraft_kernel::measure(&b.body).map(|m| m.volume).unwrap_or(f64::NAN)).sum()
}

fn sound(s: &Session) {
    let errors: Vec<_> = s.model.results.iter().filter_map(|r| r.error.clone()).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let st = s.model.state();
    assert_eq!(st.bodies.len(), 1, "one body");
    for b in &st.bodies {
        assert_eq!(b.body.shell_count(), 1, "one shell");
        assert!(b.body.validity().is_empty(), "{:?}", b.body.validity());
    }
}

/// A shell that opens no face (rig shell/4009): a closed hollow body, the void sealed inside. A
/// 40 × 30 × 12.5 box with a 2.5 wall inside leaves a 35 × 25 × 7.5 void; grown 2.5 outside, the
/// walls are a 45 × 35 × 17.5 box less the original.
#[test]
fn a_shell_that_opens_no_face_seals_its_void() {
    for (direction, want, shells) in [("inside", 15000.0 - 35.0 * 25.0 * 7.5, 2), ("outside", 45.0 * 35.0 * 17.5 - 15000.0, 2)] {
        let mut s = Session::default();
        run(&mut s, "solid.box", json!({"length": 40.0, "width": 30.0, "height": 12.5}));
        run(&mut s, "solid.shell", json!({"faces": [], "thickness": 2.5, "direction": direction}));
        let errors: Vec<_> = s.model.results.iter().filter_map(|r| r.error.clone()).collect();
        assert!(errors.is_empty(), "{direction}: {errors:?}");
        let st = s.model.state();
        assert_eq!(st.bodies.len(), 1, "{direction}: one body");
        assert_eq!(st.bodies[0].body.shell_count(), shells, "{direction}: an outer and an inner shell");
        let got = volume(&s);
        assert!((got - want).abs() < 1e-6 * want, "{direction}: volume {got}, want {want}");
    }
}

/// #17158: a box with a round pocket cut into its top through two of its sides, and the two
/// edges where the pocket's wall meets those sides rounded, so each round is tangent to the
/// pocket's wall. An outside shell moves the round and the wall out together: they stay
/// tangent along a line and meet the pocket's floor there. The shell was refused (`how far its
/// neighbours extend to meet it has no certified bound`); it builds one closed sound body.
#[test]
fn an_outside_shell_of_a_round_tangent_to_a_pocket_wall_builds() {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 40, "width": 30, "height": 10}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "offset": 10}));
    run(&mut s, "sketch.circle.center", json!({"center": [35, 5], "radius": 10}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "solid.extrude", json!({"distance": 4, "direction": "negative", "operation": "cut"}));
    // where the pocket's wall (radius 10 about (35, 5)) leaves the sides x = 40 and y = 0
    run(&mut s, "solid.fillet", json!({"edges": [[40.0, 13.660254037844387, 8.0], [26.339745962155614, 0.0, 8.0]], "radius": 2}));
    run(&mut s, "solid.shell", json!({"faces": [[10, 10, 0]], "thickness": 1.5, "direction": "outside"}));
    sound(&s);
}

/// #17210: a disc with two circles swept down slanting lines onto it from either side, both
/// ending on one circle on the disc's top (oblique cylinders, mirror images, tangent to each
/// other where their crossing curve meets the disc). Shelled with the bottom open, the two
/// walls' offsets meet on that circle's offset and on a curve through it, which crosses the
/// offset top below the circle: the edge between the walls runs past the tangent point to
/// its vertex there. The shell left a gap (`a gap in its offset's loops cannot be bridged`).
/// The join itself is the kernel's `intersection_pieces_through_a_tangent_point_are_one_curve`.
#[test]
fn a_shell_of_two_sweeps_from_one_circle_meets_past_their_tangent_point() {
    let mut s = Session::default();
    let feature = |s: &mut Session, f: serde_json::Value| run(s, "timeline.add", json!({ "feature": f }));
    feature(
        &mut s,
        json!({"id": 1, "name": "Sketch1", "type": "sketch", "plane": {"type": "origin", "name": "XY"}, "sketch": {
        "points": [{"id": "origin", "pos": [0.0, 0.0], "fixed": true}, {"id": "c1.center", "pos": [0.0, 0.0], "fixed": false}],
        "curves": [{"id": "c1", "type": "circle", "c": 1, "r": 30.0, "construction": false}], "constraints": [], "counters": {"c": 1}}}),
    );
    feature(
        &mut s,
        json!({"id": 2, "name": "Extrude1", "type": "extrude", "sketch": 1, "body_names": ["Body1"], "operation": "new_body",
        "profiles": {"type": "curves", "loops": [["c1"]]}, "extent": {"distance": "8", "convention": "total_distance", "direction": "positive"}}),
    );
    feature(
        &mut s,
        json!({"id": 3, "name": "Sketch2", "type": "sketch", "plane": {"type": "flipped", "base": {"type": "origin", "name": "XZ"}}, "sketch": {
        "points": [{"id": "origin", "pos": [0.0, 0.0], "fixed": true}, {"id": "l1.start", "pos": [0.0, 8.0], "fixed": false},
            {"id": "l1.end", "pos": [40.0, 40.0], "fixed": false}, {"id": "l2.end", "pos": [-40.0, 40.0], "fixed": false}],
        "curves": [{"id": "l1", "type": "line", "a": 1, "b": 2, "construction": false}, {"id": "l2", "type": "line", "a": 1, "b": 3, "construction": false}],
        "constraints": [], "counters": {"l": 2}}}),
    );
    feature(
        &mut s,
        json!({"id": 4, "name": "Plane1", "type": "construction_plane", "plane": {"type": "through_point", "base": {"type": "origin", "name": "XY"},
        "point": {"type": "sketch_point", "sketch": 3, "point": "l1.end"}}}),
    );
    feature(
        &mut s,
        json!({"id": 5, "name": "Sketch3", "type": "sketch", "plane": {"type": "construction", "feature": 4}, "sketch": {
        "points": [{"id": "origin", "pos": [0.0, 0.0], "fixed": true}, {"id": "c1.center", "pos": [40.0, 0.0], "fixed": false}, {"id": "c2.center", "pos": [-40.0, 0.0], "fixed": false}],
        "curves": [{"id": "c1", "type": "circle", "c": 1, "r": 20.0, "construction": false}, {"id": "c2", "type": "circle", "c": 2, "r": 20.0, "construction": false}],
        "constraints": [], "counters": {"c": 2}}}),
    );
    feature(
        &mut s,
        json!({"id": 6, "name": "Sweep1", "type": "sweep", "sketch": 5, "profiles": {"type": "curves", "loops": [["c2"]]}, "path_sketch": 3, "path": ["l2"], "operation": "join"}),
    );
    feature(
        &mut s,
        json!({"id": 7, "name": "Sweep2", "type": "sweep", "sketch": 5, "profiles": {"type": "curves", "loops": [["c1"]]}, "path_sketch": 3, "path": ["l1"], "operation": "join"}),
    );
    run(&mut s, "solid.shell", json!({"body": "Body1", "faces": [[10.0, -10.0, 0.0]], "thickness": "1.5 mm", "tangent_chain": true}));
    sound(&s);
}

/// A box with a curved tunnel lofted through it (from a circle on its side, through a tilted
/// circle, to a circle on its bottom), shelled 2 mm with its top open. The shell builds but
/// SMLib's check refuses it ("Face Near missing Seam": an edge close to the seam of the tunnel's
/// wall) ([T-202](https://tickets.solidcraft.io/t/202), solidcore#3318). It must give a valid
/// body that weighs less than the solid.
#[test]
fn shell_of_a_box_with_a_lofted_tunnel() {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 80, "width": 50, "height": 30, "corner": [-30, -25, 0], "body_name": "Body1"}));
    run(&mut s, "sketch.create", json!({"plane": {"origin": [50, 0, 0], "x_dir": [0, 1, 0], "y_dir": [0, 0, 1]}, "name": "A"}));
    run(&mut s, "sketch.circle.center", json!({"center": [0, 15], "radius": 8}));
    run(&mut s, "sketch.finish", json!({}));
    let tilt = std::f64::consts::FRAC_1_SQRT_2;
    run(&mut s, "sketch.create", json!({"plane": {"origin": [25, 0, 18], "x_dir": [0, 1, 0], "y_dir": [tilt, 0, tilt]}, "name": "B"}));
    run(&mut s, "sketch.circle.center", json!({"center": [0, 0], "radius": 9}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "C"}));
    run(&mut s, "sketch.circle.center", json!({"center": [0, 0], "radius": 10}));
    run(&mut s, "sketch.finish", json!({}));
    let sections = json!([{"sketch": "A", "profiles": [0]}, {"sketch": "B", "profiles": [0]}, {"sketch": "C", "profiles": [0]}]);
    run(&mut s, "solid.loft", json!({"sections": sections, "operation": "cut", "targets": ["Body1"]}));
    let solid = volume(&s);
    run(&mut s, "solid.shell", json!({"body": "Body1", "faces": [[-20, 20, 30]], "thickness": "2 mm"}));
    let state = s.model.state();
    for b in &state.bodies {
        assert!(b.body.validity().is_empty(), "{:?}", b.body.validity());
    }
    let shelled = volume(&s);
    assert!(shelled > 0.0 && shelled < solid, "{shelled} vs {solid}");
}

/// A cylinder cut through the wall of a closed shell into its void (#20766).
/// SMLib boolean difference creates cellular decomposition in void space outside
/// the solid; the export must omit void-void partition faces rather than failing.
#[test]
fn cut_into_shelled_spline_extrusion_void() {
    let mut s = Session::default();
    s.param_check = solidcraft_engine::schema::ParamCheck::Strict;
    run(&mut s, "sketch.create", json!({"name": "Outline", "plane": {"origin": [0, 0, 0], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}}));
    run(
        &mut s,
        "sketch.spline.fit_point",
        json!({"periodic": true, "points": [[30.0, 0.0], [22.7, 15.1], [0.0, 18.0], [-22.7, 15.1], [-30.0, 0.0], [-19.7, -13.1], [-0.0, -22.0], [19.7, -13.1]]}),
    );
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "solid.extrude", json!({"sketch": "Outline", "distance": 25.0, "operation": "new", "body_name": "Part"}));
    run(&mut s, "solid.shell", json!({"faces": [], "thickness": 1.9, "body": "Part"}));
    run(
        &mut s,
        "solid.cylinder",
        json!({"radius": 1.9, "height": 12.5, "base": [30.073191071849813, 1.8963088922587372, 12.5], "axis": "Z", "operation": "cut", "targets": ["Part"]}),
    );
    let errors: Vec<String> = s.model.results.iter().filter_map(|r| r.error.clone()).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let state = s.model.state();
    assert_eq!(state.bodies.len(), 1);
    assert!(state.bodies[0].body.validity().is_empty(), "{:?}", state.bodies[0].body.validity());
}

/// #25445: the public enclosure timeline, rebuilt without cached bodies.
/// Sketch2 uses its saved solved coordinates with the projection links frozen;
/// reprojecting those old edges on the current kernel loses the lower region.
/// Interior points (0, 0) and (5, -45) select the two saved intersecting regions
/// without depending on the old projected curve-list identities.
#[test]
fn shell_opencyclos_case() {
    const DESIGN: &str = r###"{"features":[{"id":1,"least_face_piece_order":true,"name":"Sketch1","plane":{"base":{"name":"XZ","type":"origin"},"type":"flipped"},"sketch":{"constraints":[{"id":"k1","l":0,"type":"horizontal"},{"id":"k2","l":2,"type":"horizontal"},{"id":"k3","l":1,"type":"vertical"},{"id":"k4","l":3,"type":"vertical"},{"id":"k5","l":4,"p":5,"type":"midpoint"},{"id":"k6","p":0,"q":5,"type":"coincident"},{"id":"k7","l":1,"param":"d1","type":"length","value":99.27},{"id":"k8","l":0,"param":"d2","type":"length","value":47.53},{"id":"k9","l":6,"type":"horizontal"},{"id":"k10","l":8,"type":"horizontal"},{"id":"k11","l":7,"type":"vertical"},{"id":"k12","l":9,"type":"vertical"},{"id":"k13","l":10,"p":10,"type":"midpoint"},{"id":"k14","l":7,"param":"d5","type":"length","value":70.27},{"id":"k15","l":6,"param":"d6","type":"length","value":39.53},{"id":"k16","l":2,"p":8,"param":"d7","text":[-1.8008702970694301,23.543687977173533],"type":"point_line_distance","value":14.0},{"id":"k17","l":1,"p":7,"param":"d8","text":[-1.1543467409331463,-13.117649581764649],"type":"point_line_distance","value":4.0},{"driven":true,"id":"k18","l":3,"p":9,"text":[0.26500000000000057,-55.635],"type":"point_line_distance","value":4.0},{"driven":true,"id":"k19","l":0,"p":6,"text":[-1.365000000000002,-24.265],"type":"point_line_distance","value":15.0}],"counters":{"k":19,"l":12,"p":10},"curves":[{"a":1,"b":2,"construction":false,"id":"l1","type":"line"},{"a":2,"b":3,"construction":false,"id":"l2","type":"line"},{"a":3,"b":4,"construction":false,"id":"l3","type":"line"},{"a":4,"b":1,"construction":false,"id":"l4","type":"line"},{"a":1,"b":3,"construction":true,"id":"l5","type":"line"},{"a":2,"b":4,"construction":true,"id":"l6","type":"line"},{"a":6,"b":7,"construction":false,"id":"l7","type":"line"},{"a":7,"b":8,"construction":false,"id":"l8","type":"line"},{"a":8,"b":9,"construction":false,"id":"l9","type":"line"},{"a":9,"b":6,"construction":false,"id":"l10","type":"line"},{"a":6,"b":8,"construction":true,"id":"l11","type":"line"},{"a":7,"b":9,"construction":true,"id":"l12","type":"line"}],"points":[{"fixed":true,"id":"origin","pos":[0.0,0.0]},{"fixed":false,"id":"p1","pos":[-23.765,-49.635]},{"fixed":false,"id":"p2","pos":[23.765,-49.635]},{"fixed":false,"id":"p3","pos":[23.765,49.635]},{"fixed":false,"id":"p4","pos":[-23.765,49.635]},{"fixed":false,"id":"p5","pos":[0.0,0.0]},{"fixed":false,"id":"p6","pos":[-19.765,-34.635]},{"fixed":false,"id":"p7","pos":[19.765,-34.635]},{"fixed":false,"id":"p8","pos":[19.765,35.635]},{"fixed":false,"id":"p9","pos":[-19.765,35.635]},{"fixed":false,"id":"p10","pos":[0.0,0.5]}]},"suppressed":false,"type":"sketch"},{"body_names":["Body1"],"extent":{"convention":"total_distance","direction":"positive","distance":"2","distance2":"20"},"id":2,"least_face_piece_order":true,"name":"Extrude1","operation":"new_body","param_names":["d3","d4"],"profiles":{"loops":[["l1","l2","l3","l4"]],"type":"curves"},"sketch":1,"suppressed":false,"type":"extrude"},{"body":"Body1","distance":"4.5","distance2":"8","edge_names":["F2:side:l2|F2:side:l3","F2:side:l3|F2:side:l4"],"edge_refs":[{"dir":[0.0,-1.0,0.0],"max":[23.765,20.0,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,-1.0,0.0],"max":[23.765,20.0,49.635],"min":[-23.765,-2.0,-49.635]}],"edges":[[23.765,9.0,49.635],[-23.765,9.0,49.635]],"id":3,"least_face_piece_order":true,"name":"Chamfer1","param_names":["d9","d10"],"suppressed":false,"type":"chamfer"},{"body":"Body1","distance":"5.525 mm","distance2":"8 mm","edge_names":["F2:side:l1|F2:side:l4","F2:side:l1|F2:side:l2"],"edge_refs":[{"dir":[0.0,-1.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,-1.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]}],"edges":[[-23.765,9.0,-49.635],[23.765,9.0,-49.635]],"flip":true,"id":4,"least_face_piece_order":true,"name":"Chamfer2","param_names":["d11","d12"],"suppressed":false,"type":"chamfer"},{"body":"Body1","distance":"6 mm","distance2":"2 mm","edge_names":["F2:side:l1|F2:top"],"edge_refs":[{"dir":[1.0,0.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]}],"edges":[[1.7763568394002505e-15,-1.9999999999999991,-49.635000000000005]],"id":5,"least_face_piece_order":true,"name":"Chamfer3","param_names":["d13","d14"],"suppressed":false,"type":"chamfer"},{"body":"Body1","distance":"6 mm","distance2":"2 mm","edge_names":["F2:side:l3|F2:top"],"edge_refs":[{"dir":[-1.0,0.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]}],"edges":[[0.0,-1.9999999999999991,49.635]],"flip":true,"id":6,"least_face_piece_order":true,"name":"Chamfer4","param_names":["d15","d16"],"suppressed":false,"type":"chamfer"},{"body":"Body1","edge_names":["F2:top|F6:blend(F2:side:l3|F2:top)"],"edge_refs":[{"dir":[-1.0,0.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]}],"edges":[[7.105427357601002e-15,-1.9999999999999964,43.635000000000005]],"id":7,"least_face_piece_order":true,"name":"Fillet1","param_names":["d17"],"radius":"15","suppressed":false,"type":"fillet"},{"body":"Body1","edge_names":["F2:side:l3|F3:blend(F2:side:l2|F2:side:l3)","F2:side:l3|F3:blend(F2:side:l3|F2:side:l4)"],"edge_refs":[{"dir":[0.0,-1.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,-1.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]}],"edges":[[19.265000000000004,10.0,49.635],[-19.264999999999997,10.000000000000002,49.635]],"id":8,"least_face_piece_order":true,"name":"Fillet2","param_names":["d18"],"radius":"5 mm","suppressed":false,"type":"fillet"},{"body":"Body1","edge_names":["F2:side:l2|F3:blend(F2:side:l2|F2:side:l3)","F2:side:l4|F3:blend(F2:side:l3|F2:side:l4)"],"edge_refs":[{"dir":[0.0,-1.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,-1.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]}],"edges":[[23.765,9.003142310984305,41.635],[-23.765,9.003142310984305,41.635]],"id":13,"least_face_piece_order":true,"name":"Fillet3","param_names":["d20"],"radius":"17.750","suppressed":false,"type":"fillet"},{"body":"Body1","edge_names":["F2:side:l1|F4:blend(F2:side:l1|F2:side:l2)","F2:side:l2|F4:blend(F2:side:l1|F2:side:l2)","F2:side:l1|F4:blend(F2:side:l1|F2:side:l4)","F2:side:l4|F4:blend(F2:side:l1|F2:side:l4)"],"edge_refs":[{"dir":[0.0,-1.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,-1.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,-1.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,-1.0,0.0],"max":[23.765,20.000000000000004,49.635],"min":[-23.765,-2.0,-49.635]}],"edges":[[18.240000000000002,10.000000000000002,-49.635],[23.765,9.000000000000004,-41.635],[-18.240000000000002,10.0,-49.635],[-23.765,9.0,-41.635]],"id":14,"least_face_piece_order":true,"name":"Fillet4","param_names":["d19"],"radius":"5","suppressed":false,"type":"fillet"},{"body":"Body1","edge_names":["F2:side:l2|F2:top","F14:blend(F2:side:l2|F4:blend(F2:side:l1|F2:side:l2))|F2:top","F13:blend(F2:side:l2|F3:blend(F2:side:l2|F2:side:l3))|F2:top","F2:top|F4:blend(F2:side:l1|F2:side:l2)","F13:blend(F2:side:l2|F3:blend(F2:side:l2|F2:side:l3))|F7:blend(F2:top|F6:blend(F2:side:l3|F2:top))","F3:blend(F2:side:l2|F2:side:l3)|F7:blend(F2:top|F6:blend(F2:side:l3|F2:top))","F3:blend(F2:side:l2|F2:side:l3)|F6:blend(F2:side:l3|F2:top)","F6:blend(F2:side:l3|F2:top)|F8:blend(F2:side:l3|F3:blend(F2:side:l2|F2:side:l3))","F2:side:l3|F6:blend(F2:side:l3|F2:top)","F6:blend(F2:side:l3|F2:top)|F8:blend(F2:side:l3|F3:blend(F2:side:l3|F2:side:l4))","F3:blend(F2:side:l3|F2:side:l4)|F6:blend(F2:side:l3|F2:top)","F3:blend(F2:side:l3|F2:side:l4)|F7:blend(F2:top|F6:blend(F2:side:l3|F2:top))","F13:blend(F2:side:l4|F3:blend(F2:side:l3|F2:side:l4))|F7:blend(F2:top|F6:blend(F2:side:l3|F2:top))","F13:blend(F2:side:l4|F3:blend(F2:side:l3|F2:side:l4))|F2:top","F2:side:l4|F2:top","F14:blend(F2:side:l4|F4:blend(F2:side:l1|F2:side:l4))|F2:top","F2:top|F4:blend(F2:side:l1|F2:side:l4)","F4:blend(F2:side:l1|F2:side:l2)|F5:blend(F2:side:l1|F2:top)","F14:blend(F2:side:l1|F4:blend(F2:side:l1|F2:side:l2))|F5:blend(F2:side:l1|F2:top)","F2:side:l1|F5:blend(F2:side:l1|F2:top)","F14:blend(F2:side:l1|F4:blend(F2:side:l1|F2:side:l4))|F5:blend(F2:side:l1|F2:top)","F4:blend(F2:side:l1|F2:side:l4)|F5:blend(F2:side:l1|F2:top)","F2:top|F5:blend(F2:side:l1|F2:top)"],"edge_refs":[{"dir":[0.0,0.0,1.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[-0.5682736299015002,0.0,-0.822839645106246],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[-0.4718777615183755,0.2712721390668575,0.8388937982548795],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[-0.4707949843616535,0.2789896203624622,0.8369688610873881],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[-1.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[-0.4707949843616549,-0.27898962036246294,-0.8369688610873871],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.47187776151836824,0.271272139066855,0.8388937982548846],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,-1.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[-0.568273629901503,0.0,0.8228396451062441],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.5480332737035093,-0.26451078067137707,0.7935323420141319],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[1.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[0.5480332737035101,0.2645107806713772,-0.7935323420141314],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]},{"dir":[1.0,0.0,0.0],"max":[23.765000000000004,20.000000000000007,49.635],"min":[-23.765,-2.0,-49.635]}],"edges":[[23.765,-2.0,-1.5454362426099806],[23.538415502952585,-1.9999999999999996,-41.56436186407717],[23.637070049975627,-2.0,39.10824768679057],[22.631474112765602,-1.9999999999999973,-43.27630445210409],[22.51592972015049,-1.8186497473840895,43.52606841412829],[21.41325588293219,-1.2717613535190255,45.815878430342764],[21.01984312271853,-1.0399070356850582,46.515278892944835],[18.888600215296133,-0.23414048660865874,48.932578540174006],[0.0,1.1102230246251565e-16,49.635],[-18.88860021529614,-0.23414048660865594,48.93257854017402],[-21.019843122718537,-1.039907035685057,46.51527889294482],[-21.413255882932198,-1.2717613535190273,45.815878430342764],[-22.51592972015049,-1.8186497473840877,43.52606841412829],[-23.637070049975627,-1.9999999999999996,39.10824768679058],[-23.765,-2.0,-1.5454362426099664],[-23.538415502952578,-1.9999999999999996,-41.56436186407717],[-22.63147411276562,-2.0,-43.276304452104085],[21.05727756087318,-1.3597719750820776,-45.555684074753756],[17.95943587857357,-0.1953741237460619,-49.0488776287618],[1.7763568394002505e-15,-1.7706595409950358e-15,-49.635],[-17.959435878573565,-0.19537412374606597,-49.048877628761794],[-21.0572775608732,-1.359771975082083,-45.55568407475375],[-1.7763568394002505e-14,-1.9999999999999973,-43.635000000000005]],"id":16,"name":"Fillet5","param_names":["d21"],"radius":"1.2","suppressed":false,"turn":"auto","type":"fillet"},{"id":10,"least_face_piece_order":true,"name":"Sketch2","plane":{"name":"YZ","type":"origin"},"sketch":{"constraints":[],"counters":{"a":7,"j":37,"k":61,"l":81,"p":122,"pat":1},"curves":[{"a":1,"b":2,"construction":false,"id":"l49","type":"line"},{"a":4,"b":5,"c":3,"construction":false,"id":"a3","type":"arc"},{"a":6,"b":7,"construction":false,"id":"l50","type":"line"},{"a":8,"b":9,"construction":false,"id":"l51","type":"line"},{"a":11,"b":12,"c":10,"construction":false,"id":"a4","type":"arc"},{"a":14,"b":15,"c":13,"construction":false,"id":"a5","type":"arc"},{"a":16,"b":17,"construction":false,"id":"l52","type":"line"},{"a":18,"b":19,"construction":false,"id":"l53","type":"line"},{"a":20,"b":21,"construction":false,"id":"l54","type":"line"},{"a":22,"b":23,"construction":false,"id":"l55","type":"line"},{"a":24,"b":25,"construction":false,"id":"l56","type":"line"},{"a":27,"b":28,"c":26,"construction":false,"id":"a6","type":"arc"},{"a":29,"b":30,"construction":false,"id":"l57","type":"line"},{"a":32,"b":33,"c":31,"construction":false,"id":"a7","type":"arc"},{"a":34,"b":35,"construction":false,"id":"l58","type":"line"},{"a":36,"b":37,"construction":false,"id":"l59","type":"line"},{"a":38,"b":39,"construction":false,"id":"l60","type":"line"},{"a":40,"b":41,"construction":false,"id":"l61","type":"line"},{"a":41,"b":42,"construction":false,"id":"l62","type":"line"},{"a":42,"b":43,"construction":false,"id":"l63","type":"line"},{"a":50,"b":51,"construction":false,"id":"l64","type":"line"},{"a":52,"b":53,"construction":false,"id":"l65","type":"line"},{"a":54,"b":56,"construction":false,"id":"l66","type":"line"},{"a":55,"b":49,"construction":false,"id":"l67","type":"line"},{"a":44,"b":46,"construction":true,"id":"l68","type":"line"},{"a":45,"b":47,"construction":true,"id":"l69","type":"line"},{"a":49,"b":50,"construction":false,"id":"l70","type":"line"},{"a":51,"b":52,"construction":false,"id":"l71","type":"line"},{"a":53,"b":54,"construction":false,"id":"l72","type":"line"},{"a":55,"b":56,"construction":false,"id":"l73","type":"line"},{"a":57,"b":58,"construction":false,"id":"l74","type":"line"},{"a":59,"b":60,"construction":false,"id":"l75","type":"line"},{"a":61,"b":62,"construction":false,"id":"l76","type":"line"},{"a":63,"b":64,"construction":false,"id":"l77","type":"line"},{"a":64,"b":57,"construction":false,"id":"l78","type":"line"},{"a":58,"b":59,"construction":false,"id":"l79","type":"line"},{"a":60,"b":61,"construction":false,"id":"l80","type":"line"},{"a":63,"b":62,"construction":false,"id":"l81","type":"line"}],"links":[],"patterns":[],"points":[{"fixed":true,"id":"origin","pos":[0.0,0.0]},{"fixed":true,"id":"p61","pos":[20.0,49.635]},{"fixed":true,"id":"p62","pos":[0.8649110640673534,49.635]},{"fixed":true,"id":"p63","pos":[0.8649110640673566,48.43499999999996]},{"fixed":true,"id":"p64","pos":[0.8649110640673541,49.63499999999999]},{"fixed":true,"id":"p65","pos":[-0.27350889359327957,48.814473319220205]},{"fixed":true,"id":"p66","pos":[-0.27350889356164554,48.81447331931507]},{"fixed":true,"id":"p67","pos":[-0.9191779900903158,46.877466029729064]},{"fixed":true,"id":"p68","pos":[-0.9191779900270658,46.8774660299188]},{"fixed":true,"id":"p69","pos":[-1.2302494707893317,45.944251587631996]},{"fixed":true,"id":"p70","pos":[13.000000000000012,41.2008350974743]},{"fixed":true,"id":"p71","pos":[-1.2302494707577143,45.94425158772687]},{"fixed":true,"id":"p72","pos":[-1.389055351562794,45.43817932347982]},{"fixed":true,"id":"p73","pos":[13.000000000000012,41.2008350974743]},{"fixed":true,"id":"p74","pos":[-1.389055351562794,45.43817932347982]},{"fixed":true,"id":"p75","pos":[-2.000000000000007,41.2008350974743]},{"fixed":true,"id":"p76","pos":[-1.999999999999997,41.2008350975743]},{"fixed":true,"id":"p77","pos":[-1.9999999999999971,36.98536826938076]},{"fixed":true,"id":"p78","pos":[-2.0,36.985368269480745]},{"fixed":true,"id":"p79","pos":[-2.0,-40.07624075470068]},{"fixed":true,"id":"p80","pos":[-2.0,-40.076240754600676]},{"fixed":true,"id":"p81","pos":[-2.0,-42.23568054842636]},{"fixed":true,"id":"p82","pos":[-2.0,-42.23568054822638]},{"fixed":true,"id":"p83","pos":[-2.0,-43.44026680789795]},{"fixed":true,"id":"p84","pos":[-1.938419957692239,-43.81974012692328]},{"fixed":true,"id":"p85","pos":[-0.8203622956864096,-47.173913112940774]},{"fixed":true,"id":"p86","pos":[-0.8000000000000522,-43.44026680779795]},{"fixed":true,"id":"p87","pos":[-2.0,-43.44026680779795]},{"fixed":true,"id":"p88","pos":[-1.9384199576606145,-43.81974012701815]},{"fixed":true,"id":"p89","pos":[-0.8203622957496532,-47.17391311275103]},{"fixed":true,"id":"p90","pos":[-0.2735088935616421,-48.81447331931508]},{"fixed":true,"id":"p91","pos":[0.8649110640673158,-48.43500000000005]},{"fixed":true,"id":"p92","pos":[-0.2735088935932589,-48.8144733192202]},{"fixed":true,"id":"p93","pos":[0.8649110640673481,-49.63499999999999]},{"fixed":true,"id":"p94","pos":[20.0,-49.635]},{"fixed":true,"id":"p95","pos":[0.8649110640673499,-49.635]},{"fixed":true,"id":"p96","pos":[-0.7999999999000001,-40.07624075470068]},{"fixed":true,"id":"p97","pos":[-2.0000000000999996,-40.07624075470068]},{"fixed":true,"id":"p98","pos":[20.0,-40.07624075470068]},{"fixed":true,"id":"p99","pos":[-0.8000000000000007,-40.07624075470068]},{"fixed":true,"id":"p100","pos":[5.3541621,49.635]},{"fixed":true,"id":"l61.end","pos":[5.354162100001063,17.59423946031627]},{"fixed":true,"id":"l62.end","pos":[12.27123059999128,10.859000000001036]},{"fixed":true,"id":"p101","pos":[12.271230599992508,-49.635]},{"fixed":true,"id":"p102","pos":[2.999999999994564,-39.07624075470068]},{"fixed":true,"id":"p103","pos":[10.999999999993788,-39.07624075470068]},{"fixed":true,"id":"p104","pos":[10.99999999999484,-19.076240754700677]},{"fixed":true,"id":"p105","pos":[2.999999999994289,-19.076240754700677]},{"fixed":true,"id":"p106","pos":[6.999999999997351,-29.076240754700677]},{"fixed":true,"id":"p107","pos":[2.99999999999455,-38.07624075470068]},{"fixed":true,"id":"p108","pos":[3.999999999994564,-39.07624075470068]},{"fixed":true,"id":"p109","pos":[9.999999999993788,-39.07624075470068]},{"fixed":true,"id":"p110","pos":[10.999999999993841,-38.07624075470068]},{"fixed":true,"id":"p111","pos":[10.999999999994786,-20.076240754700677]},{"fixed":true,"id":"p112","pos":[9.99999999999484,-19.076240754700677]},{"fixed":true,"id":"p113","pos":[2.999999999994303,-20.076240754700677]},{"fixed":true,"id":"p114","pos":[3.999999999994289,-19.076240754700677]},{"fixed":true,"id":"p115","pos":[3.999999999994564,-14.076240754700677]},{"fixed":true,"id":"p116","pos":[9.999999999993788,-14.076240754700677]},{"fixed":true,"id":"p117","pos":[10.999999999993841,-13.076240754700677]},{"fixed":true,"id":"p118","pos":[10.999999999994786,4.923759245299323]},{"fixed":true,"id":"p119","pos":[9.99999999999484,5.923759245299323]},{"fixed":true,"id":"p120","pos":[3.999999999994289,5.923759245299323]},{"fixed":true,"id":"p121","pos":[2.999999999994303,4.923759245299323]},{"fixed":true,"id":"p122","pos":[2.99999999999455,-13.076240754700677]}]},"suppressed":false,"type":"sketch"},{"extent":{"convention":"total_distance","direction":"symmetric","distance":"50"},"id":17,"name":"Extrude2","operation":"intersect","param_names":["d30"],"profiles":{"type":"points","points":[[0.0,0.0],[5.0,-45.0]]},"sketch":10,"suppressed":false,"type":"extrude"}],"format":"solidcraft/75","name":"esp32cylos_shell_issue","next_component_color_index":0,"next_id":18,"params":[{"expr":"99.27","model":true,"name":"d1","unit":"mm"},{"expr":"47.53","model":true,"name":"d2","unit":"mm"},{"expr":"70.27","model":true,"name":"d5","unit":"mm"},{"expr":"39.53","model":true,"name":"d6","unit":"mm"},{"expr":"14","model":true,"name":"d7","unit":"mm"},{"expr":"4","model":true,"name":"d8","unit":"mm"},{"expr":"7.3541621 mm","model":true,"name":"d22","unit":"mm"},{"expr":"9.6544957 mm","model":true,"name":"d23","unit":"mm"},{"expr":"60.494 mm","model":true,"name":"d24","unit":"mm"},{"expr":"20","model":true,"name":"d25","unit":"mm"},{"expr":"8","model":true,"name":"d26","unit":"mm"},{"expr":"1","model":true,"name":"d27","unit":"mm"},{"expr":"9","model":true,"name":"d28","unit":"mm"},{"expr":"1.2712306 mm","model":true,"name":"d29","unit":"mm"},{"expr":"1 mm","model":true,"name":"chamfer_distance","unit":"mm"},{"expr":"1 mm","model":true,"name":"chamfer_distance_2","unit":"mm"},{"expr":"1 mm","model":true,"name":"chamfer_distance_3","unit":"mm"},{"expr":"1 mm","model":true,"name":"chamfer_distance_4","unit":"mm"}],"reserved_body_names":["Body1"],"units":"mm"}"###;
    const SHELL: &str = r###"{"body":"Body1","direction":"both","faces":[[9.514526482711915,5.354162100000167,41.18058347523012],[21.328976479401092,8.175296344072422,14.847264396596293],[-21.883972317249743,10.460022489363041,12.622596867310278],[-20.929895907085324,2.999999999994543,-6.707087580383899],[-21.706671537862462,3.328181093512569,5.251940338817562],[-21.505971930298415,4.9300210918168546,5.923759245299308],[-20.666316778814377,10.999999999994145,-5.822883679457867],[-20.13711966717983,10.025287733122468,5.898471512171696],[-21.047761694962162,10.51934999895991,-13.556890755734628],[-21.234712088324557,8.541385521083214,-14.076240754700706],[-22.133148416918175,3.4700450187606577,-13.546285773466764],[-21.212300745273154,10.999999999994031,-33.457326668170026],[-18.625185060074728,2.999999999994543,-36.66761404228572],[-19.096393117145595,3.4445814835501665,-38.52082223825627],[-7.689578838191153,6.758527205776318,-39.076240754700734],[11.44399913823068,10.374476474942526,-38.701764279751984],[22.39812181534387,10.57788151055155,-19.65412226525737],[23.083247875547272,7.989075394443489,-19.076240754700677],[22.04823649066725,3.1532883674171615,-19.922952387277746],[21.13631667575123,2.9999999999944578,-3.12686996226455],[20.66161046558804,3.527028109672642,5.450787354977706],[21.32039892592175,5.070646654201909,5.923759245299294],[22.885785334431375,10.999999999994202,-6.758028124165552],[23.300027874491008,10.224862176939723,5.698897068354386],[21.64325718485901,10.570771079897952,-13.505469674796508],[22.808759893134038,7.840560495548743,-14.076240754700663],[23.120882334615033,3.506609550809401,-13.582850305515514],[-19.765000000000043,-0.31287968389256093,-13.258060031943153],[19.764999999999986,-0.3925816279191281,-7.687101866415837],[-18.13127295047363,-0.2893553682997094,35.63499999999999],[-22.54958022037431,4.886239291500715,-19.076240754700663],[-23.101837056335,3.249736737238038,-19.826504017456926],[-20.585577567506363,10.587771835436797,-19.66401259014269],[5.792224177909105,0.1604469482222015,-34.63499999999999],[2.710063102861369,11.75651036435238,-34.63499999999999],[-12.868945280366518,12.27123059999235,-39.84166080030603]],"tangent_chain":true,"thickness":"1.2"}"###;
    let doc = solidcraft_doc::format::read(DESIGN).unwrap();
    let mut s = Session::new(doc);
    sound(&s);
    run(&mut s, "solid.shell", serde_json::from_str(SHELL).unwrap());
    sound(&s);
}
