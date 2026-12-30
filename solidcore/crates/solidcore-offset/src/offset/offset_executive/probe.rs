//! Lines on stderr that say which try of a shell with a wall of 20 ran, why it was refused, and
//! which edges of the refused body are not manifold. For one look at one part; not to be merged.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::error::Result;
use crate::topology::brep::{p1 as bp1, p2 as bp2};
use crate::topology::{edge, vertex, Brep};

/// The most lines printed in one process.
const MOST: usize = 140;
/// The most edges named for one body.
const EDGES: usize = 8;

static ON: AtomicBool = AtomicBool::new(false);
static PRINTED: AtomicUsize = AtomicUsize::new(0);

/// Prints from here on where the shell's offset distance is -20.
pub(super) fn watch(distance: f64) {
    ON.store((distance + 20.0).abs() < 1e-9, Ordering::Relaxed);
}

/// One line.
#[allow(clippy::print_stderr)]
pub(super) fn line(text: &str) {
    if ON.load(Ordering::Relaxed) && PRINTED.fetch_add(1, Ordering::Relaxed) < MOST {
        eprintln!("PROBE {text}");
    }
}

/// How a try ended.
pub(super) fn tried<T>(what: &str, made: &Result<T>) {
    match made {
        Ok(_) => line(&format!("{what}: built")),
        Err(e) => line(&format!("{what}: refused: {e}")),
    }
}

/// What keeps `b` from being a manifold solid: its regions, and its edges without two faces, each
/// with its ends, its length from end to end, and its faces.
pub(super) fn body(site: &str, b: &Brep) {
    if ON.load(Ordering::Relaxed) {
        if let Err(e) = describe(site, b) {
            line(&format!("{site}: could not be read: {e}"));
        }
    }
}

fn describe(site: &str, b: &Brep) -> Result<()> {
    let edges = bp1::edges(b, None)?;
    let mut odd = Vec::new();
    for &e in &edges {
        if !edge::is_manifold(b, e)? {
            odd.push(e);
        }
    }
    line(&format!(
        "{site}: regions {}, faces {}, edges {}, lone vertices {}, edges not manifold {}",
        b.regions().iter().count(),
        bp1::num_faces(b),
        edges.len(),
        bp2::shell_vertices(b, None)?.len(),
        odd.len(),
    ));
    for &e in odd.iter().take(EDGES) {
        let (from, to) = edge::start_end_vertices(b, e)?;
        let mut ends = Vec::new();
        let mut around = Vec::new();
        for v in [from, to].into_iter().flatten() {
            ends.push(vertex::point(b, v)?);
            around.push((v, vertex::faces(b, v)?));
        }
        let apart = match ends.as_slice() {
            [a, z] => a.distance(*z),
            _ => 0.0,
        };
        line(&format!(
            "  {e:?}: uses {}, faces {:?}, ends {apart:.6} apart, at {ends:.6?}",
            b.edge(e)?.edgeuses.len(),
            edge::faces(b, e, None)?,
        ));
        line(&format!("    faces at its vertices: {around:?}"));
    }
    Ok(())
}
