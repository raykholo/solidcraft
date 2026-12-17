//! Run-on step corners: separate Ends on the face between two sections.
//!
//! For straight edges between planes, the rails on their common support are parallel.
//! Each End is built on the original body. Convex Ends remove material, so their joint
//! result is the intersection of those bodies; concave Ends add material and take the
//! union. The boolean trims the end ribs and the intervening face together, including
//! crossings of the ribs on that face. No mitre or rail crossing is invented.
//!
//! Deviations: native construction, no recursion.

use crate::blend::blend_corner::mixed::leaving;
use crate::blend::fillet_solver::p5::is_concave_edge;
use crate::curve::curve::CurveKind;
use crate::error::Result;
use crate::kernel::Kernel;
use crate::nurbs::math::gamma;
use crate::surface::surface::SurfaceKind;
use crate::topology::{edge, vertex, Brep, EdgeId};

/// Groups whose ordinary corners stay together, separated at run-on steps.
pub struct StepEnds {
    /// Positions in the caller's selection, each built on the original body.
    pub groups: Vec<Vec<usize>>,
    /// Concave Ends add material; convex Ends remove it.
    pub concave: bool,
}

/// Plan straight run-on edges with planar supports. Other corners retain their joint
/// construction. Classification runs on a rollback so filling trims changes no input.
///
/// # Errors
/// Cancellation and failures reading or classifying the original topology.
pub fn plan(k: &Kernel, b: &mut Brep, picked: &[EdgeId]) -> Result<Option<StepEnds>> {
    const OP: &str = "blend::blend_corner::step_ends::plan";
    if picked.len() < 2 {
        return Ok(None);
    }
    let mut steps = Vec::new();
    let mut ordinary = Vec::new();
    for (i, &a) in picked.iter().enumerate() {
        k.check_cancelled(OP)?;
        for (j, &z) in picked.iter().enumerate().take(i) {
            for v in [edge::start_vertex(b, a)?, edge::end_vertex(b, a)?]
                .into_iter()
                .flatten()
            {
                if edge::start_vertex(b, z)? != Some(v) && edge::end_vertex(b, z)? != Some(v) {
                    continue;
                }
                let incident = vertex::edges(b, v, None)?;
                let faces = vertex::faces(b, v)?;
                let af = edge::faces(b, a, None)?;
                let zf = edge::faces(b, z, None)?;
                let mut planar = true;
                for &f in &faces {
                    planar &= b
                        .face(f)?
                        .surface
                        .as_ref()
                        .is_some_and(|s| matches!(s.kind(), SurfaceKind::Plane(_)));
                }
                let mut straight = true;
                for e in [a, z] {
                    straight &=
                        edge::curve(b, e)?.is_some_and(|c| matches!(c.kind(), CurveKind::Line(_)));
                }
                let run_on = if incident.len() == 4
                    && faces.len() == 4
                    && planar
                    && straight
                    && af.iter().filter(|f| zf.contains(f)).count() == 1
                {
                    let u = leaving(k, b, a, v, OP)?;
                    let w = leaving(k, b, z, v, OP)?;
                    u.dot(w) < 0.0 && (u + w).length() <= gamma(64)
                } else {
                    false
                };
                if run_on {
                    steps.push([i, j]);
                } else {
                    ordinary.push([i, j]);
                }
            }
        }
    }
    if steps.is_empty() {
        return Ok(None);
    }
    // Other selected corners retain their ordinary joint construction.
    let mut component: Vec<usize> = (0..picked.len()).collect();
    for [i, j] in ordinary {
        let (Some(&ci), Some(&cj)) = (component.get(i), component.get(j)) else {
            return Ok(None);
        };
        for c in &mut component {
            if *c == ci {
                *c = cj;
            }
        }
    }
    if steps
        .iter()
        .any(|[i, j]| component.get(*i) == component.get(*j))
    {
        return Ok(None);
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, &c) in component.iter().enumerate() {
        if component.iter().take(i).any(|&old| old == c) {
            continue;
        }
        groups.push(
            component
                .iter()
                .enumerate()
                .filter_map(|(j, &d)| (c == d).then_some(j))
                .collect(),
        );
    }
    let sign = b.with_rollback_untouched(
        |b| {
            let mut sign = None;
            for &e in picked {
                let concave = is_concave_edge(k, b, e)?;
                if sign.is_some_and(|s| s != concave) {
                    return Ok(None);
                }
                sign = Some(concave);
            }
            Ok(sign)
        },
        |_| false,
    )?;
    Ok(sign.map(|concave| StepEnds { groups, concave }))
}
