//! The entry of a round hole, and two directions across its axis ([`round_hole`],
//! [`perpendicular_pair`]). The kernel decides ([`solidcore::eval::round_hole`]); nothing here
//! computes: it carries plain arrays in and out.

use solidcore::eval::round_hole as k;
use solidcore::Vec3 as K;
use solidcore_record::round_hole::RoundHole;

fn kv(p: [f64; 3]) -> K {
    K::new(p[0], p[1], p[2])
}

fn arr(v: K) -> [f64; 3] {
    [v.x, v.y, v.z]
}

/// The round hole of a wall: a cylinder through `point` along the unit `axis`, bounded by rims
/// at `span[0]` and `span[1]` along it. `open` says whether a point on the axis at a rim lies outside
/// the body; the entry is the open rim (of a through hole, the one nearer the top along `up`).
/// `None` when the wall is no hole's (a radius or length too small, neither end open).
#[must_use]
pub fn round_hole(
    point: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    span: [f64; 2],
    up: [f64; 3],
    open: &dyn Fn([f64; 3]) -> bool,
) -> Option<RoundHole> {
    let h = k::round_hole(kv(point), kv(axis), radius, span[0], span[1], kv(up), &|p| open(arr(p)))?;
    Some(RoundHole {
        entry: arr(h.entry),
        inward: arr(h.inward),
        radius: h.radius,
        length: h.length,
    })
}

/// Two unit vectors across `dir`, square to it and to each other (`dir` need not be a unit).
#[must_use]
pub fn perpendicular_pair(dir: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let (u, v) = k::perpendicular_pair(kv(dir));
    (arr(u), arr(v))
}
