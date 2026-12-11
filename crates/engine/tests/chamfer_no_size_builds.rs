//! solidcore#3328: a chamfer refused as too large whose search for a smaller size builds
//! nothing, the smallest size failing in SMLib, was still refused as "larger than the faces
//! beside its edges allow", which sends users after smaller sizes that fail too.
//!
//! The part: a 20 mm cube with r 2 rounds on two top edges meeting at a corner, and a chamfer on
//! the upright edge below that corner, ending in the rounds' corner patch.
use serde_json::{Value, json};
use solidcraft_engine::Session;

fn run(s: &mut Session, id: &str, p: Value) {
    if let Err(e) = s.execute(id, &p) {
        panic!("{id} {p}: {e}");
    }
}

fn cube_with_a_rounded_corner() -> Session {
    let mut s = crate::session();
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 20, "corner": [0, 0, 0], "operation": "new", "body_name": "B"}));
    run(&mut s, "solid.fillet", json!({"edges": [[10, 0, 20], [20, 10, 20]], "radius": 2}));
    s
}

#[test]
fn a_chamfer_no_size_of_which_builds_says_why_not_too_large() {
    let mut s = cube_with_a_rounded_corner();
    let e = s.execute("solid.chamfer", &json!({"edges": [[20, 0, 10]], "distance": 4})).expect_err("built").to_string();
    assert!(!e.contains("larger than the faces"), "{e}");
    assert!(!e.contains("not supported yet"), "{e}");
    assert!(e.contains("no distance tried builds ("), "{e}");
    assert!(e.contains("(status 1001)"), "{e}");
}

/// Both chamfers remove the side face and meet at the middle of its height.
#[test]
fn shared_face_consumed_by_two_chamfers() {
    for (distance, area_removed) in [(2.0, 4.0), (3.0, 8.0)] {
        let mut s = crate::session();
        run(&mut s, "solid.box", json!({"length":40,"width":24,"height":4,"body_name":"Block"}));
        run(&mut s, "solid.chamfer", json!({"body":"Block","edges":[[20,0,0],[20,0,4]],"distance":distance}));
        let measured = s.execute("inspect.measure", &json!({})).unwrap();
        assert_eq!(measured["body_count"], 1);
        let actual = measured["total"]["volume_mm3"].as_f64().unwrap();
        let expected = 3840.0 - 40.0 * area_removed;
        assert!((actual - expected).abs() <= 1e-6 * expected, "{actual} vs {expected}");
        let state = s.model.state();
        let body = &state.body("Block").unwrap().body;
        assert!(body.validity().is_empty(), "{:?}", body.validity());
        assert_eq!(body.face_count(), 7);
    }
}
