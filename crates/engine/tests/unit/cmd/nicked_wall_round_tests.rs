//! Rounds at the foot of a wall: beside a hole that nicks the wall and so parts the foot in two, and
//! round a rounded corner beside a floor narrower than the round.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use cad_geom::det::DetMath;
use serde_json::{Value, json};

use crate::Session;

fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
    s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

/// The volume of the one body, which is valid.
fn volume(s: &mut Session) -> f64 {
    let check = solidcraft_kernel::validity(&s.world_state().unwrap().body("P").unwrap().body);
    assert!(check.ok(), "{check:?}");
    let m = run(s, "inspect.measure", json!({}));
    assert_eq!(m["body_count"], 1);
    m["total"]["volume_mm3"].as_f64().unwrap()
}

/// #40654: a floor 5.1 thick with a wall on it, 45.8 long, and a hole of radius 5 through both, 4.9
/// from the wall. The round of 6 on the wall's foot builds as in 0.72.0; it was refused with
/// "SMLib's result is not a closed solid". With the round made before the hole the part is the same.
///
/// By hand: the floor and the wall are (60.7 x 5.1 + 21.9 x 21.7) x 45.8 = 35943.84. The hole takes
/// 25 pi x 5.1 of the floor and, 21.7 high, (25 acos 0.98 - 4.9 sqrt(25 - 4.9^2)) of the wall. The
/// round adds (1 - pi / 4) 36 x 45.8 less what the hole takes of it, the integral over `u` from 0 to 6
/// of (6 - sqrt(36 - (6 - u)^2)) 2 sqrt(25 - (u - 4.9)^2), `u` the distance from the wall: 305.36395.
#[test]
fn the_foot_of_a_wall_beside_a_hole_that_nicks_it_is_rounded() {
    let hole = json!({"base": [-4.9, -24.89, -6.1], "axis": [0, 0, 1], "radius": 5, "height": 28.8, "operation": "cut", "targets": ["P"]});
    let nick = 25.0 * 0.98_f64.det_acos() - 4.9 * (25.0_f64 - 4.9 * 4.9).sqrt();
    let sharp = 35943.84 - 25.0 * std::f64::consts::PI * 5.1 - 21.7 * nick;
    for hole_first in [true, false] {
        let mut s = crate::session();
        run(&mut s, "sketch.create", json!({"plane": {"origin": [0, 0, 0], "x_dir": [1, 0, 0], "y_dir": [0, 0, 1]}, "name": "S"}));
        let section = json!([[-38.8, -5.1], [21.9, -5.1], [21.9, 21.7], [0, 21.7], [0, 0], [-38.8, 0]]);
        run(&mut s, "sketch.line", json!({"points": section, "closed": true}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "solid.extrude", json!({"sketch": "S", "distance": 45.8, "operation": "new", "body_name": "P"}));
        if hole_first {
            run(&mut s, "solid.cylinder", hole.clone());
            let v = volume(&mut s);
            assert!((v - sharp).abs() < 1e-3, "{v} without the round, not {sharp}");
            let foot = json!([[0, -11.9475, 0], [0, -35.8425, 0]]);
            run(&mut s, "solid.fillet", json!({"edges": foot, "radius": 6, "tangent_chain": false}));
        } else {
            run(&mut s, "solid.fillet", json!({"edges": [[0, -11.9475, 0]], "radius": 6, "tangent_chain": false}));
            run(&mut s, "solid.cylinder", hole.clone());
        }
        let added = volume(&mut s) - sharp;
        assert!((added - 305.36395).abs() < 1e-3, "hole first {hole_first}: the round adds {added}");
    }
}

/// #22150: a tower 30 x 30 x 20 on a plate 10 thick that reaches 4 past two of its walls, the
/// tower's corner between them rounded 2 and the plate's 6, so the floor is 4 wide all along. The
/// round of the tower's foot, one tangent chain, is refused no longer a little past the floor's
/// width: the ball hangs on the plate's rim, as it did from 4.84 on.
///
/// By hand for a round `R`: the ball's centre is `R` from the wall and `s = sqrt(R^2 - (R - 4)^2)`
/// up. The section's area is `A = 4 s - (pi R^2 / 4 - (R - 4) s / 2 - R^2 asin((R - 4) / R) / 2)`, on
/// 28 of each wall; round the corner a quarter turn of it adds `pi / 2 ((2 + R) A - s^3 / 6)`. The
/// plate is `(34^2 - 36 (1 - pi / 4)) 10` and the tower `(30^2 - 4 (1 - pi / 4)) 20`.
#[test]
fn a_tower_s_foot_is_rounded_wider_than_the_floor_round_its_corner() {
    for (radius, expected) in [(4.2, 29_693.830_9), (4.5, 29_722.201_2), (5.0, 29_764.909_8)] {
        let mut s = crate::session();
        for (name, z, side, height, corner) in [("Plate", -10, 34, 10, 6), ("Tower", 0, 30, 20, 2)] {
            run(&mut s, "sketch.create", json!({"plane": {"origin": [0, 0, z], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": name}));
            run(&mut s, "sketch.line", json!({"points": [[0, 0], [side, 0], [side, side], [0, side]], "closed": true}));
            run(&mut s, "sketch.finish", json!({}));
            let extrude = if name == "Plate" {
                json!({"sketch": name, "distance": height, "operation": "new", "body_name": "P"})
            } else {
                json!({"sketch": name, "distance": height, "operation": "join", "targets": ["P"]})
            };
            run(&mut s, "solid.extrude", extrude);
            let upright = json!([[side, side, z + height / 2]]);
            run(&mut s, "solid.fillet", json!({"edges": upright, "radius": corner, "tangent_chain": false}));
        }
        run(&mut s, "solid.fillet", json!({"edges": [[30, 15, 0]], "radius": radius, "tangent_chain": true}));
        let v = volume(&mut s);
        assert!((v - expected).abs() < 1e-3, "a round of {radius}: {v}, by hand {expected}");
    }
}
