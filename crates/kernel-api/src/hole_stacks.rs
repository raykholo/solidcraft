//! Hole stacks ([`HoleStacks`]): the places a rivet, bolt or pin can pass through two or more
//! touching bodies, read from their records' exact faces. The options and the answer are the
//! record's (`solidcore_record::hole_stacks`).

use solidcore_record::brep::Brep;
pub use solidcore_record::hole_stacks::{Options, Stacks};
pub use solidcore_record::print_bridges::{Finding, Kind};
pub use solidcore_record::round_hole::RoundHole;

use crate::Backend;

/// A hole-stack query the kernel refuses, in its words: more holes than one call answers, or too
/// many nearly coaxial holes to compare.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct HoleStacksRefused(pub String);

/// The hole stacks of one kernel ([`crate::OpKind::HoleStacks`]).
pub trait HoleStacks: Backend {
    /// The hole stacks among `records`: every set of coaxial holes through two or more touching
    /// bodies, and the holes in no stack, shaped by `o`.
    fn hole_stacks(&self, records: &[&Brep], o: &Options) -> Result<Stacks, HoleStacksRefused>;

    /// The overhangs of `record` that want a one-layer floor when its layers stack along
    /// `direction`: steps with a smaller hole continuing upward, and the roofs of horizontal
    /// holes, in face order (`solidcore_record::print_bridges`).
    fn print_bridges(&self, record: &Brep, direction: [f64; 3]) -> Result<Vec<Finding>, HoleStacksRefused>;

    /// The round hole of a wall: a cylinder through `point` along the unit `axis`, bounded by
    /// rims at `span[0]` and `span[1]` along it. `open` says whether a point on the axis at a rim lies
    /// outside the body; the entry is the open rim (of a through hole, the one nearer the top
    /// along `up`). `None` when the wall is no hole's.
    fn round_hole(
        &self,
        point: [f64; 3],
        axis: [f64; 3],
        radius: f64,
        span: [f64; 2],
        up: [f64; 3],
        open: &dyn Fn([f64; 3]) -> bool,
    ) -> Option<RoundHole>;

    /// Two unit vectors across `dir`, square to it and to each other (`dir` need not be a unit).
    fn perpendicular_pair(&self, dir: [f64; 3]) -> ([f64; 3], [f64; 3]);
}
