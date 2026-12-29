//! A flat face moved beside a round (a part of a cylinder or cone): the round is made longer or
//! shorter and stays the cylinder or cone it was. Moved outward, it came out as a spline
//! surface. Every volume is by hand, or that of the same part built at its new size.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)] // test failures name the part and operation

mod common;

use std::f64::consts::PI;

use solidcore_ops::affine::rotation;
use solidcore_ops::boolean::boolean;
use solidcore_ops::{
    blend, blend_with, make_box, make_cone, make_cylinder, offset_faces, Blend, BlendOptions, Body,
    BooleanOp, CheckLevel, Corners, EdgeOverflow, Error,
};
use solidcore_record::brep::Surface;

/// `body` with its flat face at `at` moved `d` along its normal, checked.
fn moved(body: &Body, at: [f64; 3], d: f64) -> Body {
    let b = body.copy().unwrap();
    let order = b.to_record().unwrap().1;
    let f = b.face_at(&order, at, 1e-3).unwrap().expect("a face there");
    offset_faces(&b, &order, &[f], d).unwrap();
    let report = b.check(CheckLevel::All).unwrap();
    assert!(report.is_valid(), "{}", report.text);
    b
}

/// The radii of the cylinders and the number of cones among `b`'s faces, and how many faces it
/// has.
fn rounds(b: &Body) -> (Vec<f64>, usize, usize) {
    let faces = b.to_record().unwrap().0.faces;
    let radii = faces.iter().filter_map(|f| match f.surface {
        Surface::Cylinder { radius, .. } => Some(radius),
        _ => None,
    });
    let cones = faces
        .iter()
        .filter(|f| matches!(f.surface, Surface::Cone { .. }))
        .count();
    (radii.collect(), cones, faces.len())
}

/// A 30 high block whose upright edge is a quarter of a cylinder of radius 5: the section is
/// 40 x 20 less the corner's `25 (1 - PI / 4)`. Its top and its far side are moved both ways.
#[test]
fn a_quarter_round_stays_a_cylinder_when_the_face_at_its_end_moves() {
    let corner = make_box([0.0; 3], [5.0, 5.0, 30.0]).unwrap();
    let round = make_cylinder([5.0, 5.0, 0.0], 5.0, 30.0).unwrap();
    let gone = boolean(corner, round, BooleanOp::Subtract)
        .unwrap()
        .unwrap();
    let block = make_box([0.0; 3], [40.0, 20.0, 30.0]).unwrap();
    let b = boolean(block, gone, BooleanOp::Subtract).unwrap().unwrap();
    let cut = 25.0 * (1.0 - PI / 4.0);
    assert_eq!(rounds(&b), (vec![5.0], 0, 7));
    for d in [-5.0, -1.0, -0.1, 0.1, 1.0, 5.0, 40.0] {
        let up = moved(&b, [20.0, 10.0, 30.0], d);
        let want = (800.0 - cut) * (30.0 + d);
        let got = up.volume(1e-10).unwrap();
        assert!((got - want).abs() < 1e-8 * want, "{d}: {got}, not {want}");
        assert_eq!(rounds(&up), (vec![5.0], 0, 7), "{d}");
        // and moved back again, from the body the move made
        let back = moved(&up, [20.0, 10.0, 30.0 + d], -d);
        assert_eq!(rounds(&back), (vec![5.0], 0, 7), "{d} and back");
    }
}

/// solidcraft#40020: a cone, radius 5 to 2.5 over a height of 120, cut by the plane x = 1.5, its
/// curved top edge rounded at 0.25, and its wall moved 0.1 out. The round follows: the part is the
/// one built from the cone whose radii are larger by `0.1 sqrt(1 + (2.5 / 120)^2)`, what 0.1 along
/// the wall's normal is square to the axis, cut and rounded the same way. The cone's seam is
/// turned round the axis, on the wall and off it.
#[test]
#[allow(clippy::disallowed_methods)] // the test's closed form, not ops computing geometry
fn the_wall_of_a_cut_cone_moves_out_with_the_round_on_its_top_edge() {
    let grown = 0.1 * (1.0_f64 + (2.5_f64 / 120.0).powi(2)).sqrt();
    let part = |more: f64, turn: f64| {
        let cone = make_cone([0.0; 3], 5.0 + more, 2.5 + more, 120.0).unwrap();
        cone.transform(&rotation([0.0; 3], [0.0, 0.0, 1.0], turn).unwrap())
            .unwrap();
        let side = make_box([1.5, -50.0, -5.0], [50.0, 100.0, 130.0]).unwrap();
        let cut = boolean(cone, side, BooleanOp::Subtract).unwrap().unwrap();
        let top = common::edge_at(&cut, [0.0, -2.5 - more, 120.0]);
        blend(&cut, Blend::Round, &[top], &[0.25], &[], Corners::Filled).unwrap();
        cut
    };
    let want = part(grown, 0.0).volume(1e-10).unwrap();
    for turn in [0.0, PI / 4.0, PI / 2.0, PI] {
        let out = moved(&part(0.0, turn), [0.0, -3.75, 60.0], 0.1);
        let got = out.volume(1e-10).unwrap();
        assert!(
            (got - want).abs() < 1e-8 * want,
            "{turn}: {got}, not {want}"
        );
    }
}

/// Half a cone, radius 10 at z = 0 to 6 at z = 20, and its flat ends moved: the cone runs on at
/// its own slope of 1 in 5, `PI h / 6 (r0^2 + r0 r1 + r1^2)`.
#[test]
fn half_a_cone_stays_a_cone_when_an_end_moves() {
    let whole = make_cone([0.0; 3], 10.0, 6.0, 20.0).unwrap();
    let half = make_box([0.0, -20.0, -1.0], [20.0, 40.0, 30.0]).unwrap();
    let b = boolean(whole, half, BooleanOp::Subtract).unwrap().unwrap();
    let volume = |h: f64, r0: f64, r1: f64| PI * h / 6.0 * (r0 * r0 + r0 * r1 + r1 * r1);
    for d in [-2.0, 1.0, 5.0] {
        for (at, want) in [
            ([-3.0, 0.0, 20.0], volume(20.0 + d, 10.0, 6.0 - 0.2 * d)),
            ([-3.0, 0.0, 0.0], volume(20.0 + d, 10.0 + 0.2 * d, 6.0)),
        ] {
            let m = moved(&b, at, d);
            let got = m.volume(1e-10).unwrap();
            assert!(
                (got - want).abs() < 1e-8 * want,
                "{d} at {at:?}: {got}, not {want}"
            );
            assert_eq!(rounds(&m).1, 1, "{d} at {at:?}");
        }
    }
}

/// The issue's block, drilled before its top round and its bottom Roll Past round.
fn rolled_block(size: [f64; 3], hole: Option<f64>, radii: [f64; 2]) -> solidcore_ops::Result<Body> {
    let [length, width, height] = size;
    let mut body = make_box([0.0; 3], size)?;
    if let Some(radius) = hole {
        let drill = make_cylinder([length * 0.5, width * 0.5, -1.0], radius, 80.0)?;
        body = boolean(body, drill, BooleanOp::Subtract)?.ok_or(Error::Argument)?;
    }
    for (at, radius, overflow) in [
        (
            [length * 0.31, width, height],
            radii[0],
            EdgeOverflow::KeepEdges,
        ),
        ([0.0, width * 0.31, 0.0], radii[1], EdgeOverflow::RollPast),
    ] {
        let edges = solidcore_ops::pick::edges(&body, &[at], 1e-6)?.map_err(|_| Error::Argument)?;
        blend_with(
            &body,
            Blend::Round,
            &edges,
            &[radius],
            &[],
            Corners::Filled,
            BlendOptions {
                edge_overflow: overflow,
                ..BlendOptions::default()
            },
        )?;
    }
    Ok(body)
}

fn move_top(body: &Body, at: [f64; 3], distance: f64) -> solidcore_ops::Result<()> {
    let order = body.to_record()?.1;
    let face = body.face_at(&order, at, 1e-6)?.ok_or(Error::Argument)?;
    // The application's contract; the caller checks the resulting body itself.
    solidcore_ops::offset::offset_faces_with(
        body,
        &order,
        &[face],
        distance,
        solidcore_ops::Contract::Closed,
    )
    .map(|_| ())
}

/// solidcraft#40606: two downward moves beside a large Roll Past round must agree with one
/// move and with building at the final height. By hand, A ends at 18.05 - 2.636 - 4.233 =
/// 11.181, B at 17.29 - 0.92 - 0.689 = 15.681. The bottom round is the cylinder
/// `(x - R)^2 + (z - R)^2 = R^2`, so the exact least x is `R - sqrt(2 R h - h^2)`;
/// the other bounds are `(y_min, z_min) = (0, 0)`, `(x_max, y_max, z_max) = (L, W, h)`.
/// These sizes are independent of the volume comparison. The reported volumes (rounded to
/// four decimals, not exact oracles) are checked too. Both parts also run without their hole
/// and with the axes cycled `(x, y, z) -> (z, x, y)`, so the moved face is normal to x.
#[test]
#[allow(clippy::disallowed_methods)] // closed form, not ops geometry
fn a_second_top_move_beside_a_large_roll_past_round_keeps_the_final_size() {
    common::all_fixes();
    let parts = [
        (
            "A",
            [39.76, 15.89, 18.05],
            1.87,
            [6.851, 20.816],
            [-2.636, -4.233],
            5214.7593,
        ),
        (
            "B",
            [38.33, 35.63, 17.29],
            4.84,
            [10.88, 20.918],
            [-0.92, -0.689],
            16038.3362,
        ),
    ];
    for (name, [length, width, height], hole, radii, [first, second], reported) in parts {
        let final_height = height + first + second;
        for drilled in [true, false] {
            let label = format!("{name}, hole={drilled}");
            let bore = drilled.then_some(hole);
            let initial = rolled_block([length, width, height], bore, radii)
                .unwrap_or_else(|e| panic!("{label}: initial part: {e:?}"));
            let reference = rolled_block([length, width, final_height], bore, radii)
                .unwrap_or_else(|e| panic!("{label}: final-height part: {e:?}"));
            let want = reference
                .volume(1e-10)
                .unwrap_or_else(|e| panic!("{label}: reference volume: {e:?}"));
            if drilled {
                assert!(
                    (want - reported).abs() < 1e-4,
                    "{label}: {want} vs report {reported}"
                );
            }
            let radius = radii[1];
            let left = radius - (2.0 * radius * final_height - final_height * final_height).sqrt();
            for turned in [false, true] {
                let label = format!("{label}, turned={turned}");
                let point = |[x, y, z]: [f64; 3]| if turned { [z, x, y] } else { [x, y, z] };
                let twice = initial
                    .copy()
                    .unwrap_or_else(|e| panic!("{label}: copy: {e:?}"));
                let once = initial
                    .copy()
                    .unwrap_or_else(|e| panic!("{label}: copy: {e:?}"));
                if turned {
                    let cycle = [
                        [0.0, 1.0, 0.0, 0.0],
                        [0.0, 0.0, 1.0, 0.0],
                        [1.0, 0.0, 0.0, 0.0],
                        [0.0, 0.0, 0.0, 1.0],
                    ];
                    for body in [&twice, &once] {
                        body.transform(&cycle)
                            .unwrap_or_else(|e| panic!("{label}: turn: {e:?}"));
                    }
                }
                let at = |h: f64| point([length * 0.36, width * 0.5, h]);
                move_top(&twice, at(height), first)
                    .unwrap_or_else(|e| panic!("{label}: first move: {e:?}"));
                let report = twice
                    .check(CheckLevel::All)
                    .unwrap_or_else(|e| panic!("{label}: first move check: {e:?}"));
                assert!(report.is_valid(), "{label}: first move: {}", report.text);
                let (_, hi) = twice
                    .bounds()
                    .unwrap_or_else(|e| panic!("{label}: first move bounds: {e:?}"));
                let top = if turned { hi[0] } else { hi[2] };
                assert!(
                    (top - height - first).abs() < 1e-6,
                    "{label}: first move top {top}"
                );
                move_top(&twice, at(height + first), second)
                    .unwrap_or_else(|e| panic!("{label}: second move: {e:?}"));
                // The neighbouring path reported to build already: one move by the total.
                move_top(&once, at(height), first + second)
                    .unwrap_or_else(|e| panic!("{label}: single move: {e:?}"));
                for (route, body) in [("twice", twice), ("once", once)] {
                    let report = body
                        .check(CheckLevel::All)
                        .unwrap_or_else(|e| panic!("{label}, {route}: check: {e:?}"));
                    assert!(report.is_valid(), "{label}, {route}: {}", report.text);
                    let volume = body
                        .volume(1e-10)
                        .unwrap_or_else(|e| panic!("{label}, {route}: volume: {e:?}"));
                    assert!(
                        (volume - want).abs() < 1e-8 * want,
                        "{label}, {route}: {volume} vs {want}"
                    );
                    let (lo, hi) = body
                        .bounds()
                        .unwrap_or_else(|e| panic!("{label}, {route}: bounds: {e:?}"));
                    let bounds = lo.into_iter().chain(hi);
                    let expected = point([left, 0.0, 0.0])
                        .into_iter()
                        .chain(point([length, width, final_height]));
                    for (got, expected) in bounds.zip(expected) {
                        assert!(
                            (got - expected).abs() < 1e-6,
                            "{label}, {route}: bound {got} vs {expected}"
                        );
                    }
                }
            }
        }
    }
}
