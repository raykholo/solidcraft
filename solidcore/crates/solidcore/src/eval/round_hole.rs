//! The entry of a round hole, and a pair of directions across its axis: what the hole process
//! reads off a hole wall the caller has already found (an internal cylinder between two circular
//! rims). Which end of the wall opens onto the outside is the caller's answer to a point test;
//! everything else is decided here.
//!
//! Not upstream: SolidCraft's hole process (MIT OR Apache-2.0).
//!
//! Deviations: none (no upstream counterpart). No recursion.

use super::vec::VecExt;
use crate::math::Vec3;

/// The smallest radius, and the shortest length, of a hole read.
const MIN: f64 = 1e-6;

/// A round hole as read off its wall: where it is entered, which way it goes in and how big it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundHole {
    /// The centre of the entry rim.
    pub entry: Vec3,
    /// The unit direction from the entry into the hole.
    pub inward: Vec3,
    /// The hole's radius.
    pub radius: f64,
    /// The hole's length along its axis.
    pub length: f64,
}

/// The round hole of a wall: a cylinder whose axis passes through `point` along the unit `axis`,
/// bounded by rims at `start` and `end` along it. The entry is the rim `open` calls open (a
/// point on the axis there lies outside the body); of a through hole (both open), the one nearer
/// the top along `up`. `None` when the radius or the length is no hole's, or neither end is open.
#[must_use]
pub fn round_hole(
    point: Vec3,
    axis: Vec3,
    radius: f64,
    start: f64,
    end: f64,
    up: Vec3,
    open: &dyn Fn(Vec3) -> bool,
) -> Option<RoundHole> {
    if !(radius.is_finite() && radius > MIN) || !(end - start > MIN) {
        return None;
    }
    let (low, high) = (point + axis * start, point + axis * end);
    let from_low = match (open(low), open(high)) {
        (false, false) => return None,
        (true, false) => true,
        (false, true) => false,
        (true, true) => low.dot(up) >= high.dot(up),
    };
    let (entry, inward) = if from_low { (low, axis) } else { (high, -axis) };
    Some(RoundHole {
        entry,
        inward,
        radius,
        length: end - start,
    })
}

/// Two unit vectors across `dir`, square to it and to each other (`dir` need not be a unit).
#[must_use]
pub fn perpendicular_pair(dir: Vec3) -> (Vec3, Vec3) {
    let helper = if dir.x.abs() < 0.9 {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let u = dir
        .cross(helper)
        .normalized()
        .unwrap_or(Vec3::new(0.0, 0.0, 1.0));
    let v = dir.cross(u).normalized().unwrap_or(Vec3::new(0.0, 1.0, 0.0));
    (u, v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_through_hole_is_entered_from_the_top() {
        let z = Vec3::new(0.0, 0.0, 1.0);
        let h = round_hole(Vec3::new(0.0, 0.0, 0.0), z, 2.0, 0.0, 5.0, z, &|_| true).expect("a hole");
        assert_eq!(h.entry, Vec3::new(0.0, 0.0, 5.0));
        assert_eq!(h.inward, Vec3::new(0.0, 0.0, -1.0));
        assert_eq!(h.length, 5.0);
    }

    #[test]
    fn a_closed_wall_is_no_hole() {
        let z = Vec3::new(0.0, 0.0, 1.0);
        assert!(round_hole(Vec3::new(0.0, 0.0, 0.0), z, 2.0, 0.0, 5.0, z, &|_| false).is_none());
        assert!(round_hole(Vec3::new(0.0, 0.0, 0.0), z, 0.0, 0.0, 5.0, z, &|_| true).is_none());
    }

    #[test]
    fn the_pair_is_square_to_the_axis_and_to_itself() {
        let (u, v) = perpendicular_pair(Vec3::new(0.0, 0.0, 3.0));
        assert!(u.dot(v).abs() < 1e-12 && u.dot(Vec3::new(0.0, 0.0, 1.0)).abs() < 1e-12);
        assert!((u.len() - 1.0).abs() < 1e-12 && (v.len() - 1.0).abs() < 1e-12);
    }
}
