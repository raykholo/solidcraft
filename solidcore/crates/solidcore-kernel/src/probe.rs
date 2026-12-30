//! Probe for tangency-labs/solidcraft#38726, never to be merged: prints when `SC38726` is set.
#![allow(missing_docs)]

use crate::boolean::wall_strips::cylinder;
use crate::kernel::Kernel;
use crate::topology::{edge, Brep, EdgeId};

/// Whether the probe prints.
#[must_use]
pub fn on() -> bool {
    true
}

/// Prints an edge: its curve's ends and middle, tolerance, vertices, uses and faces, and how far
/// its points lie off each cylinder of its faces.
pub fn edge(k: &Kernel, b: &Brep, e: EdgeId, what: &str) {
    if !on() {
        return;
    }
    let Ok(record) = b.edge(e) else {
        eprintln!("  {what} {e:?}: gone");
        return;
    };
    let at = |t: f64| {
        record
            .curve
            .as_ref()
            .and_then(|c| c.evaluate_point(k, record.interval.evaluate(t)).ok())
    };
    let faces = edge::faces(b, e, None).unwrap_or_default();
    eprintln!(
        "  {what} {e:?}: tol {:e}, ends {:?}, uses {}, faces {faces:?}\n    at 0 {:?}\n    at 0.5 {:?}\n    at 1 {:?}",
        record.tolerance,
        edge::start_end_vertices(b, e),
        record.edgeuses.len(),
        at(0.0),
        at(0.5),
        at(1.0),
    );
    for f in faces {
        if let Ok(Some(wall)) = cylinder(b, f) {
            let off: Vec<String> = (0..=11)
                .filter_map(|i| at(f64::from(i) / 11.0))
                .map(|p| format!("{:.2e}", wall.off_axis(p) - wall.radius))
                .collect();
            eprintln!("    off {f:?} (radius {}): {off:?}", wall.radius);
        }
    }
}
