//! Whether plane curves with the same two ends lie side by side, a hair apart, and never cross
//! between them. Sampled, two such curves always seem to meet near their ends: there they come
//! closer to each other than any tolerance. Their control points tell for certain.

use std::collections::BTreeMap;

use cad_values::{Seg2, Vec2};

use crate::aabb2::Aabb2;
use crate::profile::Seg2Geom;
use crate::vec_geom::Vec2Geom;

/// On which side of a curve, seen the way it runs, another one lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// To its left.
    Left,
    /// To its right.
    Right,
}

/// How often a piece is halved to find the sign of a polynomial on it.
const HALVINGS: u8 = 12;

/// How many times wider than the space between two curves they have to run forward on each piece,
/// so that near a shared end that space is a wedge a hundred times longer than wide.
const SLENDER: f64 = 300.0;

/// The least angle, as a slope, at which a curve leaves the end of one that it keeps clear of:
/// five times the wedge's own ([`SLENDER`]).
const LEAVES: f64 = 0.05;

/// How near the end of a curve another one counts as being at that end.
const AT_END: f64 = 1e-6;

/// How much two pieces of one curve may turn at their joint, as a slope: the rounding of their
/// control points.
const SMOOTH: f64 = 1e-9;

/// The most work [`keeps_clear`] does before it gives up, in comparisons of two boxes.
const WORK: usize = 100_000_000;

/// The work of measuring how far a point is from a piece, in comparisons of two boxes.
const MEASURE: usize = 500;

/// The most curves at one point that [`part_clearly`] compares with each other.
const MOST_AT_POINT: usize = 64;

/// The curves, by their places in `ends`, that have both ends in common, whichever way each
/// runs. Only equal coordinates count. Curves that share their ends with no other are left out.
#[must_use]
pub fn same_ends(ends: &[(Vec2, Vec2)]) -> Vec<Vec<usize>> {
    // -0 + 0 is 0.
    let key = |p: Vec2| [(p.x + 0.0).to_bits(), (p.y + 0.0).to_bits()];
    let mut groups: BTreeMap<[[u64; 2]; 2], Vec<usize>> = BTreeMap::new();
    for (i, (a, b)) in ends.iter().enumerate() {
        let (a, b) = (key(*a), key(*b));
        groups
            .entry(if a <= b { [a, b] } else { [b, a] })
            .or_default()
            .push(i);
    }
    groups.into_values().filter(|g| g.len() > 1).collect()
}

/// On which side of the curve `along` the curve `other` lies, both given by their cubic pieces in
/// order. They have to start and end at the same points, and may not meet anywhere between them,
/// nor be further than `tol` apart. `None` where that is not certain.
///
/// The proof is for smooth curves that keep going forward: no control leg of either runs back
/// against the straight way from end to end. Let `A` and `B` be two pieces with the same place in
/// them and `D = B - A` at one parameter. If `B(t)` were on `along`, it would be a step `u` forward
/// from `A(t)`, `|u| <= |D|`, and off the tangent there by at most half the largest curvature
/// times `u²`. So where `A' × D` is more than `|A'|` times that, `B(t)` is off `along`, on the side
/// that the sign tells. Both are polynomials, and their Bernstein coefficients bound them on
/// the whole piece, not at samples.
#[must_use]
pub fn side_beside(along: &[Seg2], other: &[Seg2], tol: f64) -> Option<Side> {
    let (first, last) = (along.first()?.start(), along.last()?.end());
    if along.len() != other.len() || other.first()?.start() != first || other.last()?.end() != last
    {
        return None;
    }
    let way = (last - first).normalized()?;
    let (a, b) = (controls(along)?, controls(other)?);
    let runs: Vec<Run> = a.iter().map(|c| Run::new(*c, way)).collect::<Option<_>>()?;
    if !b.iter().all(|c| Run::new(*c, way).is_some()) {
        return None;
    }
    let curvature = runs.iter().map(Run::curvature).fold(0.0, f64::max);
    let end = a.len().checked_sub(1)?;
    let mut side = None;
    for (k, ((a, b), run)) in a.iter().zip(&b).zip(&runs).enumerate() {
        let [a0, a1, a2, a3] = *a;
        let [b0, b1, b2, b3] = *b;
        let apart = [b0 - a0, b1 - a1, b2 - a2, b3 - a3];
        let wide = apart.iter().map(|d| d.len()).fold(0.0, f64::max);
        if !(wide <= tol && wide * SLENDER <= run.forward) {
            return None;
        }
        let bend = 0.5 * run.fastest * curvature;
        // Only the curves' own ends are shared.
        let found = side_of_piece(run.legs, apart, bend, (k == 0, k == end))?;
        if side.is_some_and(|s| s != found) {
            return None;
        }
        side = Some(found);
    }
    side
}

/// The control points of each cubic. `None` unless all are cubics, each starting where the one
/// before ends and running on from it smoothly.
fn controls(curve: &[Seg2]) -> Option<Vec<[Vec2; 4]>> {
    let mut out: Vec<[Vec2; 4]> = Vec::new();
    for seg in curve {
        let Seg2::Cubic { p0, p1, p2, p3 } = *seg else {
            return None;
        };
        if ![p0, p1, p2, p3].into_iter().all(Vec2::is_finite) {
            return None;
        }
        if let Some([_, _, before, joint]) = out.last() {
            let (into, from) = (*joint - *before, p1 - p0);
            let smooth = into.cross(from).abs() <= SMOOTH * into.len() * from.len();
            if *joint != p0 || !smooth || into.dot(from) <= 0.0 {
                return None;
            }
        }
        out.push([p0, p1, p2, p3]);
    }
    Some(out)
}

/// What the control points of a cubic say of how it runs.
struct Run {
    /// From each control point to the next: a third of the derivative's control points.
    legs: [Vec2; 3],
    /// The least it moves forward, for each unit of its parameter.
    forward: f64,
    /// The most it moves.
    fastest: f64,
    /// The largest its second derivative gets.
    turning: f64,
}

impl Run {
    /// `None` where it can run back against the direction `way`.
    fn new([p0, p1, p2, p3]: [Vec2; 4], way: Vec2) -> Option<Run> {
        let legs = [p1 - p0, p2 - p1, p3 - p2];
        let [a, b, c] = legs;
        let forward = 3.0 * least(legs.iter().map(|l| l.dot(way)));
        let fastest = 3.0 * legs.iter().map(|l| l.len()).fold(0.0, f64::max);
        let turning = 6.0 * (b - a).len().max((c - b).len());
        (forward > 0.0).then_some(Run {
            legs,
            forward,
            fastest,
            turning,
        })
    }

    /// A bound of the second derivative of the curve's height over the straight way.
    fn curvature(&self) -> f64 {
        self.fastest * self.turning / (self.forward * self.forward * self.forward)
    }
}

/// The side of a cubic, with the control `legs`, on which another lies that is `apart` from it by
/// a cubic with these control points: where the cross product of its derivative with that is more
/// than `bend` times the square of the distance. `shared` says at which ends the two may meet.
fn side_of_piece(
    legs: [Vec2; 3],
    apart: [Vec2; 4],
    bend: f64,
    shared: (bool, bool),
) -> Option<Side> {
    let [u0, u1, u2] = legs;
    let [d0, d1, d2, d3] = apart;
    // The cross product has degree 5. It is raised to 6, the degree of the squared distance.
    let c = |u: Vec2, d: Vec2| 3.0 * u.cross(d);
    let (f0, f5) = (c(u0, d0), c(u2, d3));
    let f1 = (3.0 * c(u0, d1) + 2.0 * c(u1, d0)) / 5.0;
    let f2 = (3.0 * c(u0, d2) + 6.0 * c(u1, d1) + c(u2, d0)) / 10.0;
    let f3 = (c(u0, d3) + 6.0 * c(u1, d2) + 3.0 * c(u2, d1)) / 10.0;
    let f4 = (2.0 * c(u1, d3) + 3.0 * c(u2, d2)) / 5.0;
    let across = [
        f0,
        (f0 + 5.0 * f1) / 6.0,
        (2.0 * f1 + 4.0 * f2) / 6.0,
        (3.0 * f2 + 3.0 * f3) / 6.0,
        (4.0 * f3 + 2.0 * f4) / 6.0,
        (5.0 * f4 + f5) / 6.0,
        f5,
    ];
    let squared = [
        d0.dot(d0),
        d0.dot(d1),
        (6.0 * d0.dot(d2) + 9.0 * d1.dot(d1)) / 15.0,
        (2.0 * d0.dot(d3) + 18.0 * d1.dot(d2)) / 20.0,
        (6.0 * d1.dot(d3) + 9.0 * d2.dot(d2)) / 15.0,
        d2.dot(d3),
        d3.dot(d3),
    ];
    [(Side::Left, 1.0), (Side::Right, -1.0)]
        .into_iter()
        .find(|(_, sign)| {
            let mut off = [0.0; 7];
            for ((o, a), s) in off.iter_mut().zip(across).zip(squared) {
                *o = sign * a - bend * s;
            }
            positive_inside(off, shared)
        })
        .map(|(side, _)| side)
}

/// Whether the polynomial with these Bernstein coefficients is positive between 0 and 1, and at
/// those two but for the ones where it `may_vanish`.
fn positive_inside(coefficients: [f64; 7], may_vanish: (bool, bool)) -> bool {
    let mut open = vec![(coefficients, may_vanish, 0_u8)];
    while let Some((c, zero, depth)) = open.pop() {
        let [start, .., end] = c;
        let holds = |v: f64, zero: bool| v > 0.0 || (zero && v == 0.0);
        if !holds(start, zero.0) || !holds(end, zero.1) {
            return false;
        }
        if c.iter().all(|v| *v >= 0.0) && c.iter().any(|v| *v > 0.0) {
            continue;
        }
        if depth >= HALVINGS {
            return false;
        }
        let (left, right) = halved(c);
        open.push((left, (zero.0, false), depth + 1));
        open.push((right, (false, zero.1), depth + 1));
    }
    true
}

/// The coefficients on the first and on the second half.
fn halved(coefficients: [f64; 7]) -> ([f64; 7], [f64; 7]) {
    let (mut left, mut right) = ([0.0; 7], [0.0; 7]);
    let mut row = coefficients.to_vec();
    for (l, r) in left.iter_mut().zip(right.iter_mut().rev()) {
        *l = row.first().copied().unwrap_or_default();
        *r = row.last().copied().unwrap_or_default();
        row = row
            .iter()
            .zip(row.iter().skip(1))
            .map(|(a, b)| 0.5 * a + 0.5 * b)
            .collect();
    }
    (left, right)
}

fn least(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(f64::INFINITY, f64::min)
}

/// Whether each of `segments` keeps clear of `curve`, given by its pieces in order, and of every curve
/// that lies beside it within `tol` ([`side_beside`]): twice `tol` away, or less only near an end
/// of `curve`, which it may pass through or end at if it leaves it at a clear angle. Not where that
/// takes too long to tell.
///
/// No point of a part of a segment is further from its middle than the part is long, so what holds
/// at the middle with that much to spare holds for the part. Otherwise it is halved. Only the
/// pieces of `curve` with a box that near the part are measured.
#[must_use]
pub fn keeps_clear<'a>(
    segments: impl IntoIterator<Item = &'a Seg2>,
    curve: &[Seg2],
    tol: f64,
) -> bool {
    let (Some(first), Some(last)) = (curve.first(), curve.last()) else {
        return true;
    };
    let ends = [first.start(), last.end()];
    let margin = 2.0 * tol;
    let pieces: Vec<(Aabb2, &Seg2)> = curve
        .iter()
        .map(|s| (s.bounds().inflated(margin), s))
        .collect();
    let around = pieces
        .iter()
        .fold(Aabb2::EMPTY, |all, (own, _)| all.union(own));
    let mut work = WORK;
    for seg in segments {
        if !seg.bounds().meets(&around) {
            continue;
        }
        let mut open = vec![(*seg, pieces.clone())];
        while let Some((part, mut near)) = open.pop() {
            let compared = near.len();
            let own = part.bounds();
            near.retain(|(piece, _)| piece.meets(&own));
            let spent = near
                .len()
                .saturating_mul(MEASURE)
                .saturating_add(compared)
                .saturating_add(1);
            let Some(left) = work.checked_sub(spent) else {
                return false;
            };
            work = left;
            if near.is_empty() {
                continue;
            }
            let (p, reach) = (part.mid(), part.length());
            let end = least(ends.iter().map(|e| e.dist(p)));
            if end + reach <= AT_END {
                continue;
            }
            let off = least(near.iter().map(|(_, s)| s.distance_to(p)));
            if off - reach > margin.min(LEAVES * (end + reach)) {
                continue;
            }
            if off <= margin.min(LEAVES * end) && end > AT_END {
                return false;
            }
            let (a, b) = part.split_half();
            open.push((b, near.clone()));
            open.push((a, near));
        }
    }
    true
}

/// Whether the `curves` that end at `p`, or within twice `tol` of it, keep clear of each other
/// ([`keeps_clear`]). Two that don't are one side drawn twice. Not where more than a few dozen end
/// there.
#[must_use]
pub fn part_clearly(p: Vec2, curves: &[&[Seg2]], tol: f64) -> bool {
    let at = |q: Option<Vec2>| q.is_some_and(|q| q.dist(p) <= 2.0 * tol);
    let there: Vec<&[Seg2]> = curves
        .iter()
        .copied()
        .filter(|c| at(c.first().map(Seg2::start)) || at(c.last().map(Seg2::end)))
        .collect();
    there.len() <= MOST_AT_POINT
        && there.iter().enumerate().all(|(i, a)| {
            there
                .iter()
                .skip(i + 1)
                .all(|b| keeps_clear(a.iter(), b, tol))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(ax: f64, ay: f64, bx: f64, by: f64) -> Seg2 {
        Seg2::Line {
            a: Vec2::new(ax, ay),
            b: Vec2::new(bx, by),
        }
    }

    /// Two cubics from (0, 0) over (10, `y`) to (30, 0), smooth at the middle point.
    fn over(y: f64, slope: f64) -> Vec<Seg2> {
        let at = Vec2::new;
        vec![
            Seg2::Cubic {
                p0: at(0.0, 0.0),
                p1: at(3.0, 0.4 * y),
                p2: at(7.0, y - 3.0 * slope),
                p3: at(10.0, y),
            },
            Seg2::Cubic {
                p0: at(10.0, y),
                p1: at(16.0, y + 6.0 * slope),
                p2: at(24.0, 0.3 * y),
                p3: at(30.0, 0.0),
            },
        ]
    }

    fn back(curve: &[Seg2]) -> Vec<Seg2> {
        curve.iter().rev().map(Seg2::reversed).collect()
    }

    /// The control points of the higher curve are all as high or higher, at the same x, so it is
    /// the higher one all along: to the left of the lower one, which runs along x. Run the
    /// other way, or turned about, left and right change places.
    #[test]
    fn the_higher_of_two_curves_with_the_same_ends_is_on_one_side() {
        let (low, high) = (over(2.0, 0.1), over(2.00002, 0.1));
        assert_eq!(side_beside(&low, &high, 1e-3), Some(Side::Left));
        assert_eq!(side_beside(&high, &low, 1e-3), Some(Side::Right));
        assert_eq!(
            side_beside(&back(&low), &back(&high), 1e-3),
            Some(Side::Right)
        );
        // Further apart than asked for, not the same ends, or one curve.
        assert_eq!(side_beside(&low, &high, 1e-5), None);
        assert_eq!(side_beside(&low, &back(&high), 1e-3), None);
        assert_eq!(side_beside(&low, &low, 1e-3), None);
        assert_eq!(side_beside(&[], &[], 1e-3), None);
    }

    /// The second curve is higher at the middle point and steeper there. From its lower control
    /// points before that point it comes from below: the two cross.
    #[test]
    fn curves_that_cross_or_touch_have_no_side() {
        let low = over(2.0, 0.1);
        assert_eq!(side_beside(&low, &over(2.00001, 0.1002), 1e-2), None);
        // Through the same middle point they meet there.
        assert_eq!(side_beside(&low, &over(2.0, 0.1002), 1e-2), None);
        assert_eq!(side_beside(&low, &over(2.0, 0.0998), 1e-2), None);
    }

    #[test]
    fn a_curve_that_runs_back_or_is_not_a_cubic_has_no_side() {
        let hook = |y: f64| {
            vec![Seg2::Cubic {
                p0: Vec2::new(0.0, 0.0),
                p1: Vec2::new(-5.0, y),
                p2: Vec2::new(15.0, y),
                p3: Vec2::new(10.0, 0.0),
            }]
        };
        assert_eq!(side_beside(&hook(4.0), &hook(4.00001), 1e-3), None);
        let straight = [line(0.0, 0.0, 30.0, 0.0)];
        assert_eq!(side_beside(&straight, &straight, 1e-3), None);
    }

    #[test]
    fn only_curves_with_both_ends_in_common_are_together() {
        let at = Vec2::new;
        let ends = [
            (at(0.0, 0.0), at(3.0, 1.0)),
            (at(0.0, 0.0), at(3.0, 2.0)),
            (at(3.0, 1.0), at(-0.0, 0.0)),
            (at(0.0, 1e-12), at(3.0, 1.0)),
        ];
        assert_eq!(same_ends(&ends), vec![vec![0, 2]]);
    }

    #[test]
    fn a_curve_keeps_clear_when_it_only_meets_an_end_at_an_angle() {
        let curve = over(2.0, 0.1);
        let clear = |l: Seg2| keeps_clear(&[l], &curve, 0.005);
        // The sides of a rectangle through its ends, and one that is away from it.
        assert!(clear(line(0.0, -20.0, 0.0, 30.0)));
        assert!(clear(line(30.0, 0.0, 30.0, 30.0)));
        assert!(clear(line(0.0, -20.0, 30.0, -20.0)));
        // Across it, ending on it, beside it, and leaving its end along it.
        assert!(!clear(line(15.0, -20.0, 15.0, 30.0)));
        assert!(!clear(line(10.0, 20.0, 10.0, 2.0)));
        assert!(!clear(line(10.0, 20.0, 10.0, 2.001)));
        assert!(over(2.001, 0.1).iter().any(|s| !clear(*s)));
    }

    /// A curve of 2000 pieces up y = x and as many segments 1 mm above it: each is near the box of a
    /// few pieces only, so all of them are told apart within the budget. A segment 0.009 above the
    /// middle of the curve is 0.0064 from it, nearer than twice 0.005.
    #[test]
    fn many_segments_keep_clear_of_a_curve_of_many_pieces() {
        let up = |k: i32, by: f64| {
            let (from, to) = (f64::from(k), f64::from(k + 1));
            line(from, from + by, to, to + by)
        };
        let curve: Vec<Seg2> = (0..2000).map(|k| up(k, 0.0)).collect();
        let mut above: Vec<Seg2> = (0..2000).map(|k| up(k, 1.0)).collect();
        assert!(keeps_clear(&above, &curve, 0.005));
        above.push(up(1000, 0.009));
        assert!(!keeps_clear(&above, &curve, 0.005));
        assert!(keeps_clear(&above, &[], 0.005));
    }

    #[test]
    fn a_side_drawn_twice_does_not_part_at_its_corner() {
        let corner = Vec2::new(0.0, 0.0);
        let (up, down) = (line(0.0, 0.0, 0.0, 9.0), line(0.0, 0.0, 0.0, -9.0));
        let again = line(0.0, 0.001, 0.002, 9.0);
        assert!(part_clearly(corner, &[&[up], &[down]], 0.005));
        assert!(!part_clearly(corner, &[&[up], &[down], &[again]], 0.005));
        // Away from the corner it is nobody's business here.
        assert!(part_clearly(Vec2::new(5.0, 5.0), &[&[up], &[again]], 0.005));
    }
}
