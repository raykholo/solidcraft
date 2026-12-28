//! Corners of four faces with two inside and two outside edges by turns, where the rule of
//! tangency-labs/solidcraft#39690 refused a draft and built a pocket wrong with no message. Every
//! volume is by hand.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods // the closed form's oracle, not ops geometry
)]

use solidcore_ops::boolean::boolean;
use solidcore_ops::prism::extrude_planar_regions;
use solidcore_ops::{draft, offset_faces, Body, BooleanOp, CheckLevel};
use solidcore_record::{Loop2, Plane, Region2, Vec2, Vec3};

/// The solid over the polygon `points` of `plane`, from `start` to `end` along its normal.
fn prism(plane: &Plane, points: &[[f64; 2]], start: f64, end: f64) -> Body {
    let corners: Vec<Vec2> = points.iter().map(|p| Vec2::new(p[0], p[1])).collect();
    let region = Region2 {
        outer: Loop2::polygon(&corners),
        holes: vec![],
    };
    extrude_planar_regions(plane, &[region], start, end).unwrap()
}

/// The box over `x`, `y` and `z`.
fn block(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Body {
    let plan = [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]];
    prism(&Plane::XY, &plan, z[0], z[1])
}

fn combine(a: Body, b: Body, op: BooleanOp) -> Body {
    boolean(a, b, op).unwrap().unwrap()
}

/// `b` is sound and has the volume `want`.
fn is_right(b: &Body, want: f64) {
    let report = b.check(CheckLevel::All).unwrap();
    assert!(report.is_valid(), "{}", report.text);
    let got = b.volume(1e-10).unwrap();
    assert!((got - want).abs() < 1e-8 * want, "{got}, not {want}");
}

/// A 30 x 30 x 20 block with a step down to z = 15 over x < 7.5 and a tunnel along x under z = 15
/// for y from 7.5 to 22.5, so that the step's floor lies level with the tunnel's ceiling. The top
/// and one piece of the floor are drafted 0.4 degrees up along x about x = 0: each point rises by
/// `x tan(0.4)`, which adds the integral of x over the two faces.
#[test]
fn a_step_level_with_a_tunnel_s_ceiling_is_drafted() {
    let cut = combine(
        block([0.0, 30.0], [0.0, 30.0], [0.0, 20.0]),
        block([-5.0, 7.5], [-5.0, 35.0], [15.0, 25.0]),
        BooleanOp::Subtract,
    );
    let tunnel = block([-5.0, 35.0], [7.5, 22.5], [10.0, 15.0]);
    let b = combine(cut, tunnel, BooleanOp::Subtract);
    let start = 18_000.0 - 7.5 * 30.0 * 5.0 - 30.0 * 15.0 * 5.0;
    is_right(&b, start);

    let order = b.to_record().unwrap().1;
    let faces: Vec<usize> = [[15.0, 7.5, 20.0], [2.2, 5.3, 15.0]]
        .into_iter()
        .map(|at| b.face_at(&order, at, 1e-3).unwrap().expect("a face"))
        .collect();
    let (x, angle) = ([1.0, 0.0, 0.0], 0.4_f64.to_radians());
    draft(&b, &order, &faces, [0.0; 3], x, x, -angle).unwrap();
    let top = 30.0 * (30.0 * 30.0 - 7.5 * 7.5) / 2.0;
    let step = 7.5 * 7.5 * 7.5 / 2.0;
    is_right(&b, start + angle.tan() * (top + step));
}

/// A pocket open at the back, its front walls y = 0 (x < 20) and y = -(x - 20) / 2, its roof at
/// z = 40 and its floor rising to z = 0 at x = 20 and falling after it. The first wall is moved
/// 1.5 into the pocket's block (y = -1.5), so it meets the other at x = 23. The pocket's section
/// at x is its depth from y = 30 by its height, a square in x at most on each piece, so Simpson's
/// rule is exact.
#[test]
fn a_wall_of_a_pocket_with_a_folded_floor_moves() {
    let floor = |x: f64| (x - 20.0) * if x < 20.0 { 0.5 } else { -0.25 };
    let plan = [
        [0.0, 0.0],
        [20.0, 0.0],
        [40.0, -10.0],
        [40.0, 30.0],
        [0.0, 30.0],
    ];
    let side = [
        [-5.0, floor(-5.0)],
        [20.0, 0.0],
        [45.0, floor(45.0)],
        [45.0, 40.0],
        [-5.0, 40.0],
    ];
    let upright = Plane {
        origin: Vec3::new(0.0, 0.0, 0.0),
        x: Vec3::new(1.0, 0.0, 0.0),
        y: Vec3::new(0.0, 0.0, 1.0),
    };
    let hollow = combine(
        prism(&Plane::XY, &plan, -60.0, 100.0),
        prism(&upright, &side, -100.0, 100.0),
        BooleanOp::Intersect,
    );
    let whole = block([-10.0, 50.0], [-40.0, 30.0], [-60.0, 100.0]);
    let b = combine(whole, hollow, BooleanOp::Subtract);

    let left = |out: f64| {
        let front = |x: f64| (-out).min(-(x - 20.0) / 2.0);
        let section = |x: f64| (30.0 - front(x)) * (40.0 - floor(x));
        let ends = [0.0, 20.0, 20.0 + 2.0 * out, 40.0];
        let taken: f64 = ends
            .windows(2)
            .map(|e| {
                let middle = section((e[0] + e[1]) / 2.0);
                (e[1] - e[0]) / 6.0 * (section(e[0]) + 4.0 * middle + section(e[1]))
            })
            .sum();
        60.0 * 70.0 * 160.0 - taken
    };
    is_right(&b, left(0.0));
    let order = b.to_record().unwrap().1;
    let wall = b.face_at(&order, [10.0, 0.0, 20.0], 1e-3).unwrap();
    offset_faces(&b, &order, &[wall.expect("a wall")], -1.5).unwrap();
    is_right(&b, left(1.5));
}

/// An L-shaped bracket 54 long, its foot 40 by 5 and its plate 5 thick, the plate's top moved up,
/// and a triangle cut off its foot (tangency-labs/solidcraft#41710). The cut's wall runs from the
/// foot's front corner through the corner where the foot's top, the plate's front and the end
/// meet, so the cut's upright edge there runs on in the plane of the plate's front. Where that
/// plane's extension stopped was taken for the edge's end, and at some heights each move of the
/// bottom or the foot's top was refused.
///
/// The bottom is `54 * 5 + 54 * 35 / 2 = 1215` large, the foot's top `54 * 35 / 2 = 945` and the
/// plate's top 270. All neighbours are upright, so a move adds its area times the distance.
#[test]
fn a_bracket_cut_through_its_corner_edge_moves_its_foot() {
    let side = Plane {
        origin: Vec3::new(0.0, 0.0, 0.0),
        x: Vec3::new(0.0, 1.0, 0.0),
        y: Vec3::new(0.0, 0.0, 1.0),
    };
    for (high, up) in [
        (48.0, 5.0),
        (54.0, 5.0),
        (60.0, 0.0),
        (66.0, 7.0),
        (68.0, 7.0),
    ] {
        let section = [
            [0.0, 0.0],
            [40.0, 0.0],
            [40.0, high],
            [35.0, high],
            [35.0, 5.0],
            [0.0, 5.0],
        ];
        let bracket = prism(&side, &section, 0.0, 54.0);
        let moved = |b: &Body, at: [f64; 3], d: f64| {
            let order = b.to_record().unwrap().1;
            let face = b.face_at(&order, at, 1e-3).unwrap().expect("a face");
            offset_faces(b, &order, &[face], d)
        };
        if up > 0.0 {
            moved(&bracket, [27.0, 37.5, high], up).unwrap();
        }
        let triangle = [[0.0, 0.0], [0.0, -10.0], [54.0, -10.0], [54.0, 35.0]];
        let cut = prism(&Plane::XY, &triangle, -12.0, 5.0);
        let b = combine(bracket, cut, BooleanOp::Subtract);
        let was = 1215.0 * 5.0 + 270.0 * (high + up - 5.0);
        is_right(&b, was);
        for (at, area) in [([5.0, 37.5, 0.0], 1215.0), ([5.0, 20.0, 5.0], 945.0)] {
            for d in [-3.0, -0.06, 1.0, 12.0] {
                let b = b.copy().unwrap();
                moved(&b, at, d).unwrap_or_else(|e| panic!("{high} {up}, {at:?} by {d}: {e:?}"));
                is_right(&b, was + area * d);
            }
        }
    }
}

/// The reported L, cut to `40 + 0.25 max(c (x - 20) + s y, 0)`.
/// A quarter turn maps `(x,y,z)` to `(-y,x,z)` throughout construction and picking.
fn folded_l(c: f64, s: f64, turned: bool) -> Body {
    let turn = |[x, y]: [f64; 2]| if turned { [-y, x] } else { [x, y] };
    let plan = [
        [-40.0, 0.0],
        [20.0, 0.0],
        [20.0, -60.0],
        [80.0, -60.0],
        [80.0, 50.0],
        [-40.0, 50.0],
    ]
    .map(turn);
    let [ox, oy] = turn([20.0, 0.0]);
    let [cx, cy] = turn([c, s]);
    let upright = Plane {
        origin: Vec3::new(ox, oy, 0.0),
        x: Vec3::new(cx, cy, 0.0),
        y: Vec3::new(0.0, 0.0, 1.0),
    };
    let cutter = prism(
        &upright,
        &[
            [-150.0, 40.0],
            [0.0, 40.0],
            [150.0, 77.5],
            [150.0, 400.0],
            [-150.0, 400.0],
        ],
        -300.0,
        300.0,
    );
    combine(
        prism(&Plane::XY, &plan, 0.0, 150.0),
        cutter,
        BooleanOp::Subtract,
    )
}

fn move_folded_wall(b: &Body, at: [f64; 3], distance: f64) {
    let order = b.to_record().unwrap().1;
    let face = b.face_at(&order, at, 1e-3).unwrap().expect("inside wall");
    offset_faces(b, &order, &[face], -distance).unwrap();
}

/// With `c = s = 1/sqrt(2)`, the area is `120*50 + 60*60 = 9600`.
/// Above height 40 the ramp is a triangle of area `110^2/2 = 6050`, whose mean
/// rise is `k*110/3`, `k = 0.25/sqrt(2)`. Thus `V0 = 384000 + k*6050*110/3`.
/// Moving x = 20 to x = 20 + d removes `40*60*d` and the rise over a triangle
/// with legs d: `integral(0..d, integral(-t..0, k*(t+y) dy) dt) = k*d^3/6`.
/// Without the repair the diagonal case loses just `2400*d`, missing that tetrahedron.
///
/// The working neighbor has `c = 0, s = 1`: its rise integrates to
/// `0.25*120*50^2/2 = 37500`. The removed strip is entirely at y <= 0, so it
/// removes exactly `2400*d`. That volume must remain unchanged.
#[test]
fn an_inside_wall_moves_past_a_fold_through_its_corner() {
    let c = std::f64::consts::FRAC_1_SQRT_2;
    let k = 0.25 * c;
    for (x, y, was, extra) in [
        (c, c, 384_000.0 + k * 6050.0 * 110.0 / 3.0, k / 6.0),
        (0.0, 1.0, 421_500.0, 0.0),
    ] {
        let input = folded_l(x, y, false);
        is_right(&input, was);
        for d in [1.0_f64, 5.0, 10.0] {
            let b = input.copy().unwrap();
            move_folded_wall(&b, [20.0, -30.0, 8.0], d);
            is_right(&b, was - 2400.0 * d - extra * d.powi(3));
        }
    }
}

/// The same integral as above is invariant under a quarter turn. Moving the
/// other inside wall removes `[-40,20] x [0,d]`: its nonflat triangle has vertices
/// `(20,0), (20,d), (20-d,d)`, again area `d^2/2`, mean rise `k*d/3`.
/// Both variants must therefore remove `2400*d + k*d^3/6`. The old degree-five
/// corner cannot place the ramp's two closing edges through the new wall corner,
/// so these cases also distinguish the repair from a coordinate-specific change.
#[test]
fn a_turned_fold_and_the_other_inside_wall_keep_the_corner_rise() {
    let c = std::f64::consts::FRAC_1_SQRT_2;
    let k = 0.25 * c;
    let was = 384_000.0 + k * 6050.0 * 110.0 / 3.0;
    for (turned, at) in [(true, [30.0, 20.0, 8.0]), (false, [-10.0, 0.0, 8.0])] {
        let b = folded_l(c, c, turned);
        is_right(&b, was);
        move_folded_wall(&b, at, 5.0);
        is_right(&b, was - 12_000.0 - k * 125.0 / 6.0);
    }
}

/// Exercise the working square fold first, so a diagonal refusal cannot hide a
/// regression in that neighbor. A quarter turn preserves both volume integrals:
/// the square fold has `V0 = 40*9600 + 0.25*120*50^2/2 = 421500`, and the strip
/// loses `40*60*d`. For the diagonal, `k = 0.25/sqrt(2)` and
/// `V0 = 40*9600 + k*(110^2/2)*(110/3)`; the strip also loses
/// `integral(0..d, integral(-t..0, k*(t+y) dy) dt) = k*d^3/6`.
/// The first fan implementation refuses the diagonal: both fold ends stand away
/// from the third closing corner, which requires two boundary segments.
#[test]
fn a_turned_wall_keeps_the_square_fold_neighbor_and_the_diagonal_rise() {
    let c = std::f64::consts::FRAC_1_SQRT_2;
    let k = 0.25 * c;
    for (x, y, was, extra) in [
        (0.0, 1.0, 421_500.0, 0.0),
        (c, c, 384_000.0 + k * 6050.0 * 110.0 / 3.0, k / 6.0),
    ] {
        let input = folded_l(x, y, true);
        is_right(&input, was);
        for d in [2.0_f64, 7.0] {
            let b = input.copy().unwrap();
            move_folded_wall(&b, [30.0, 20.0, 8.0], d);
            is_right(&b, was - 2400.0 * d - extra * d.powi(3));
        }
    }
}

/// The folded pocket above, optionally turned by `(x,y,z) -> (-y,x,z)`.
/// Construction, including the containing block, uses the same turned frames.
fn folded_pocket(turned: bool) -> Body {
    let along = if turned {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let across = if turned {
        Vec3::new(-1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let base = Plane {
        origin: Vec3::new(0.0, 0.0, 0.0),
        x: along,
        y: across,
    };
    let upright = Plane {
        origin: Vec3::new(0.0, 0.0, 0.0),
        x: along,
        y: Vec3::new(0.0, 0.0, 1.0),
    };
    let plan = [
        [0.0, 0.0],
        [20.0, 0.0],
        [40.0, -10.0],
        [40.0, 30.0],
        [0.0, 30.0],
    ];
    let side = [
        [-5.0, -12.5],
        [20.0, 0.0],
        [45.0, -6.25],
        [45.0, 40.0],
        [-5.0, 40.0],
    ];
    let hollow = combine(
        prism(&base, &plan, -60.0, 100.0),
        prism(&upright, &side, -100.0, 100.0),
        BooleanOp::Intersect,
    );
    let whole = prism(
        &base,
        &[[-10.0, -40.0], [50.0, -40.0], [50.0, 30.0], [-10.0, 30.0]],
        -60.0,
        100.0,
    );
    combine(whole, hollow, BooleanOp::Subtract)
}

/// The square-fold neighbor still loses exactly `2400*d`. For the pocket, put
/// `t = x-20`. Its block has volume `60*70*160 = 672000`. The original cavity
/// has volume `integral(-20..0, 30*(40-t/2) dt) = 27000` on the left and
/// `integral(0..20, (30+t/2)*(40+t/4) dt) = 89500/3` on the right.
/// Moving the wall to `y = -d` adds cavity volume `900*d` on the left and
/// `integral(0..2d, (d-t/2)*(40+t/4) dt) = 40*d^2+d^3/6` on the right.
/// The first-match fan instead retains the tetrahedron between the wall planes
/// and the two floor planes: `integral(0..2d, (d-t/2)*3t/4 dt) = d^3/2`.
/// Thus the pocket fails without the agreement proof; the working neighbor is
/// checked first so that failure cannot hide a change to its volume.
#[test]
fn a_pocket_wall_keeps_its_fold_and_the_working_square_fold_neighbor() {
    let d = 2.0_f64;
    let neighbor = folded_l(0.0, 1.0, false);
    move_folded_wall(&neighbor, [20.0, -30.0, 8.0], d);
    is_right(&neighbor, 421_500.0 - 2400.0 * d);

    let b = folded_pocket(false);
    let was = 672_000.0 - 27_000.0 - 89_500.0 / 3.0;
    is_right(&b, was);
    move_folded_wall(&b, [10.0, 0.0, 20.0], d);
    is_right(&b, was - 900.0 * d - 40.0 * d.powi(2) - d.powi(3) / 6.0);
}

/// A quarter turn preserves the pocket integral derived above, including the
/// added cavity volume `900*d+40*d^2+d^3/6`. At `d = 3` the old first-match
/// expression leaves an extra `d^3/2 = 13.5`, so a change tied to a world axis or
/// just the original distance cannot pass. Both distances are separate copies.
#[test]
fn a_turned_pocket_wall_keeps_both_floor_planes() {
    let input = folded_pocket(true);
    let was = 672_000.0 - 27_000.0 - 89_500.0 / 3.0;
    is_right(&input, was);
    for d in [1.5_f64, 3.0] {
        let b = input.copy().unwrap();
        move_folded_wall(&b, [0.0, 10.0, 20.0], d);
        is_right(&b, was - 900.0 * d - 40.0 * d.powi(2) - d.powi(3) / 6.0);
    }
}
