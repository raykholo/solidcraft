//! A flat face translated together with its smooth curved neighbours, keeping the topology.
//!
//! A curvature blend imported as a spline has no recoverable fillet radius, but translating
//! its surface preserves its section exactly. No reconstruction is needed when its other
//! boundaries slide on walls parallel to the move. The same construction carries circular
//! fillets cut by slots or notches (solidcraft#38382).
//!
//! Smooth curved neighbours join the moving group by a whole-edge tangency certificate,
//! including pieces separated by seams. Planes stay on their supports, as do cylinders along
//! the move. Every other face near the swept region must be such an invariant wall (`clear`),
//! and every edge from a moving vertex into the rest must be a straight line along the move
//! that does not close or reverse (`planned`). These conditions work both inward and outward:
//! the translated group and the unchanged walls bound the same part with its flat at the new
//! height. Anything outside this construction is left to the caller's general local operation.
//!
//! Upstream: none. The face walk visits at most the body's number of faces and polls cancellation.

use super::{face_across, face_edges, holes, OP, TANGENCY_TOL_DEG};
use crate::curve::curve::Curve;
use crate::error::{EntityRef, Result};
use crate::geom::axis2_placement::Axis2Placement;
use crate::geom::extent1d::Extent1d;
use crate::geom::extent3d::Extent3d;
use crate::geom::tol::leans_within;
use crate::geom::vector3d::Vec3;
use crate::kernel::Kernel;
use crate::nurbs::b_spline_curve::BSplineCurve;
use crate::offset::offset_executive::consumed;
use crate::query::face::p1::proved_face_box;
use crate::query::tangent_edge::{prove_tangency, Tangency};
use crate::surface::extend::{round_the_axis, Continuity};
use crate::surface::side::BoxSide;
use crate::surface::surface::{Surface, SurfaceKind};
use crate::topology::brep::p2::{brep_ref, replace_surface, OldSurface};
use crate::topology::brep::p3::with_kernel_callbacks;
use crate::topology::{edge, vertex, Brep, EdgeId, FaceId, VertexId};
use std::collections::BTreeSet;

/// The geometry a slide gives the body, all made before the body is touched.
struct Slide {
    /// The moved vertices, each with its new place.
    points: Vec<(VertexId, Vec3)>,
    /// The moved edges, each with its moved curve and its interval on it.
    moved: Vec<(EdgeId, Curve, Extent1d)>,
    /// The edges drawn along the move to moved vertices, each with its new line.
    drawn: Vec<(EdgeId, Curve)>,
    /// The moved faces with their moved surfaces, and the walls beside them with theirs.
    surfaces: Vec<(FaceId, Surface)>,
}

/// Translates the flat face `picked` of `b` by the part of `by` along its normal, together
/// with its smooth curved neighbours (module docs), without changing the topology. Returns
/// `false`, with `b` as it came in, where the face is no plane, the move is unresolved, there
/// is no curved neighbour to carry, an edge cannot slide, or another face obstructs the move.
/// The caller checks the body made.
///
/// # Errors
/// Cancellation; those of the tangency certificates, copies and walls' continuation, with
/// `b` as it came in; those of the edit, with `b` part way through it.
pub fn slide_with_tangent_faces(
    k: &mut Kernel,
    b: &mut Brep,
    picked: FaceId,
    by: Vec3,
) -> Result<bool> {
    let tol = b.tolerance();
    let Some(plane) = consumed::plane(b, picked)? else {
        return Ok(false);
    };
    let signed = plane.normal.dot(by);
    eprintln!("DIAG slide picked={picked:?} signed={signed} tol={tol}");
    if !signed.is_finite() || signed.abs() <= tol {
        return Ok(false);
    }
    let along = plane.normal * signed.signum();
    let reach = signed.abs();
    let moving = with_tangent_faces(k, b, picked, along, reach, tol)?;
    eprintln!("DIAG slide moving={moving:?}");
    if moving.len() < 2 {
        return Ok(false);
    }
    let clear = clear(k, b, &moving, along, reach, tol)?;
    eprintln!("DIAG slide clear={clear}");
    if !clear {
        return Ok(false);
    }
    let planned = planned(k, b, &moving, along, reach, tol)?;
    eprintln!("DIAG slide planned={}", planned.is_some());
    let Some(slide) = planned else {
        return Ok(false);
    };
    let editing = b.editing_enabled();
    b.set_editing_enabled(true);
    let made = apply(k, b, slide);
    eprintln!("DIAG slide applied={made:?}");
    b.set_editing_enabled(editing);
    made?;
    b.refresh_cached_topology();
    Ok(true)
}

/// `picked` and the curved faces smoothly joined to it, stopping at invariant walls and
/// planes. A spline's whole-edge tangency is proved by the existing normal-field enclosure,
/// not guessed from a few points or from fillet provenance. Split patches join through their
/// smooth seams too. No more than the body's number of faces can join the group.
fn with_tangent_faces(
    k: &Kernel,
    b: &mut Brep,
    picked: FaceId,
    along: Vec3,
    reach: f64,
    tol: f64,
) -> Result<Vec<FaceId>> {
    let mut moving = vec![picked];
    for next in 0..b.face_list().len() {
        k.check_cancelled(OP)?;
        let Some(&f) = moving.get(next) else {
            break;
        };
        for e in face_edges(b, f)? {
            k.check_cancelled(OP)?;
            if !edge::is_manifold(b, e)? {
                continue;
            }
            let Some(beside) = face_across(b, e, f)? else {
                continue;
            };
            if moving.contains(&beside)
                || is_upright(k, b, beside, along, reach, tol)?
                || b.face(beside)?
                    .surface
                    .as_ref()
                    .is_none_or(|s| matches!(s.kind(), SurfaceKind::Plane(_)))
            {
                continue;
            }
            // The certificate reads both uses' pcurves; make them if the body lacks them.
            let _ = edge::uv_trim_curve_of_surface(k, b, e, Some(f))?;
            let _ = edge::uv_trim_curve_of_surface(k, b, e, Some(beside))?;
            let tangent =
                prove_tangency(k, b, e, TANGENCY_TOL_DEG * (crate::math::PI / 180.0))?;
            eprintln!("DIAG slide edge={e:?} from={f:?} beside={beside:?} tangent={tangent:?}");
            if matches!(tangent, Some(Tangency::Tangent)) {
                moving.push(beside);
            }
        }
    }
    Ok(moving)
}

/// Whether face `f` is a plane or an exact cylinder parallel to the unit vector `along`, near
/// enough that a point of it moved `reach` along the vector stays within `tol` of its surface.
fn is_upright(k: &Kernel, b: &Brep, f: FaceId, along: Vec3, reach: f64, tol: f64) -> Result<bool> {
    if let Some(p) = consumed::plane(b, f)? {
        return Ok(leans_within(p.normal.dot(along), reach, tol));
    }
    Ok(holes::cylinder_of(k, b, f, tol)?
        .is_some_and(|c| leans_within(c.axis.cross(along).length(), reach, tol)))
}

/// Whether every face of `b` but the faces `moving` either is parallel to the move
/// ([`is_upright`]) or stays clear of the space they sweep: its box ([`proved_face_box`]) apart
/// from the box of each of them over the whole move. A face with no proved box is not clear.
fn clear(
    k: &Kernel,
    b: &Brep,
    moving: &[FaceId],
    along: Vec3,
    reach: f64,
    tol: f64,
) -> Result<bool> {
    let mut scratch = None;
    let mut swept: Vec<Extent3d> = Vec::new();
    for &f in moving {
        let Some(at) = proved_face_box(k, b, f, &mut scratch)? else {
            return Ok(false);
        };
        let mut whole = at;
        for p in at.corners() {
            whole.add_point(p + along * reach);
        }
        swept.push(whole);
    }
    for &f in b.face_list() {
        k.check_cancelled(OP)?;
        if moving.contains(&f) || is_upright(k, b, f, along, reach, tol)? {
            continue;
        }
        let Some(at) = proved_face_box(k, b, f, &mut scratch)? else {
            return Ok(false);
        };
        if !swept.iter().all(|s| s.are_disjoint(&at, tol)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The new geometry of the faces `moving` moved `reach` along the unit vector `along`, and of the
/// edges and walls that follow them, or `None` where an edge from a moved vertex is no straight
/// line along the move or would end at or past its other end. Each endpoint follows its own
/// membership in the moved vertices, including an edge between two of them on unmoved walls.
fn planned(
    k: &Kernel,
    b: &Brep,
    moving: &[FaceId],
    along: Vec3,
    reach: f64,
    tol: f64,
) -> Result<Option<Slide>> {
    let by = along * reach;
    let mut place = Axis2Placement::IDENTITY;
    place.set_origin(by);

    let mut edges: BTreeSet<EdgeId> = BTreeSet::new();
    for &f in moving {
        edges.extend(face_edges(b, f)?);
    }
    let mut moved = Vec::new();
    let mut vertices: BTreeSet<VertexId> = BTreeSet::new();
    let mut beside: BTreeSet<FaceId> = BTreeSet::new();
    for &e in &edges {
        let (Some(curve), (Some(start), Some(end))) =
            (edge::curve(b, e)?, edge::start_end_vertices(b, e)?)
        else {
            return Ok(None);
        };
        if !edge::is_manifold(b, e)? {
            return Ok(None);
        }
        let mut curve = curve.copy(k)?;
        curve.transform(k, &place, None)?;
        moved.push((e, curve, edge::interval(b, e)?));
        vertices.extend([start, end]);
        beside.extend(edge::faces(b, e, None)?);
    }

    let mut sides: BTreeSet<EdgeId> = BTreeSet::new();
    let mut points = Vec::new();
    for &v in &vertices {
        points.push((v, vertex::point(b, v)? + by));
        sides.extend(vertex::edges(b, v, None)?);
    }
    let mut drawn = Vec::new();
    let mut growing: BTreeSet<FaceId> = BTreeSet::new();
    for &e in sides.difference(&edges) {
        let (Some(curve), (Some(start), Some(end))) =
            (edge::curve(b, e)?, edge::start_end_vertices(b, e)?)
        else {
            return Ok(None);
        };
        let starts = vertices.contains(&start);
        let ends = vertices.contains(&end);
        if (!starts && !ends) || !curve.is_linear(k, tol, false)?.linear {
            return Ok(None);
        }
        let (from, to) = (vertex::point(b, start)?, vertex::point(b, end)?);
        let new_from = if starts { from + by } else { from };
        let new_to = if ends { to + by } else { to };
        let (old, new) = (to - from, new_to - new_from);
        let (length, new_length) = (old.length(), new.length());
        // how far the edge stands off the move's direction over its own length
        if length <= tol
            || new_length <= tol
            || old.dot(new) <= 0.0
            || old.cross(along).length() > tol
            || new.cross(along).length() > tol
        {
            return Ok(None);
        }
        let line = BSplineCurve::create_line_segment(3, new_from, new_to)?;
        drawn.push((e, Curve::from(line)));
        let faces = edge::faces(b, e, None)?;
        // A cut can leave a wall between the flat and its fillet with every vertex moving.
        // Its side edge then translates without growing, but its surface's finite domain
        // still has to reach the translated boundary (as do the walls beside that edge).
        if (starts && ends) || new_length > length {
            growing.extend(faces.iter().copied());
        }
        beside.extend(faces);
    }

    let mut surfaces = Vec::new();
    for &f in moving {
        let Some(surface) = b.face(f)?.surface.as_ref() else {
            return Ok(None);
        };
        let mut surface = surface.copy(k)?;
        surface.transform(k, &place, None)?;
        surfaces.push((f, surface));
    }
    for &f in beside.iter().filter(|f| !moving.contains(f)) {
        let Some(surface) = b.face(f)?.surface.as_ref() else {
            return Ok(None);
        };
        if !growing.contains(&f) {
            surfaces.push((f, surface.copy(k)?));
            continue;
        }
        // a cylinder grows along its rulings, not round its axis
        let ends: Vec<BoxSide> = BoxSide::ALL
            .into_iter()
            .filter(|&s| round_the_axis(surface, s) != Some(true))
            .collect();
        let grown = surface.extended_sides(k, &ends, Continuity::Natural, reach)?;
        if grown.source + grown.extension > tol {
            return Ok(None);
        }
        surfaces.push((f, grown.surface));
    }
    Ok(Some(Slide {
        points,
        moved,
        drawn,
        surfaces,
    }))
}

/// Gives `b` the geometry of `slide`: the vertices, then the edges, whose UV curves go with their
/// old 3D curves, then the surfaces, on which the UV curves are made again.
fn apply(k: &mut Kernel, b: &mut Brep, slide: Slide) -> Result<()> {
    let Slide {
        points,
        moved,
        drawn,
        surfaces,
    } = slide;
    let mut edited: Vec<EdgeId> = Vec::new();
    with_kernel_callbacks(k, b, |_k, b, env| {
        for (v, point) in points {
            let key_of = env.key_of;
            vertex::set_point(
                b,
                v,
                point,
                env.records,
                env.attributes,
                env.context.as_deref_mut(),
                key_of(EntityRef::Vertex(v)),
                &|vu| key_of(EntityRef::Vertexuse(vu)),
            )?;
        }
        for (e, curve, interval) in moved {
            edge::replace_3d_curve(b, e, Some(curve), env)?;
            edge::set_interval(b, e, &interval)?;
            edited.push(e);
        }
        for (e, line) in drawn {
            edge::replace_3d_curve(b, e, Some(line), env)?;
            edited.push(e);
        }
        Ok(())
    })?;
    for &e in &edited {
        // the edit names a curve's owner by its own identity: back to the body's
        let owner = b.owner_identity(EntityRef::Edge(e));
        let body = brep_ref(b);
        if let Some(c) = b.edge_mut(e)?.curve.as_mut() {
            let _ = c.set_owner(Some(owner), Some(body));
        }
    }
    with_kernel_callbacks(k, b, |k, b, env| {
        for (f, surface) in surfaces {
            let face_ref = (env.key_of)(EntityRef::Face(f));
            replace_surface(k, b, env, f, surface, face_ref, OldSurface::Delete, true)?;
        }
        Ok(())
    })
}
