//! The router's hole stacks ([`solidcraft_kernel_api::HoleStacks`]).

use solidcore_record::brep::Brep;
use solidcore_record::hole_stacks::{Options, Stacks};
use solidcraft_kernel_api::hole_stacks::{Finding, HoleStacksRefused, RoundHole};
use solidcraft_kernel_api::{HoleStacks, OpKind};

use super::{Which, which};
use crate::backend::Solidcore;

/// The hole stacks among `records`: every set of coaxial holes through two or more touching
/// bodies, and the holes in no stack, shaped by `o`.
///
/// # Errors
/// The kernel's refusal, in its words.
pub fn hole_stacks(records: &[&Brep], o: &Options) -> Result<Stacks, HoleStacksRefused> {
    match which(OpKind::HoleStacks) {
        Which::Solidcore => Solidcore.hole_stacks(records, o),
    }
}

/// The print bridges of `record` for layers stacked along `direction`: the steps with a smaller
/// hole continuing upward, and the roofs of horizontal holes, each with the floor to print there.
///
/// # Errors
/// The kernel's refusal, in its words.
pub fn print_bridges(record: &Brep, direction: [f64; 3]) -> Result<Vec<Finding>, HoleStacksRefused> {
    match which(OpKind::HoleStacks) {
        Which::Solidcore => Solidcore.print_bridges(record, direction),
    }
}

/// The round hole of a wall: a cylinder through `point` along the unit `axis`, bounded by rims at
/// `span[0]` and `span[1]` along it. `open` says whether a point on the axis at a rim lies outside the
/// body; the entry is the open rim (of a through hole, the one nearer the top along `up`).
/// `None` when the wall is no hole's.
#[must_use]
pub fn round_hole(
    point: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    span: [f64; 2],
    up: [f64; 3],
    open: &dyn Fn([f64; 3]) -> bool,
) -> Option<RoundHole> {
    match which(OpKind::HoleStacks) {
        Which::Solidcore => Solidcore.round_hole(point, axis, radius, span, up, open),
    }
}

/// Two unit vectors across `dir`, square to it and to each other (`dir` need not be a unit).
#[must_use]
pub fn perpendicular_pair(dir: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    match which(OpKind::HoleStacks) {
        Which::Solidcore => Solidcore.perpendicular_pair(dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcore_record::Vec3;

    #[test]
    fn routed_hole_stacks_are_solidcores() {
        let a = crate::box_solid(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 2.0)).unwrap();
        let b = crate::box_solid(Vec3::new(0.0, 0.0, 2.0), Vec3::new(10.0, 10.0, 4.0)).unwrap();
        let records = [a.record(), b.record()];
        let o = Options { touching: 0.1, axis_tolerance: 0.01, slots: true, diameters: Vec::new() };
        let routed = hole_stacks(&records, &o).unwrap();
        assert_eq!(routed, solidcore_ops::hole_stacks::hole_stacks(&records, &o).unwrap());
        assert!(routed.stacks.is_empty() && routed.lone.is_empty(), "two plain blocks have no holes: {routed:?}");
    }
}
