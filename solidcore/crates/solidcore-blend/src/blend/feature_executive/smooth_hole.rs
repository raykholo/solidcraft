//! Closing a hole that interrupts straight smooth edges between analytic supports.
//!
//! The missing seam is the continuation of its two surviving segments, not a transverse
//! intersection of the tangent supports. Replace each open notch in a support by that seam;
//! a mouth wholly inside a support simply loses its inner loop. All other trims and surface
//! definitions stay. Only paired seams between the same two supports are accepted.
//!
//! Deviations: none (no upstream counterpart). No recursion.

use super::{copy_faces_carrying, new_brep, stitch_and_orient, Feature};
use crate::curve::curve::Curve;
use crate::error::{Result, SolidError};
use crate::kernel::Kernel;
use crate::mass::integrator::properties::{brep_volume_default, region_material};
use crate::math::Point3;
use crate::nurbs::b_spline_curve_n_lib::TrimMode;
use crate::nurbs::b_spline_surface_n_lib::p2::OrientType;
use crate::primitive::api_curves::create_line_segment;
use crate::query::api_queries::brep_is_manifold_solid;
use crate::query::tangent_edge::{tangent_all_along, Tangency};
use crate::surface::implicit::{curve_off_bound, AnalyticSupport};
use crate::topology::brep::p2::ArenaNotifyState;
use crate::topology::brep::p7::{make_face_with_curves, FaceCurvesInput};
use crate::topology::brep::trim_extend::is_straight;
use crate::topology::brep::validation::assert_valid;
use crate::topology::edgeuse::p1 as eu;
use crate::topology::face::p2 as fp;
use crate::topology::{edge, loopuse, Brep, EdgeId, FaceId};
use crate::EntityRef;
use std::collections::{BTreeMap, BTreeSet};

const OP: &str = "blend::feature_executive::close_smooth_hole";

fn refused(why: &'static str) -> SolidError {
    SolidError::invalid_input(OP, why)
}

struct Use {
    edge: EdgeId,
    curve: Curve,
    orientation: OrientType,
    start: Point3,
    end: Point3,
}

struct Seam {
    face: FaceId,
    other: FaceId,
    start: Point3,
    end: Point3,
}

/// The material on the positive and negative sides of the unchanged surface definition.
fn material_sides(b: &Brep, f: FaceId) -> Result<[bool; 2]> {
    let [a, z] = fp::face_side_regions(b, f)?;
    let a = a.ok_or_else(|| refused("a retained face has no region on one side"))?;
    let z = z.ok_or_else(|| refused("a retained face has no region on the other side"))?;
    Ok([region_material(b, a)?, region_material(b, z)?])
}

/// Read oriented, trimmed curves, with the outer loop first as the face constructor needs.
fn loops(k: &Kernel, b: &Brep, f: FaceId) -> Result<Option<Vec<Vec<Use>>>> {
    let Some(fu) = fp::upward_faceuse(b, f)? else {
        return Ok(None);
    };
    let outer = fp::outer_loops(b, f)?;
    let mut all = Vec::new();
    for lu in eu::faceuse_loopuses(b, fu, false, None)? {
        let Some(lp) = loopuse::loop_(b, lu)? else {
            return Ok(None);
        };
        let mut uses = Vec::new();
        for u in loopuse::edgeuses(b, lu, None, None)? {
            let Some(e) = eu::edge(b, u)? else {
                return Ok(None);
            };
            let Some(c) = edge::curve(b, e)? else {
                return Ok(None);
            };
            let mut curve = c.copy(k)?;
            let mut interval = edge::interval(b, e)?;
            curve.trim(k, &mut interval, TrimMode::Silent)?;
            let orientation = eu::orientation(b, u)?;
            let a = curve.evaluate_point(k, interval.min())?;
            let z = curve.evaluate_point(k, interval.max())?;
            let (start, end) = if orientation == OrientType::Same {
                (a, z)
            } else {
                (z, a)
            };
            uses.push(Use {
                edge: e,
                curve,
                orientation,
                start,
                end,
            });
        }
        // A vertex loop has no oriented boundary to reconstruct.
        if uses.is_empty() {
            return Ok(None);
        }
        all.push((!outer.contains(&lp), uses));
    }
    all.sort_by_key(|(inner, _)| *inner);
    Ok(Some(all.into_iter().map(|(_, u)| u).collect()))
}

/// Prove that a missing segment continues straight smooth rails between the same supports.
fn seam(k: &Kernel, b: &mut Brep, f: FaceId, before: &Use, after: &Use) -> Result<Option<Seam>> {
    let tol = b.tolerance();
    if !is_straight(&before.curve, tol)? || !is_straight(&after.curve, tol)? {
        return Ok(None);
    }
    let Ok(direction) = (after.start - before.end).unitize() else {
        return Ok(None);
    };
    if (before.start - before.end).cross(direction).length() > tol
        || (after.end - before.end).cross(direction).length() > tol
        || (before.end - before.start).dot(direction) <= 0.0
        || (after.end - after.start).dot(direction) <= 0.0
    {
        return Ok(None);
    }
    let neighbours = |e| -> Result<Vec<FaceId>> {
        Ok(edge::faces(b, e, None)?
            .into_iter()
            .filter(|g| *g != f)
            .collect())
    };
    let a = neighbours(before.edge)?;
    let z = neighbours(after.edge)?;
    let ([other], [same]) = (a.as_slice(), z.as_slice()) else {
        return Ok(None);
    };
    if other != same {
        return Ok(None);
    }
    // Certify the WHOLE replacement segment on each support, including rounding. Straight
    // surviving rails alone are insufficient: is_straight also accepts near-straight splines.
    let chord = create_line_segment(before.end, after.start)?;
    let net = chord.base_with_nurb()?;
    for face in [f, *other] {
        let Some(support @ (AnalyticSupport::Plane { .. } | AnalyticSupport::Cylinder { .. })) =
            b.face(face)?.surface.as_ref().and_then(AnalyticSupport::of)
        else {
            return Ok(None);
        };
        if curve_off_bound(&net, &support.implicit())?.is_none_or(|bound| bound > tol) {
            return Ok(None);
        }
    }
    let within = k.tolerances.ang_tol_deg * crate::math::PI / 180.0;
    for e in [before.edge, after.edge] {
        if !matches!(tangent_all_along(k, b, e, within)?, Some(Tangency::Tangent)) {
            return Ok(None);
        }
    }
    Ok(Some(Seam {
        face: f,
        other: *other,
        start: before.end,
        end: after.start,
    }))
}

pub(super) fn close(k: &mut Kernel, base: &mut Brep, feature: &Feature) -> Result<bool> {
    // A partial strip of rounds has one boundary, not the two mouths of a cylinder.
    let [hole] = feature.faces.as_slice() else {
        return Ok(false);
    };
    if feature.loops.len() != 2
        || !matches!(
            base.face(*hole)?
                .surface
                .as_ref()
                .and_then(AnalyticSupport::of),
            Some(AnalyticSupport::Cylinder { .. })
        )
    {
        return Ok(false);
    }
    let rim: BTreeSet<_> = feature
        .loops
        .iter()
        .flat_map(|l| l.base_edges.iter().copied())
        .collect();
    let mut neighbours = BTreeSet::new();
    for &e in &rim {
        neighbours.extend(
            edge::faces(base, e, None)?
                .into_iter()
                .filter(|f| f != hole),
        );
    }
    let mut inputs = BTreeMap::new();
    let mut seams = Vec::new();
    for &f in &neighbours {
        let Some(loops) = loops(k, base, f)? else {
            return Ok(false);
        };
        let mut input = FaceCurvesInput::default();
        let mut curves = Vec::new();
        for (li, uses) in loops.into_iter().enumerate() {
            let Some(first) = uses.iter().position(|u| !rim.contains(&u.edge)) else {
                if li == 0 {
                    return Ok(false);
                }
                continue; // a complete inner mouth
            };
            // Rotate to a retained edge so a missing run cannot wrap around the iteration.
            let ordered: Vec<_> = uses
                .iter()
                .skip(first)
                .chain(uses.iter().take(first))
                .collect();
            let count_before = curves.len();
            let mut previous = *ordered
                .first()
                .ok_or_else(|| refused("a mouth without edges"))?;
            let mut gap = false;
            for &u in ordered.iter().skip(1).chain(ordered.first()) {
                if rim.contains(&u.edge) {
                    gap = true;
                    continue;
                }
                if gap {
                    let Some(join) = seam(k, base, f, previous, u)? else {
                        return Ok(false);
                    };
                    curves.push(Some(Curve::from(create_line_segment(
                        join.start, join.end,
                    )?)));
                    input.orientations.push(OrientType::Same);
                    seams.push(join);
                    gap = false;
                }
                if u.edge
                    != ordered
                        .first()
                        .ok_or_else(|| refused("a mouth without edges"))?
                        .edge
                {
                    curves.push(Some(u.curve.copy(k)?));
                    input.orientations.push(u.orientation);
                }
                previous = u;
            }
            let first_use = ordered
                .first()
                .ok_or_else(|| refused("a mouth without edges"))?;
            curves.push(Some(first_use.curve.copy(k)?));
            input.orientations.push(first_use.orientation);
            input.loops.push(curves.len() - count_before);
        }
        input.curves_3d = Some(curves);
        inputs.insert(f, input);
    }
    let tol = base.tolerance();
    if seams.is_empty()
        || seams.iter().any(|s| {
            seams
                .iter()
                .filter(|t| {
                    t.face == s.other
                        && t.other == s.face
                        && (s.start - t.end).length() <= tol
                        && (s.end - t.start).length() <= tol
                })
                .count()
                != 1
        })
    {
        return Ok(false);
    }
    let mut candidate = new_brep(k)?;
    crate::topology::brep::p2::set_tolerance(k, &mut candidate, tol, true, true)?;
    candidate.set_editing_enabled(true);
    let untouched: Vec<_> = base
        .face_list()
        .iter()
        .copied()
        .filter(|f| f != hole && !neighbours.contains(f))
        .collect();
    let (copied, whole) = copy_faces_carrying(k, base, &untouched, &mut candidate, true)?;
    if !whole || copied.len() != untouched.len() {
        return Err(refused("copying the retained faces left a face out"));
    }
    let mut retained: Vec<_> = untouched.into_iter().zip(copied).collect();
    for (f, input) in inputs {
        let original = base.face(f)?;
        let surface = original
            .surface
            .as_ref()
            .ok_or_else(|| refused("a support without a surface"))?
            .copy(k)?;
        let mut state = ArenaNotifyState::new(&candidate);
        let mut env = state.env(None);
        let region = candidate.infinite_region();
        let made = make_face_with_curves(
            k,
            &mut candidate,
            region,
            input,
            surface,
            &original.uv_domain,
            OrientType::Same,
            None,
            &|f| loopuse::notify_ref(EntityRef::Face(f)),
            &mut env,
        )?;
        let face = made
            .face
            .ok_or_else(|| refused("the continued trim made no face"))?;
        retained.push((f, face));
        for (_, attr) in base.entity_attributes(EntityRef::Face(f)) {
            if attr.behavior().is_copy() {
                candidate.add_attribute(EntityRef::Face(face), attr.make_copy())?;
            }
        }
    }
    stitch_and_orient(k, &mut candidate)?;
    candidate.refresh_cached_topology();
    // A separate component inside the old bore must not silently become a cavity in the
    // fill. Since all retained surfaces have the same parametrisation, their material sides
    // must remain the same too; do not accept a reconstruction that reverses one of them.
    for (old, new) in retained {
        if material_sides(base, old)? != material_sides(&candidate, new)? {
            return Err(refused(
                "closing the hole would change a retained face's material side",
            ));
        }
    }
    let naming = candidate.naming();
    let recorded = candidate.geometry_owner_keys().clone();
    let keys = |e| crate::topology::owner_identity_of(naming, recorded.get(&e).copied(), e);
    let filled_volume = brep_volume_default(k, &mut candidate, tol)?;
    let old_volume = brep_volume_default(k, base, tol)?;
    if !brep_is_manifold_solid(&candidate)?
        || !assert_valid(k, &mut candidate, None, 2, true, &keys)?
        || candidate.face_list().len() + 1 != base.face_list().len()
        || !filled_volume.is_finite()
        || !old_volume.is_finite()
        || old_volume <= 0.0
        || filled_volume <= old_volume
    {
        return Err(refused(
            "continuing the smooth seams did not make a valid filled hole",
        ));
    }
    *base = candidate;
    Ok(true)
}
