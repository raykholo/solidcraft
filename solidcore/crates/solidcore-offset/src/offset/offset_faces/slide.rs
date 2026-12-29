//! (not in the fork, solidcraft#38382) A flat face moved straight out together with the pieces
//! of fillet in its inside corners, or straight out or in with the curvature fillets beside it,
//! the topology as it is.
//!
//! [`OffsetFacesExecutive`](super::OffsetFacesExecutive) takes such a fillet off, moves the face
//! and puts the fillet back. A slot or a notch through the fillet can stop the first step: the
//! cut's walls end on the fillet, so without it they would have to shrink to the sharp corner,
//! which the removals do not do. Nothing has to come off, though. The faces a fillet of
//! constant section rolls on keep their angle when the flat moves along a wall that is parallel
//! to the move, so the fillet of the moved part is the old one moved with the flat, whatever cuts
//! its other sides, as long as those cuts are parallel to the move too.
//!
//! So the flat and the fillets beside it move as one, their edges and vertices with them; each
//! edge that runs from moved vertices along the move is drawn to their new places; and the
//! walls those edges bound are continued where they grow. That is the part as modelled when
//! nothing else is in the way: every other face near the space the moved faces sweep must be a
//! wall parallel to the move ([`clear`]). Then the space swept is all empty: from a point of the
//! body in it, going back against the move, the body can end only at a face that is not such a
//! wall, and that is either a moved face, which has the body behind it and not before it, or a
//! face near the space swept, which there is none of. Moved in, the same holds with the body and
//! the space outside it changed over: the space swept is all body. Anything else is left as it is,
//! for the caller to move in another way.
//!
//! **Curvature fillets** (solidcraft#43144). The section of a curvature-continuous fillet is no
//! circle, so [`identify_along`] reads no radius off it, and one read from a file has no
//! definition either: it can not be taken off and put back, and the flat left it behind on a
//! strip of wall. It is known here by what makes it a fillet ([`curvature_fillet`]): it joins the
//! flat to a wall parallel to the move, as far down the wall as in from it, and bends as they do
//! along both contact lines, by a proof over each whole line ([`g2_all_along`]). A chamfer, an arc
//! or a spline that somebody drew into the flat meets one of the two with a jump and is left to
//! the caller. No section is made again: the surface is moved as it is, on an outside corner as on
//! an inside one.

use super::{
    face_across, face_edges, holes, identify_along, rises_from, IdentifyFilletOptions, OP,
    TANGENCY_TOL_DEG,
};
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
use crate::query::same_surface::{same_surface, Analytic};
use crate::query::tangent_edge::{g2_all_along, G2};
use crate::surface::extend::{round_the_axis, Continuity};
use crate::surface::implicit::Implicit;
use crate::surface::recognise::analytic_of;
use crate::surface::side::BoxSide;
use crate::surface::surface::Surface;
use crate::topology::brep::local_operation::{curved_supports, keep_analytic};
use crate::topology::brep::p2::{brep_ref, replace_surface, OldSurface};
use crate::topology::brep::p3::with_kernel_callbacks;
use crate::topology::{edge, vertex, Brep, EdgeId, FaceId, VertexId};
use std::collections::BTreeSet;

/// The largest angle between a curvature fillet's normal and its neighbour's along a contact line,
/// and the largest jump between their curvatures as a share of one over the fillet's size: the half
/// degree by which SolidCraft calls an edge smooth and its faces alike in curvature. An arc of the
/// fillet's size jumps by the whole.
const ALIKE: f64 = 0.5 * crate::math::PI / 180.0;

/// The largest share of the larger curvature that [`bends_as_beside`] lets the two differ by,
/// however long the edge: under the whole, by which an arc differs from a flat face.
const MOST_ALIKE: f64 = 0.5;

/// The shares of an edge its places are read at.
const PLACES: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// The straight move of a flat face.
struct Shift {
    /// A point of the face's plane, from where heights along the move are read.
    origin: Vec3,
    /// The unit vector the face moves along: its outward normal, or that turned round.
    along: Vec3,
    /// How far it moves.
    reach: f64,
    /// Whether it moves out of the body.
    out: bool,
    /// The body's tolerance.
    tol: f64,
}

impl Shift {
    /// The part of `by` along the normal of face `f`; `None` where the face is no plane or does
    /// not leave it.
    fn of(b: &Brep, f: FaceId, by: Vec3) -> Result<Option<Self>> {
        let tol = b.tolerance();
        let Some(plane) = consumed::plane(b, f)? else {
            return Ok(None);
        };
        let signed = plane.normal.dot(by);
        if !signed.is_finite() || signed.abs() <= tol {
            return Ok(None);
        }
        Ok(Some(Self {
            origin: plane.origin,
            along: plane.normal * signed.signum(),
            reach: signed.abs(),
            out: signed > 0.0,
            tol,
        }))
    }

    /// How far `p` lies along the move from the face.
    fn height(&self, p: Vec3) -> f64 {
        self.along.dot(p - self.origin)
    }
}

/// A wall parallel to a move.
enum Wall {
    Flat(consumed::Plane),
    Round(holes::Cylinder),
}

impl Wall {
    /// The plane or the exact cylinder face `f` lies on, where it is parallel to the move, near
    /// enough that a point of it moved with `s` stays within the tolerance of its surface.
    fn of(k: &Kernel, b: &Brep, f: FaceId, s: &Shift) -> Result<Option<Self>> {
        if let Some(p) = consumed::plane(b, f)? {
            let upright = leans_within(p.normal.dot(s.along), s.reach, s.tol);
            return Ok(upright.then_some(Self::Flat(p)));
        }
        Ok(holes::cylinder_of(k, b, f, s.tol)?
            .filter(|c| leans_within(c.axis.cross(s.along).length(), s.reach, s.tol))
            .map(Self::Round))
    }

    /// How far `p` lies off the wall.
    fn off(&self, p: Vec3) -> f64 {
        match self {
            Self::Flat(plane) => plane.normal.dot(p - plane.origin).abs(),
            Self::Round(c) => (c.off_axis(p) - c.radius()).abs(),
        }
    }
}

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

/// The straight move of the flat face `f` of `b` out of the body by `distance`, into it where that is
/// negative; `None` for a face on another surface.
///
/// # Errors
///
/// Those of the topology queries.
pub fn straight_move(b: &Brep, f: FaceId, distance: f64) -> Result<Option<Vec3>> {
    Ok(consumed::plane(b, f)?.map(|p| p.normal * distance))
}

/// Whether curvature fillets lie beside the flat face `picked` of `b`, moved by the part of `by`
/// along its normal ([`curvature_fillet`]), and if so whether the moved plane still crosses every
/// one of them: there the flat moved without them can end on each, trimming it, where past one that
/// fillet is left on a strip of wall. `None` where there are none, or the face is no plane or does
/// not leave it.
///
/// # Errors
///
/// A cancellation; those of the topology queries.
pub fn curvature_fillets_beside(
    k: &Kernel,
    b: &mut Brep,
    picked: FaceId,
    by: Vec3,
) -> Result<Option<bool>> {
    let Some(s) = Shift::of(b, picked, by)? else {
        return Ok(None);
    };
    let fillets = curvature_fillets(k, b, picked, &s)?;
    Ok((!fillets.is_empty()).then(|| fillets.iter().all(|&(_, far)| far > s.reach + s.tol)))
}

/// Moves the flat face `picked` of `b` by the part of `by` along its normal, with every curvature
/// fillet beside it ([`curvature_fillet`]) and every piece of fillet that fills an inside corner of
/// it and is tangent to it along a whole edge, without changing the topology (module docs). `false`,
/// with `b` as it came in, where the face is no plane or does not leave it, where no such fillet is
/// beside it, where it moves in with no curvature fillet beside it (the inside corners' fillets are
/// then taken off and put back, or stay), and where some other face near the space swept is not a
/// plane or cylinder parallel to the move, or an edge cannot be drawn along it. The caller checks
/// the body made.
///
/// # Errors
///
/// A cancellation; those of finding the fillets, of the copies and of the walls' continuation,
/// with `b` as it came in; those of the edit, with `b` part way through it.
pub fn slide_with_fillets(k: &mut Kernel, b: &mut Brep, picked: FaceId, by: Vec3) -> Result<bool> {
    Ok(slide_telling_rounds(k, b, picked, by)?.is_some())
}

/// [`slide_with_fillets`], giving the axes of the round walls it continued and that are on their own
/// cylinder again, each a point on it and its direction, as
/// [`OffsetFacesExecutive::rounds_kept`](super::OffsetFacesExecutive::rounds_kept) gives them;
/// `None` where that gives `false`.
///
/// # Errors
///
/// Those of [`slide_with_fillets`].
pub fn slide_telling_rounds(
    k: &mut Kernel,
    b: &mut Brep,
    picked: FaceId,
    by: Vec3,
) -> Result<Option<Vec<(Vec3, Vec3)>>> {
    let Some(s) = Shift::of(b, picked, by)? else {
        return Ok(None);
    };
    let mut moving = vec![picked];
    moving.extend(curvature_fillets(k, b, picked, &s)?.iter().map(|&(f, _)| f));
    if s.out || moving.len() > 1 {
        moving = with_inside_fillets(k, b, moving, s.tol)?;
    }
    if moving.len() < 2 || !clear(k, b, &moving, &s)? {
        return Ok(None);
    }
    let Some(slide) = planned(k, b, &moving, s.along, s.reach, s.tol)? else {
        return Ok(None);
    };
    // a round wall is continued on its net: it is its cylinder again at the end
    let walls = slide.surfaces.iter().map(|&(f, _)| f);
    let rounds = curved_supports(
        walls
            .filter(|f| !moving.contains(f))
            .filter_map(|f| b.face(f).ok()?.surface.as_ref()),
    );
    let editing = b.editing_enabled();
    b.set_editing_enabled(true);
    let made = apply(k, b, slide).and_then(|()| keep_analytic(k, b, &rounds));
    b.set_editing_enabled(editing);
    let kept = made?;
    b.refresh_cached_topology();
    Ok(Some(kept))
}

/// The curvature fillets beside the flat face `picked` ([`curvature_fillet`]), each once with the
/// height of its far contact line along the move. A face that cannot be read is none.
///
/// # Errors
///
/// A cancellation; those of the topology queries.
fn curvature_fillets(
    k: &Kernel,
    b: &mut Brep,
    picked: FaceId,
    s: &Shift,
) -> Result<Vec<(FaceId, f64)>> {
    let mut found: Vec<(FaceId, f64)> = Vec::new();
    for e in face_edges(b, picked)? {
        k.check_cancelled(OP)?;
        if !edge::is_manifold(b, e)? {
            continue;
        }
        let Some(beside) = face_across(b, e, picked)? else {
            continue;
        };
        if beside == picked || found.iter().any(|&(f, _)| f == beside) {
            continue;
        }
        match curvature_fillet(k, b, picked, beside, e, s) {
            Ok(Some(far)) => found.push((beside, far)),
            Err(e) if e.is_cancelled() => return Err(e),
            Ok(None) | Err(_) => {}
        }
    }
    Ok(found)
}

/// Whether face `f`, beside the flat face `picked` along `rail`, is a curvature fillet between it
/// and a wall parallel to the move: the height along the move of its other contact line, `None`
/// for any other face. That line runs level with the flat, as far from it as `rail` is from the
/// wall, and along the whole of both lines the fillet bends as the face it runs into
/// ([`bends_as_beside`]). What its ends run into is not asked here: they must slide too
/// ([`planned`]).
///
/// # Errors
///
/// Those of the topology queries, the evaluations and the proofs; a cancellation.
fn curvature_fillet(
    k: &Kernel,
    b: &mut Brep,
    picked: FaceId,
    f: FaceId,
    rail: EdgeId,
    s: &Shift,
) -> Result<Option<f64>> {
    if consumed::plane(b, f)?.is_some() {
        return Ok(None);
    }
    for other in face_edges(b, f)? {
        if other == rail || !edge::is_manifold(b, other)? {
            continue;
        }
        let Some(beside) = face_across(b, other, f)?.filter(|&w| w != picked && w != f) else {
            continue;
        };
        let level = along_edge(k, b, other, s.tol, |p| s.height(p))?;
        let Some(far) = level.filter(|h| h.abs() > s.tol) else {
            continue;
        };
        let Some(wall) = Wall::of(k, b, beside, s)? else {
            continue;
        };
        let size = far.abs();
        let set_back = along_edge(k, b, rail, s.tol, |p| wall.off(p))?;
        if set_back.is_none_or(|near| (near - size).abs() > s.tol) {
            continue;
        }
        if bends_as_beside(k, b, rail, size)? && bends_as_beside(k, b, other, size)? {
            return Ok(Some(far));
        }
    }
    Ok(None)
}

/// What `read` gives along edge `e`, at its ends and three places between, where that is one value
/// within `tol`.
fn along_edge(
    k: &Kernel,
    b: &Brep,
    e: EdgeId,
    tol: f64,
    read: impl Fn(Vec3) -> f64,
) -> Result<Option<f64>> {
    let Some(curve) = edge::curve(b, e)? else {
        return Ok(None);
    };
    let over = edge::interval(b, e)?;
    let mut value = None;
    for share in PLACES {
        let here = read(curve.evaluate_point(k, over.evaluate(share))?);
        let first = *value.get_or_insert(here);
        // (a value that is no number is none)
        let same = (here - first).abs() <= tol;
        if !same {
            return Ok(None);
        }
    }
    Ok(value)
}

/// Whether the two faces of edge `e`, a contact line of a fillet of size `size`, are proved to meet
/// smoothly and bend alike across it all along it ([`g2_all_along`]): both within [`ALIKE`], of
/// `1 / size` for the bend, whatever the edge's length.
fn bends_as_beside(k: &Kernel, b: &mut Brep, e: EdgeId, size: f64) -> Result<bool> {
    // the proof reads both faces' UV curves: made where the body lacks them
    for f in edge::faces(b, e, None)? {
        let _ = edge::uv_trim_curve_of_surface(k, b, e, Some(f))?;
    }
    // The proof takes a share of the larger curvature, or of one over the edge's length where both
    // are flatter. The face beside is straight across the line, so the jump is the fillet's own
    // bend there, and under a share of less than the whole only the length can let it pass: at
    // `ALIKE length / size` that is a jump of `ALIKE / size`, and at a smaller share a smaller one.
    let length = crate::mass::integrator::properties::edge_length(k, b, e, 1e-6)?;
    let jump = (ALIKE * length / size).min(MOST_ALIKE);
    Ok(g2_all_along(k, b, e, ALIKE, jump)? == Some(G2::Continuous))
}

/// `moving`, a flat face and the curvature fillets beside it, then each face that
/// [`identify_along`] reads as a fillet with an edge of the flat as its rail, tangent there, on the
/// outer side of the flat ([`rises_from`]), and every further piece of such a fillet
/// ([`rolled_as_one`]) that is tangent to the flat along an edge or lies beside a piece taken. The
/// seam of a boss parts the fillet at its foot, and a slot beside the seam can leave a piece that
/// has lost its whole rail on the boss, or its whole rail on the flat, and so reads as no fillet by
/// itself (solidcraft#41765).
fn with_inside_fillets(
    k: &Kernel,
    b: &mut Brep,
    mut moving: Vec<FaceId>,
    tol: f64,
) -> Result<Vec<FaceId>> {
    let Some(&picked) = moving.first() else {
        return Ok(moving);
    };
    let options = IdentifyFilletOptions {
        tol_3d: tol,
        tangency_tol_deg: TANGENCY_TOL_DEG,
        require_tangent: true,
        require_manifold: true,
        want_min_max_radii: false,
    };
    let mut unread = Vec::new();
    for e in face_edges(b, picked)? {
        if !edge::is_manifold(b, e)? || !edge::is_tangent_edge(k, b, e, TANGENCY_TOL_DEG, false)? {
            continue;
        }
        let Some(blend) = face_across(b, e, picked)? else {
            continue;
        };
        if moving.contains(&blend) {
            continue;
        }
        let id = identify_along(k, b, blend, e, &options)?;
        let on_rail = id.rail_edges_min.contains(&e) || id.rail_edges_max.contains(&e);
        if id.is_fillet && on_rail && rises_from(k, b, picked, &id, e)? {
            moving.push(blend);
        } else {
            unread.push(blend);
        }
    }
    // each piece taken brings the ones beside it, and `moving` grows by one face a time
    let mut next = 1;
    while let Some(&fillet) = moving.get(next) {
        next += 1;
        let mut near = unread.clone();
        for e in face_edges(b, fillet)? {
            if edge::is_manifold(b, e)? {
                near.extend(face_across(b, e, fillet)?);
            }
        }
        for piece in near {
            if !moving.contains(&piece) && rolled_as_one(k, b, piece, fillet, tol)? {
                moving.push(piece);
            }
        }
    }
    Ok(moving)
}

/// Whether faces `f` and `g` lie on one cylinder or one torus within `tol` round both: two pieces
/// of a fillet of one radius along one line or one circle.
fn rolled_as_one(k: &Kernel, b: &Brep, f: FaceId, g: FaceId, tol: f64) -> Result<bool> {
    let mut scratch = None;
    let (Some(one), Some(other), Some(mut region), Some(rest)) = (
        rolled_on(k, b, f, tol)?,
        rolled_on(k, b, g, tol)?,
        proved_face_box(k, b, f, &mut scratch)?,
        proved_face_box(k, b, g, &mut scratch)?,
    ) else {
        return Ok(false);
    };
    for p in rest.corners() {
        region.add_point(p);
    }
    same_surface(&one, &other, tol, &region)
}

/// The cylinder or torus face `f` lies on ([`analytic_of`]), `None` for any other surface.
fn rolled_on(k: &Kernel, b: &Brep, f: FaceId, tol: f64) -> Result<Option<Analytic>> {
    let Some(surface) = b.face(f)?.surface.as_ref() else {
        return Ok(None);
    };
    Ok(match analytic_of(k, surface, tol)?.map(|a| a.implicit) {
        Some(Implicit::Cone {
            origin,
            axis,
            radius,
            tan_angle: 0.0,
        }) => Some(Analytic::Cylinder {
            origin,
            axis,
            radius,
        }),
        Some(Implicit::Torus {
            centre,
            axis,
            major,
            minor,
        }) => Some(Analytic::Torus {
            centre,
            axis,
            major,
            minor,
        }),
        _ => None,
    })
}

/// Whether every face of `b` but the faces `moving`, the flat one first, either is parallel to the
/// move ([`Wall`]) or stays clear of the space they sweep: past the heights between which they move
/// ([`beyond`]), or its box ([`proved_face_box`]) apart from the box of each of them over the whole
/// move. A face with no proved box is not clear. The boxes are the axes', and those of a part turned
/// to them overlap where its faces are far apart; the heights are the move's own.
fn clear(k: &Kernel, b: &Brep, moving: &[FaceId], s: &Shift) -> Result<bool> {
    let mut scratch = None;
    let mut swept: Vec<Extent3d> = Vec::new();
    for &f in moving {
        let Some(at) = proved_face_box(k, b, f, &mut scratch)? else {
            return Ok(false);
        };
        let mut whole = at;
        for p in at.corners() {
            whole.add_point(p + s.along * s.reach);
        }
        swept.push(whole);
    }
    let between = swept_heights(k, b, moving, s)?;
    for &f in b.face_list() {
        k.check_cancelled(OP)?;
        if moving.contains(&f) || Wall::of(k, b, f, s)?.is_some() {
            continue;
        }
        let Some(at) = proved_face_box(k, b, f, &mut scratch)? else {
            return Ok(false);
        };
        let past = match between {
            Some(between) => beyond(b, f, &at, between, s)?,
            None => false,
        };
        if !past && !swept.iter().all(|x| x.are_disjoint(&at, s.tol)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The heights, along the move from where the flat face lies, that the faces `moving` pass
/// through, the flat one first: each other face's from its net in a frame that stands on the flat.
/// `None` where a face has no proved box.
fn swept_heights(k: &Kernel, b: &Brep, moving: &[FaceId], s: &Shift) -> Result<Option<[f64; 2]>> {
    let [_, x, y] = s.along.make_unit_ortho_vectors(None)?;
    let into = Axis2Placement::new(s.origin, x, y).invert();
    let (mut low, mut high) = (0.0_f64, 0.0_f64);
    for &f in moving.iter().skip(1) {
        let face = b.face(f)?;
        let Some(surface) = face.surface.as_ref() else {
            return Ok(None);
        };
        // (a net may lie off the definition it stands for by that definition's bound)
        let bound = surface.procedural_definition().map_or(0.0, |d| d.bound());
        if !(bound.is_finite() && bound >= 0.0) {
            return Ok(None);
        }
        let mut stood = surface.copy(k)?;
        stood.transform(k, &into, None)?;
        let Some(at) = stood.certified_bounding_box(k, &face.uv_domain)? else {
            return Ok(None);
        };
        low = low.min(at.min_at(2) - bound);
        high = high.max(at.max_at(2) + bound);
    }
    Ok(Some([low, high + s.reach]))
}

/// Whether face `f`, in the box `at`, lies past the heights `between` on either side. A flat face
/// level with the moved one lies at one height; any other between its box's.
fn beyond(b: &Brep, f: FaceId, at: &Extent3d, between: [f64; 2], s: &Shift) -> Result<bool> {
    let [low, high] = match consumed::plane(b, f)? {
        Some(p) if leans_within(p.normal.cross(s.along).length(), at.size().length(), s.tol) => {
            let mid = at.mid();
            let height = s.height(mid - p.normal * p.normal.dot(mid - p.origin));
            [height - s.tol, height + s.tol]
        }
        _ => at.span_along(s.origin, s.along),
    };
    Ok(low > between[1] + s.tol || high < between[0] - s.tol)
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
