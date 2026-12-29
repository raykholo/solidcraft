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

/// The support-surface reconstruction of #41949 in its radial end frame: sector angle L,
/// radii R and Ri, height h, and setback d. Revolving the bevelled radial profile gives the
/// exact cone `r + z = R + h - d`. Cutting by the end bevel `y - z = d - h`, the upright
/// bevel `x - lambda y = R - d`, and their corner plane makes the four-face vertex at
/// `A = (sqrt(R^2 - 2 R d), d, h)`. No curved-corner blend implementation is required.
/// R, Ri and L come from the report's three-point circles, rounded below to binary64;
/// their centres differ from the origin by less than 4e-14 mm.
fn sector_with_corner_facet() -> Body {
    use solidcore_ops::split::{split_body, Tool};
    use solidcore_ops::sweep::{revolve, Curve};
    use solidcore_record::brep::Surface;

    let (r, ri, h, d) = (
        71.727_809_851_400_27_f64,
        51.890_140_024_007_08_f64,
        19.837_669_827_393_228_f64,
        0.032_551_f64,
    );
    let angle = 1.245_213_091_920_093_9;
    let corners = [
        [ri, 0.0, 0.0],
        [r, 0.0, 0.0],
        [r, 0.0, h - d],
        [r - d, 0.0, h],
        [ri, 0.0, h],
        [ri, 0.0, 0.0],
    ];
    let profile: Vec<_> = corners
        .iter()
        .zip(corners.iter().skip(1))
        .map(|(&start, &end)| Curve::Line { start, end })
        .collect();
    let mut b = revolve(&profile, [0.0; 3], [0.0, 0.0, 1.0], angle, true).unwrap();
    // Cylinder rail a chord distance d from (R, 0); end rail (R - d, 0).
    let cx = r - d * d / (2.0 * r);
    let cy = d * (1.0 - d * d / (4.0 * r * r)).sqrt();
    let lambda = (cx - (r - d)) / cy;
    let ax = (r * r - 2.0 * r * d).sqrt();
    let mu = lambda - (ax - (r - d)) / d;
    for (u_axis, v_axis, origin) in [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 1.0], [0.0, 0.0, h - d]),
        ([lambda, 1.0, 0.0], [0.0, 0.0, 1.0], [r - d, 0.0, 0.0]),
        ([lambda, 1.0, 0.0], [-mu, 0.0, 1.0], [r - d, 0.0, h - d]),
    ] {
        let tool = Tool {
            surface: Surface::Plane {
                origin,
                u_axis,
                v_axis,
            },
            domain: [[-200.0, 200.0]; 2],
        };
        b = split_body(&b, &tool)
            .unwrap()
            .expect("the bevel cuts the sector")
            .0;
    }
    assert_eq!(b.counts().unwrap()[0], 10, "the facet, not the mitre");
    let record = b.to_record().unwrap().0;
    let a = record
        .vertices
        .iter()
        .position(|v| {
            (v.point[0] - ax).abs() < 1e-6
                && (v.point[1] - d).abs() < 1e-6
                && (v.point[2] - h).abs() < 1e-6
        })
        .expect("the facet's top vertex");
    let degree = record
        .edges
        .iter()
        .filter(|e| e.vertices.iter().any(|&v| usize::try_from(v).unwrap() == a))
        .count();
    assert_eq!(degree, 4, "four edges must meet at the top of the facet");
    b
}

/// #41949: moving the top replaces z = h by z = h + D, keeping the other supports. Above
/// the old top the facet and upright bevel lie outside the retained region. At height
/// `z = h + s - d`, the cone bounds `r <= R - s` and the end bevel bounds `y >= s`.
/// In polar coordinates the added slice therefore has area
///
/// ```text
/// A(s) = integral[Ri..R-s] r (L - asin(s/r)) dr
///      = (L ((R-s)^2 - Ri^2) - F(R-s,s) + F(Ri,s)) / 2,
/// F(r,s) = r^2 asin(s/r) + s sqrt(r^2 - s^2).
/// ```
/// Integrating A from d to d + D gives 5219.038761188639 mm^3 for the report's move,
/// and 24.777405804147634 mm^3 for the neighbour D = d/2. These are integrations of the
/// equations, independent of any kernel output: composite Simpson with 256 panels. With
/// `u = R-s`, `v = sqrt(R^2-2 R s)`, `w = sqrt(Ri^2-s^2)`, differentiation gives
/// `A'''' = -R/(u^2 v) - R^2/(u v^3) + 6 R^3/v^5 - 3 Ri^2 s/w^5`.
/// On this interval `u,v > 67`, `w > 51`, so `abs(A'''') < 0.003`; Simpson's error
/// is below `0.003 D^5 / (180 * 256^4) < 4e-12 mm^3` (rounding dominates).
/// The asserted increases allow 0.0001 mm^3
/// (about 2e-8 relative for the large move). The same increase applies after a rigid turn
/// or reflection. The input volume cancels; no expectation for the facet's removed volume
/// is taken from the kernel.
///
/// Without the fix, the planar bevel closes A..Anew with a chord, whereas the cone uses
/// its section: the chord's midpoint misses the cone by 0.02117037 mm. The large moves
/// fail at the operation or the geometric check. At D = d/2 that miss is only 3.27e-7 mm:
/// the neighbour is deliberately a control, whose volume must stay the same. It belongs
/// in this one parameterized regression, alongside the large moves that fail without the fix.
#[test]
fn a_sector_top_moves_past_its_chamfer_corner_with_one_shared_curved_edge() {
    solidcore_ops::session::set_thread_fixes(
        solidcore::kernel::UpstreamFixes::NAMES.iter().copied(),
    )
    .unwrap();
    let h = 19.837_669_827_393_228;
    let d = 0.032_551;
    let big = 3.967_533_965_478_646;
    let identity = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let turned = [identity[2], identity[0], identity[1], identity[3]];
    let mirrored = [[-1.0, 0.0, 0.0, 0.0], identity[1], identity[2], identity[3]];
    for (name, matrix, distance, added) in [
        ("neighbour", identity, d / 2.0, 24.777_405_804_147_634),
        ("report", identity, big, 5_219.038_761_188_639),
        ("turned", turned, big, 5_219.038_761_188_639),
        ("mirrored", mirrored, big, 5_219.038_761_188_639),
    ] {
        let b = sector_with_corner_facet();
        b.transform(&matrix).unwrap();
        let before = b.volume(1e-10).unwrap();
        let at = [60.0 * 0.6_f64.cos(), 60.0 * 0.6_f64.sin(), h];
        let pick = std::array::from_fn(|i| {
            at[0] * matrix[0][i] + at[1] * matrix[1][i] + at[2] * matrix[2][i]
        });
        let order = b.to_record().unwrap().1;
        let top = b.face_at(&order, pick, 1e-6).unwrap().expect("the top");
        offset_faces(&b, &order, &[top], distance).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let report = b.check(CheckLevel::All).unwrap();
        assert!(report.is_valid(), "{name}: {}", report.text);
        let got = b.volume(1e-10).unwrap() - before;
        assert!((got - added).abs() < 1e-4, "{name}: {got} vs {added}");
    }
}

/// The review of #42611: an outline extruded 400 symmetrically, intersected with
/// a front profile extruded 300 symmetrically. A's roof is the line `28 - 0.4 x`
/// followed by the lower circle `(x-20)^2 + (z-220)^2 = 200^2`.
/// B's roof is the upper circle of radius 150, tangent to `z = 40 + (x-20)/10`
/// at x = 20, followed by that line. Thus its centre is
/// `(20 + 150/sqrt(101), 40 - 1500/sqrt(101))`.
fn folded_curved_roof(curved_left: bool, corner: f64) -> Body {
    use solidcore_record::Seg2;

    let (cx, cz, radius, sign) = roof_circle(curved_left);
    let height = |x: f64| roof_height(curved_left, x);
    let point = |x: f64, y: f64| Vec2::new(x, y);
    let line = |a: Vec2, b: Vec2| Seg2::Line { a, b };
    let left = point(-6.0, height(-6.0));
    let fold = point(20.0, height(20.0));
    let right = point(46.0, height(46.0));
    let angle = |x: f64| (sign * (radius * radius - (x - cx).powi(2)).sqrt()).atan2(x - cx);
    let arc = if curved_left {
        Seg2::Arc {
            center: point(cx, cz),
            radius,
            start: angle(20.0),
            sweep: angle(-6.0) - angle(20.0),
        }
    } else {
        Seg2::Arc {
            center: point(cx, cz),
            radius,
            start: angle(46.0),
            sweep: angle(20.0) - angle(46.0),
        }
    };
    let roof = if curved_left {
        [line(right, fold), arc]
    } else {
        [arc, line(fold, left)]
    };
    let region = Region2 {
        outer: Loop2 {
            segs: vec![
                line(point(-6.0, 0.0), point(46.0, 0.0)),
                line(point(46.0, 0.0), right),
                roof[0],
                roof[1],
                line(left, point(-6.0, 0.0)),
            ],
        },
        holes: vec![],
    };
    let front = Plane {
        origin: Vec3::new(0.0, 0.0, 0.0),
        x: Vec3::X,
        y: Vec3::Z,
    };
    let m = if curved_left { 0.5 } else { -0.25 };
    let outline = [
        [0.0, 0.0],
        [corner, 0.0],
        [40.0, m * (40.0 - corner)],
        [40.0, 30.0],
        [0.0, 30.0],
    ];
    combine(
        prism(&Plane::XY, &outline, -200.0, 200.0),
        extrude_planar_regions(&front, &[region], -150.0, 150.0).unwrap(),
        BooleanOp::Intersect,
    )
}

fn roof_circle(curved_left: bool) -> (f64, f64, f64, f64) {
    if curved_left {
        let unit = 101.0_f64.sqrt();
        (20.0 + 150.0 / unit, 40.0 - 1500.0 / unit, 150.0, 1.0)
    } else {
        (20.0, 220.0, 200.0, -1.0)
    }
}

fn roof_height(curved_left: bool, x: f64) -> f64 {
    if (x < 20.0) == curved_left {
        let (cx, cz, r, sign) = roof_circle(curved_left);
        cz + sign * (r * r - (x - cx).powi(2)).sqrt()
    } else if curved_left {
        40.0 + 0.1 * (x - 20.0)
    } else {
        20.0 - 0.4 * (x - 20.0)
    }
}

/// Integral of `(a + b (x-20)) h(x)` from lo to hi. Each primitive is elementary:
/// for the circular half use u=x-cx, `H(u)=(u sqrt(r^2-u^2)+r^2 asin(u/r))/2`,
/// `integral u sqrt(r^2-u^2) du = -(r^2-u^2)^(3/2)/3`.
fn roof_integral(curved_left: bool, lo: f64, hi: f64, a: f64, b: f64) -> f64 {
    let (cx, cz, r, sign) = roof_circle(curved_left);
    let circle = |x: f64| {
        let u = x - cx;
        let root = (r * r - u * u).sqrt();
        let h = (u * root + r * r * (u / r).asin()) / 2.0;
        let c = a + b * (cx - 20.0);
        cz * (c * u + b * u * u / 2.0) + sign * (c * h - b * root.powi(3) / 3.0)
    };
    let line = |x: f64| {
        let t = x - 20.0;
        let (h, k) = if curved_left {
            (40.0, 0.1)
        } else {
            (20.0, -0.4)
        };
        a * h * t + (a * k + b * h) * t * t / 2.0 + b * k * t.powi(3) / 3.0
    };
    let half = |l: f64, h: f64, left: bool| {
        if left == curved_left {
            circle(h) - circle(l)
        } else {
            line(h) - line(l)
        }
    };
    if hi <= 20.0 {
        half(lo, hi, true)
    } else if lo >= 20.0 {
        half(lo, hi, false)
    } else {
        half(lo, 20.0, true) + half(20.0, hi, false)
    }
}

/// Moving `y = m (x - corner)` out by `d` gives `y = m (x - corner) - q`, `q = d sqrt(1 + m^2)`.
/// Its new meeting with `y = 0` is `c = corner + q / m`. The volume is the roof's height `h` over
/// the outline: 30 deep up to `c`, and `30 + m (corner - 20) + q - m (x - 20)` deep from there on.
///
/// For B, with `d` = 0.5, `q = sqrt(5) / 4` and `c = 20 + sqrt(5) / 2`. With `s = c - 20` the
/// straight half is the sum of `30 (40 s + s^2 / 20)`, `40 (30 + q) (20 - s)`,
/// `((30 + q) / 10 - 20) (400 - s^2) / 2`, and `(s^3 - 8000) / 60`. The curved half is 30 times
/// the roof's own area over 0 to 20. Together they round to 44,038.3559 mm^3, worked out without
/// the kernel.
///
/// For A, with `d` = 2, `q = sqrt(17) / 2` and `c = 20 - 2 sqrt(17)`, split at `c` and at 20. The
/// same sums give 28,643.0741 mm^3. Carrying its circle on left of 20 instead gives 28,633.9693,
/// so a solid that only looks valid is not enough.
fn folded_roof_volume(curved_left: bool, corner: f64, distance: f64) -> f64 {
    let m: f64 = if curved_left { 0.5 } else { -0.25 };
    let q = distance * (1.0 + m * m).sqrt();
    let c = corner + q / m;
    roof_integral(curved_left, 0.0, c, 30.0, 0.0)
        + roof_integral(curved_left, c, 40.0, 30.0 + m * (corner - 20.0) + q, -m)
}

#[test]
fn a_shared_section_stops_at_roof_and_floor_folds_and_keeps_the_usual_move() {
    solidcore_ops::session::set_thread_fixes(
        solidcore::kernel::UpstreamFixes::NAMES.iter().copied(),
    )
    .unwrap();
    // These also check the review's three-point circles against the reconstructed supports.
    for (curved_left, x, z) in [
        (false, 33.0, 20.422_947_210_857_927),
        (false, 46.0, 21.697_201_230_038_104),
        (true, -6.0, 35.053_460_389_868_18),
        (true, 7.0, 38.122_042_627_856_7),
    ] {
        assert!(
            (roof_height(curved_left, x) - z).abs() < 1e-11,
            "roof {curved_left} x={x}"
        );
    }
    assert!((folded_roof_volume(false, 20.0, 2.0) - 28_643.074_1).abs() < 1e-4);
    assert!((folded_roof_volume(true, 20.0, 0.5) - 44_038.355_9).abs() < 1e-4);
    for (name, curved_left, corner, distance, must_build) in [
        ("A", false, 20.0, 2.0, false),
        ("B", true, 20.0, 0.5, false),
        ("B smaller", true, 20.0, 0.25, false),
        ("B larger", true, 20.0, 1.0, false),
        // q=1, so the corner at 24 moves left by exactly four, ending at the fold.
        ("ends at fold", false, 24.0, 1.0 / 1.0625_f64.sqrt(), true),
    ] {
        for mirror in [1.0, -1.0] {
            for floor in [false, true] {
                let row = format!("{name}, mirror {mirror}, floor {floor}");
                let b = folded_curved_roof(curved_left, corner);
                let matrix = [
                    [mirror, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, if floor { -1.0 } else { 1.0 }, 0.0],
                    [0.0, 0.0, if floor { 60.0 } else { 0.0 }, 1.0],
                ];
                b.transform(&matrix)
                    .unwrap_or_else(|e| panic!("{row}: {e:?}"));
                let (before, order) = b.to_record().unwrap_or_else(|e| panic!("{row}: {e:?}"));
                let x = (corner + 40.0) / 2.0;
                let m = if curved_left { 0.5 } else { -0.25 };
                let z = roof_height(curved_left, x) / 2.0;
                let at = [
                    mirror * x,
                    m * (x - corner),
                    if floor { 60.0 - z } else { z },
                ];
                let face = b
                    .face_at(&order, at, 1e-6)
                    .unwrap_or_else(|e| panic!("{row}: {e:?}"))
                    .unwrap_or_else(|| panic!("{row}: missing wall"));
                let result = offset_faces(&b, &order, &[face], distance);
                if result.is_err() && !must_build {
                    // Refusing A or B must leave the input unchanged, not a half-finished edit.
                    assert!(
                        !matches!(
                            result,
                            Err(solidcore_ops::Error::Internal(_) | solidcore_ops::Error::Cancelled)
                        ),
                        "{row}: {result:?}"
                    );
                    let after = b.to_record().unwrap_or_else(|e| panic!("{row}: {e:?}")).0;
                    assert_eq!(before, after, "{row}: refusal changed the body");
                    continue;
                }
                result.unwrap_or_else(|e| panic!("{row}: {e:?}"));
                let report = b
                    .check(CheckLevel::All)
                    .unwrap_or_else(|e| panic!("{row}: {e:?}"));
                assert!(report.is_valid(), "{row}: {}", report.text);
                let want = folded_roof_volume(curved_left, corner, distance);
                let got = b.volume(1e-10).unwrap_or_else(|e| panic!("{row}: {e:?}"));
                assert!((got - want).abs() < 1e-5, "{row}: {got} vs {want}");
            }
        }
    }
}

/// The wall `y = m (x - 20)` of both roofs moved each way, 0.25 to 4 mm, upright and tilted, against
/// the volumes of `folded_roof_volume` (tangency-labs/solidcraft#41949).
///
/// The wall meets `y = 0` at `c = 20 + q / m`, `q = d sqrt(1 + m^2)`. On which side of the crease at
/// x = 20 that is says which roof the corner is on:
///
/// - B out: past the crease, under the straight roof. With `s = c - 20` the corner stood on the
///   circle, `s^2 / 300` too low, and a flat triangle over the crease, the corner and the point
///   `(20, -q)` closed the gap. Under the roof it encloses `(q s / 2) (s^2 / 300) / 3 = s^4 / 3600`:
///   2.7e-5, 4.4e-4, 7e-3, 0.11, and 1.8 mm^3 for the five moves.
/// - B in: on the round roof, which it was right on before.
/// - A out: under the slope `28 - 0.4 x`, the wall's new edge under it runs to the crease.
/// - A in: under the circle, not under the slope carried on past the crease.
///
/// Each volume is the roof's height over the outline, integrated in closed form, and was worked out
/// a second time without this file by Simpson's rule on the pieces between 0, 20, `c`, and 40.
#[test]
fn a_wall_moves_either_way_past_a_fold_of_its_roof() {
    solidcore_ops::session::set_thread_fixes(
        solidcore::kernel::UpstreamFixes::NAMES.iter().copied(),
    )
    .unwrap();
    let moves = [0.25, 0.5, 1.0, 2.0, 4.0, -0.25, -0.5, -1.0, -2.0, -4.0];
    let volumes = |curved_left: bool| {
        if curved_left {
            [
                43_818.544_110,
                44_038.355_887,
                44_459.168_299,
                45_225.303_983,
                46_453.662_233,
                43_360.153_100,
                43_121.591_529,
                42_625.782_424,
                41_559.699_710,
                39_132.190_807,
            ]
        } else {
            [
                27_732.815_591,
                27_845.710_302,
                28_088.203_864,
                28_643.074_107,
                30_056.879_549,
                27_523.201_022,
                27_426.372_466,
                27_248.665_203,
                26_957.198_275,
                26_632.427_859,
            ]
        }
    };
    let upright = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    // a turn about x by the 3-4-5 triangle's angle, then about z by the 5-12-13 one's, and a shift
    let (c1, s1, c2, s2) = (0.8, 0.6, 12.0 / 13.0, 5.0 / 13.0);
    let tilted = [
        [c2, s2, 0.0, 0.0],
        [-s2 * c1, c2 * c1, s1, 0.0],
        [s2 * s1, -c2 * s1, c1, 0.0],
        [7.0, -11.0, 3.0, 1.0],
    ];
    for (name, curved_left) in [("A", false), ("B", true)] {
        for (distance, by_hand) in moves.into_iter().zip(volumes(curved_left)) {
            let want = folded_roof_volume(curved_left, 20.0, distance);
            assert!(
                (want - by_hand).abs() < 2e-6,
                "{name} by {distance}: {want}, not {by_hand}"
            );
            for (how, matrix) in [("upright", upright), ("tilted", tilted)] {
                let row = format!("{name} by {distance}, {how}");
                let b = folded_curved_roof(curved_left, 20.0);
                b.transform(&matrix)
                    .unwrap_or_else(|e| panic!("{row}: {e:?}"));
                let m = if curved_left { 0.5 } else { -0.25 };
                let at = [30.0, 10.0 * m, roof_height(curved_left, 30.0) / 2.0];
                let [turned_x, turned_y, turned_z, shift] = matrix;
                let pick = std::array::from_fn(|i| {
                    at[0] * turned_x[i] + at[1] * turned_y[i] + at[2] * turned_z[i] + shift[i]
                });
                let order = b.to_record().unwrap_or_else(|e| panic!("{row}: {e:?}")).1;
                let wall = b
                    .face_at(&order, pick, 1e-6)
                    .unwrap_or_else(|e| panic!("{row}: {e:?}"))
                    .unwrap_or_else(|| panic!("{row}: missing wall"));
                offset_faces(&b, &order, &[wall], distance)
                    .unwrap_or_else(|e| panic!("{row}: {e:?}"));
                let report = b
                    .check(CheckLevel::All)
                    .unwrap_or_else(|e| panic!("{row}: {e:?}"));
                assert!(report.is_valid(), "{row}: {}", report.text);
                let got = b.volume(1e-10).unwrap_or_else(|e| panic!("{row}: {e:?}"));
                assert!((got - want).abs() < 1e-5, "{row}: {got} vs {want}");
            }
        }
    }
}

/// Draft and Transform Face must respect the same stationary folds as Offset Face.
/// For a slide the wall is `y=m(x-20)-q`, q=d sqrt(1+m^2), giving the volume derived
/// in `folded_roof_volume`. For a turn, fix the far end `(40,20m)` and change the slope
/// from m to n: the new wall is `y=n(x-40)+20m`, meeting y=0 at `c=40-20m/n`.
/// Its width is 30 on [0,c] and `30-20m+20n-n(x-20)` on [c,40]. Integrate these
/// widths times h(x), split at the roof fold x=20, using `roof_integral`'s primitives.
/// For A choose m=-1/4,n=-1/5, so c=15: its curved wall must never replace the line
/// roof on (15,20). For B choose m=1/2,n=11/20, so c=240/11>20: the front below the
/// roof grows past the fold, where its top edge has to go on along the straight roof. Draft about x=40 with pull +x turns
/// by atan(n)-atan(m), the same support as Transform Face about the upright far edge.
/// Reflections x'=-x and z'=60-z preserve these volumes and exchange roof and floor.
/// Each may refuse with an unchanged input; any success must have the exact volume.
/// Validity alone cannot catch the lost wedge on A's extended cylinder, nor the 0.0009 mm^3
/// between the straight roof and the circle that B's front followed past the fold.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one table compares the same supports, hand integrals and refusal contract for three moves"
)]
fn drafts_and_transforms_keep_stationary_roof_and_floor_folds() {
    use solidcore_ops::offset::transform_face;

    solidcore_ops::session::set_thread_fixes(
        solidcore::kernel::UpstreamFixes::NAMES.iter().copied(),
    )
    .unwrap();
    for curved_left in [false, true] {
        let m: f64 = if curved_left { 0.5 } else { -0.25 };
        let n: f64 = if curved_left { 0.55 } else { -0.2 };
        let distance = if curved_left { 0.5 } else { 2.0 };
        let c = 40.0 - 20.0 * m / n;
        let turned_volume = roof_integral(curved_left, 0.0, c, 30.0, 0.0)
            + roof_integral(curved_left, c, 40.0, 30.0 - 20.0 * m + 20.0 * n, -n);
        for mirror in [1.0, -1.0] {
            for floor in [false, true] {
                for operation in ["slide", "turn", "draft"] {
                    let row = format!(
                        "{operation}, curved left {curved_left}, x {mirror}, floor {floor}"
                    );
                    let b = folded_curved_roof(curved_left, 20.0);
                    let z = if floor { 60.0 } else { 0.0 };
                    b.transform(&[
                        [mirror, 0.0, 0.0, 0.0],
                        [0.0, 1.0, 0.0, 0.0],
                        [0.0, 0.0, if floor { -1.0 } else { 1.0 }, 0.0],
                        [0.0, 0.0, z, 1.0],
                    ])
                    .unwrap();
                    let (before, order) = b.to_record().unwrap();
                    let height = roof_height(curved_left, 30.0) / 2.0;
                    let at = [
                        30.0 * mirror,
                        10.0 * m,
                        if floor { z - height } else { height },
                    ];
                    let wall = b
                        .face_at(&order, at, 1e-6)
                        .unwrap()
                        .expect("the moved wall");
                    let pivot = [40.0 * mirror, 20.0 * m, z];
                    let angle = n.atan() - m.atan();
                    let (result, want) = match operation {
                        "slide" => {
                            // Outward unit normal of y=m(x-20) is (m,-1,0)/sqrt(1+m^2).
                            let d = distance / (1.0 + m * m).sqrt();
                            (
                                transform_face(
                                    &b,
                                    &order,
                                    wall,
                                    [mirror * m * d, -d, 0.0],
                                    [0.0; 3],
                                    [0.0, 0.0, 1.0],
                                    0.0,
                                )
                                .map(|moved| assert!(moved, "{row}: no move")),
                                folded_roof_volume(curved_left, 20.0, distance),
                            )
                        }
                        "turn" => (
                            transform_face(
                                &b,
                                &order,
                                wall,
                                [0.0; 3],
                                pivot,
                                [0.0, 0.0, mirror],
                                angle,
                            )
                            .map(|moved| assert!(moved, "{row}: no move")),
                            turned_volume,
                        ),
                        _ => (
                            draft(
                                &b,
                                &order,
                                &[wall],
                                pivot,
                                [mirror, 0.0, 0.0],
                                [mirror, 0.0, 0.0],
                                angle,
                            ),
                            turned_volume,
                        ),
                    };
                    if let Err(e) = result {
                        assert!(
                            !matches!(
                                e,
                                solidcore_ops::Error::Internal(_)
                                    | solidcore_ops::Error::Cancelled
                                    | solidcore_ops::Error::OutOfFuel { .. }
                                    | solidcore_ops::Error::Argument
                            ),
                            "{row}: {e:?}"
                        );
                        assert_eq!(
                            before,
                            b.to_record().unwrap().0,
                            "{row}: changed on refusal"
                        );
                    } else {
                        let report = b.check(CheckLevel::All).unwrap();
                        assert!(report.is_valid(), "{row}: {}", report.text);
                        let got = b.volume(1e-10).unwrap();
                        assert!((got - want).abs() < 1e-5, "{row}: {got} vs {want}");
                    }
                }
            }
        }
    }
}

/// The volume under z = 60 over the polygon `plan` and above a floor that folds along the line
/// through `corner` square to `across`: it rises by `slopes[0]` a unit up to the line and by
/// `slopes[1]` after it. Each side of the line is a prism with a slanted end: its area times its
/// height over its middle.
fn over_a_folded_floor(
    plan: &[[f64; 2]],
    corner: [f64; 2],
    across: [f64; 2],
    slopes: [f64; 2],
) -> f64 {
    let past = |p: [f64; 2]| (p[0] - corner[0]) * across[0] + (p[1] - corner[1]) * across[1];
    let mut sum = 0.0;
    for (side, slope) in [(-1.0, slopes[0]), (1.0, slopes[1])] {
        let mut kept: Vec<[f64; 2]> = Vec::new();
        for (&p, &q) in plan.iter().zip(plan.iter().cycle().skip(1)) {
            let (a, b) = (side * past(p), side * past(q));
            if a >= 0.0 {
                kept.push(p);
            }
            if a * b < 0.0 {
                let t = a / (a - b);
                kept.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
            }
        }
        let Some((&o, rest)) = kept.split_first() else {
            continue;
        };
        for (&p, &q) in rest.iter().zip(rest.iter().skip(1)) {
            let area = ((p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])) / 2.0;
            let middle = (past(o) + past(p) + past(q)) / 3.0;
            sum += area * (60.0 - slope * middle);
        }
    }
    sum
}

/// A block with an inside corner at (20, 0) whose floor folds along a line through that corner, 0.3
/// or 1 degree off the wall beside it. The line goes on past the corner, so each half of the fold
/// runs in the plane of the floor beyond, and the end of a half was looked for where three planes
/// meet that share the line: anywhere on it, up to 0.04 off the corner. Moved out 1.5, the wall was
/// refused for the gap (tangency-labs/solidcraft#42524).
#[test]
fn a_wall_beside_a_fold_that_runs_almost_along_it_moves_out() {
    let plan = |d: f64| {
        // the wall from (20, 0) to (30, -25) moved out by d meets y = 0 and x = 30 there
        let slide = d * 725.0_f64.sqrt();
        [
            [0.0, 0.0],
            [20.0 - slide / 25.0, 0.0],
            [30.0, -25.0 - slide / 10.0],
            [30.0, 45.0],
            [0.0, 45.0],
        ]
    };
    let turn = 10.0_f64.atan2(25.0);
    for (off, slopes) in [(0.3_f64, [-0.2, 0.5]), (1.0, [0.1, 0.4])] {
        let angle = turn + off.to_radians();
        let across = [angle.cos(), angle.sin()];
        let side = Plane {
            origin: Vec3::new(20.0, 0.0, 0.0),
            x: Vec3::new(across[0], across[1], 0.0),
            y: Vec3::Z,
        };
        let floor = [
            [-90.0, -90.0 * slopes[0]],
            [0.0, 0.0],
            [90.0, -90.0 * slopes[1]],
            [90.0, 60.0],
            [-90.0, 60.0],
        ];
        // z = slope * distance before the line, and -slope * distance after it
        let height = [slopes[0], -slopes[1]];
        let corner = [20.0, 0.0];
        let b = combine(
            prism(&Plane::XY, &plan(0.0), -480.0, 480.0),
            prism(&side, &floor, -450.0, 450.0),
            BooleanOp::Intersect,
        );
        is_right(&b, over_a_folded_floor(&plan(0.0), corner, across, height));
        for d in [0.5, 1.5, 3.0] {
            let b = b.copy().unwrap();
            let order = b.to_record().unwrap().1;
            let wall = b.face_at(&order, [25.0, -12.5, 30.0], 1e-3).unwrap();
            offset_faces(&b, &order, &[wall.expect("a wall")], d)
                .unwrap_or_else(|e| panic!("{off} degrees, out by {d}: {e:?}"));
            is_right(&b, over_a_folded_floor(&plan(d), corner, across, height));
        }
    }
}
