use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};
use solidcraft_geom::prelude::*;

use crate::*;

/// Robustness seed 57's part: a block with an arc side, a ball cut from the edge of its back
/// face, just touching its bottom face.
fn block_with_ball_cut() -> Body {
    let p = Vec2::new;
    let line = |a: Vec2, b: Vec2| Seg2::Line { a, b };
    let (c, r) = (p(24.0625, 11.25), 26.5625);
    let start = (p(0.0, 22.5) - c).angle();
    let sweep = ((p(0.0, 0.0) - c).angle() - start).rem_euclid(std::f64::consts::TAU);
    let segs = vec![
        line(p(0.0, 0.0), p(47.5, 0.0)),
        line(p(47.5, 0.0), p(47.5, 22.5)),
        line(p(47.5, 22.5), p(27.5, 22.5)),
        line(p(27.5, 22.5), p(27.5, 12.5)),
        line(p(27.5, 12.5), p(15.0, 12.5)),
        line(p(15.0, 12.5), p(15.0, 22.5)),
        line(p(15.0, 22.5), p(0.0, 22.5)),
        Seg2::Arc { center: c, radius: r, start, sweep },
    ];
    let block = crate::extrude(&Plane::XY, &[Region2 { outer: Loop2 { segs }, holes: vec![] }], 0.0, 17.5).unwrap().remove(0);
    let ball = crate::sphere(Vec3::new(2.5, 22.5, 5.0), 5.0).unwrap();
    boolean(&block, &ball, BoolOp::Cut).unwrap().unwrap()
}

/// The ball's rim on the back face dips to 0.04 mm above the bottom: a 0.5 mm chamfer of it
/// would run off the back face, and what was built grew the part (by 0.65 mm³, more with other
/// edge orders). On a convex edge a chamfer takes material away, so it is refused, as too large
/// (SMLib's NO_ROOM).
#[test]
fn a_chamfer_that_would_grow_the_part_on_a_convex_edge_is_refused() {
    let body = block_with_ball_cut();
    let rim = Vec3::new(3.1526309873924174, 22.5, 0.04277569594852188);
    let e = chamfer(&body, &[rim], 0.5).expect_err("refused");
    assert!(matches!(e, KernelError::TooLarge(_)), "{e}");
}

/// Curved convex edges that a chamfer does take material from still build: a hole's rim in a
/// plate.
#[test]
fn a_chamfer_of_a_hole_rim_still_builds() {
    let plate = crate::box_solid(Vec3::new(0.0, 0.0, 0.0), Vec3::new(40.0, 30.0, 10.0)).unwrap();
    let hole = crate::cylinder(Vec3::new(20.0, 15.0, -1.0), Vec3::Z, 5.0, 12.0).unwrap();
    let body = boolean(&plate, &hole, BoolOp::Cut).unwrap().unwrap();
    let v0 = crate::measure(&body).unwrap().volume;
    let out = chamfer(&body, &[Vec3::new(25.0, 15.0, 10.0)], 1.0).unwrap();
    assert!(out.validity().is_empty(), "{:?}", out.validity());
    // A ring of a 1 mm chamfer round a 5 mm hole: (1/2)·2π·(5 + 1/3).
    let taken = v0 - crate::measure(&out).unwrap().volume;
    let want = std::f64::consts::PI * (5.0 + 1.0 / 3.0);
    assert!((taken - want).abs() < 0.02 * want, "{taken} vs {want}");
}

/// Diagnostic construction for #15509: two perpendicular 3 mm walls, with the
/// inner end edges chamfered before rounding the longitudinal re-entrant edge.
/// The wall lengths are construction parameters, not measurements of an attachment.
#[test]
fn inner_fillet_of_perpendicular_walls_with_chamfered_end() {
    let floor = box_solid(Vec3::ZERO, Vec3::new(30.0, 100.0, 3.0)).unwrap();
    let wall = box_solid(Vec3::ZERO, Vec3::new(3.0, 100.0, 30.0)).unwrap();
    let joined = boolean(&floor, &wall, BoolOp::Union).unwrap().unwrap();
    assert!(joined.validity().is_empty(), "{:?}", joined.validity());
    let body = chamfer(&joined, &[Vec3::new(16.5, 100.0, 3.0), Vec3::new(3.0, 100.0, 16.5)], 0.5).expect("chamfer the two inner end edges");
    assert!(body.validity().is_empty(), "{:?}", body.validity());
    let before = measure(&body).unwrap().volume;
    for radius in [0.2, 0.5, 1.0] {
        let result = fillet(&body, &[Vec3::new(3.0, 50.0, 3.0)], radius).unwrap_or_else(|error| panic!("inner fillet, radius {radius}: {error}"));
        assert!(result.validity().is_empty(), "radius {radius}: {:?}", result.validity());
        // A re-entrant round fills the corner between the walls.
        assert!(measure(&result).unwrap().volume > before, "radius {radius}");
    }
}

/// Independent corner construction: a third wall caps the inner edge, while
/// exterior rounds meet at the opposite trihedral vertex.
#[test]
fn inner_fillet_of_three_walls_with_exterior_rounds() {
    let floor = box_solid(Vec3::ZERO, Vec3::new(30.0, 100.0, 3.0)).unwrap();
    let wall = box_solid(Vec3::ZERO, Vec3::new(3.0, 100.0, 30.0)).unwrap();
    let cap = box_solid(Vec3::ZERO, Vec3::new(30.0, 3.0, 30.0)).unwrap();
    let joined = boolean(&floor, &wall, BoolOp::Union).unwrap().unwrap();
    let joined = boolean(&joined, &cap, BoolOp::Union).unwrap().unwrap();
    let body = fillet(&joined, &[Vec3::new(0.0, 50.0, 0.0), Vec3::new(15.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 15.0)], 2.0)
        .expect("round exterior trihedral corner");
    assert!(body.validity().is_empty(), "{:?}", body.validity());
    let before = measure(&body).unwrap().volume;
    for radius in [0.2, 0.5, 1.0] {
        let result = fillet(&body, &[Vec3::new(3.0, 50.0, 3.0)], radius).unwrap_or_else(|error| panic!("inner fillet, radius {radius}: {error}"));
        assert!(result.validity().is_empty(), "radius {radius}: {:?}", result.validity());
        // The concave quarter circle adds its bounding square minus a quarter
        // disc, swept from the cap at y=3 to the open end at y=100.
        let added = 97.0 * radius * radius * (1.0 - std::f64::consts::FRAC_PI_4);
        let actual = measure(&result).unwrap().volume - before;
        assert!((actual - added).abs() < 1e-4, "radius {radius}: {actual} vs {added}");
    }
}
