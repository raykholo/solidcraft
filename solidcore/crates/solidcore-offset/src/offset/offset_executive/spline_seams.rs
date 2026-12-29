//! A closed spline extrusion's inner chart when an axial bore grows across its seam.
//!
//! The intersection of the two walls is a material edge, even where it runs along
//! the input's chart cut. When the parallel of that ruling enters the enlarged bore,
//! the old seam and the intersection no longer end at the same vertex. Construct the
//! cavity in a chart clear of the intersection, not by bridging to the old vertex.
//! Only the private offset source is edited; the shell difference keeps the outer skin.
//! A round whose law turns at its self seam instead needs two charts: split it at a
//! second isoline so that its old seam is an ordinary edge to mitre across.
//!
//! Upstream: none. Bounded walks of the faces, their edges and the profile's knot spans.

use std::collections::BTreeSet;

use super::p2::{faceuse_offset, select_offset_faceuse};
use crate::blend::fillet_section::interval::{box3, Ivl};
use crate::error::{native_failure, Result, SolidError};
use crate::geom::extent1d::Extent1d;
use crate::geom::extent2d::Extent2d;
use crate::geom::object::ObjectRef;
use crate::kernel::Kernel;
use crate::math::{Point3, Vec3, EFF_ZERO};
use crate::nurbs::b_spline_surface::p1::SurfParamType;
use crate::offset::shell_seams::turn_on_copy;
use crate::query::api_queries::face_normal_at_uv;
use crate::query::normal::surface_point;
use crate::surface::spline_seam::spline_seam_at;
use crate::surface::surf_of_extrusion::SurfOfExtrusion;
use crate::surface::surface::{Surface, SurfaceKind};
use crate::topology::brep::p10::subdivide_face_at_knots;
use crate::topology::edge::NotifyEnv;
use crate::topology::edgeuse::p1 as eu;
use crate::topology::face::p1::{calculate_uv_domain_from_uv_trim_curves, shrink_geometry};
use crate::topology::face::p4 as face;
use crate::topology::trimming_tools::is_iso_curve;
use crate::topology::{edge, Brep, EdgeId, FaceId};

const OP: &str = "offset::offset_executive::spline_seams";

struct Bore {
    origin: box3::Box3,
    axis: box3::Box3,
    radius: f64,
    inset_radius: f64,
}

impl Bore {
    /// A linear image of the section, with length equal to distance from the axis.
    fn transverse(&self, p: box3::Box3) -> box3::Box3 {
        box3::cross(box3::subtract(p, self.origin), self.axis)
    }

    /// Linear projection preserves convex hulls. Enclose the projected control
    /// points, including knot-insertion error, *before* taking the norm. This
    /// bounds every point of the entire strip, not just its boundary or midpoint.
    /// The parallel moves at most `t` towards the enlarged bore.
    fn clears(&self, hull: &[Vec<Point3>], error: f64, t: f64, tol: f64) -> bool {
        let projected = hull
            .iter()
            .flatten()
            .map(|p| {
                self.transverse(box3::boxed(p.to_array()).map(|x| x + Ivl::new(-error, error)))
            })
            .reduce(|[a, b, c], [x, y, z]| [a.hull(x), b.hull(y), c.hull(z)]);
        let clearance = Ivl::from(self.inset_radius) + Ivl::from(t) + Ivl::from(tol);
        projected.is_some_and(|p| box3::norm(p).lo > clearance.hi)
    }
}

/// The middle of the widest run of whole knot spans proved clear of every bore.
/// A clear run cannot wrap: the old seam is in a bore's displacement band.
fn clear_ruling(
    k: &Kernel,
    surface: &Surface,
    domain: &Extent2d,
    bores: &[Bore],
    t: f64,
    tol: f64,
) -> Result<Option<f64>> {
    let (knots, _) = surface.knots_with_nurb(k, SurfParamType::U, None)?;
    let mut run = None;
    let mut best: Option<Extent1d> = None;
    for pair in knots.windows(2) {
        let &[lo, hi] = pair else { continue };
        k.check_cancelled(OP)?;
        let cell = Extent2d::from_bounds(lo, domain.v_min(), hi, domain.v_max());
        let clear = surface
            .certified_hull(k, &cell)?
            .is_some_and(|(hull, error)| bores.iter().all(|b| b.clears(&hull, error, t, tol)));
        if clear {
            let lo = *run.get_or_insert(lo);
            if best.is_none_or(|b| hi - lo > b.length()) {
                best = Some(Extent1d::from_min_max(lo, hi));
            }
        } else {
            run = None;
        }
    }
    Ok(best.map(|b| b.evaluate(0.5)))
}

/// The wall must actually be extruded along v, not just have a straight seam:
/// its normal and distance to an axial bore are then constant along each ruling.
fn extrusion_axis(k: &Kernel, surface: &Surface) -> Result<Option<Vec3>> {
    if surface.net_is_fitted() || surface.procedural_definition().is_some() {
        return Ok(None);
    }
    let along = match surface.kind() {
        SurfaceKind::BSpline(net) if net.degree(SurfParamType::V) == 1 => {
            let Some(ex) = SurfOfExtrusion::is_nurb_surface_surf_of_extrusion(k, net, 1.0)? else {
                return Ok(None);
            };
            ex.extrusion_vector()
        }
        SurfaceKind::SurfOfExtrusion(ex) if !ex.swap_uv() => ex.extrusion_vector(),
        _ => return Ok(None),
    };
    Ok(along.unitize().ok())
}

fn placement(
    k: &Kernel,
    b: &mut Brep,
    f: FaceId,
    open: &[FaceId],
    t: f64,
) -> Result<Option<Surface>> {
    if !matches!(
        b.face(f)?.surface.as_ref().map(Surface::kind),
        Some(SurfaceKind::BSpline(_) | SurfaceKind::SurfOfExtrusion(_))
    ) {
        return Ok(None);
    }
    let mut seam = false;
    let mut sides = BTreeSet::new();
    for e in face::edges(b, f, None, false, None)? {
        let adjacent = edge::faces(b, e, None)?;
        if adjacent.as_slice() == [f] {
            seam |= edge::is_seam(k, b, e)?;
        } else {
            sides.extend(adjacent.into_iter().filter(|&g| g != f));
        }
    }
    let Some(s) = b.face(f)?.surface.as_ref().filter(|_| seam) else {
        return Ok(None);
    };
    let Some(axis) = extrusion_axis(k, s)? else {
        return Ok(None);
    };
    let mut bores = Vec::new();
    for g in sides {
        match b.face(g)?.surface.as_ref().map(Surface::kind) {
            Some(SurfaceKind::Plane(p))
                if p.position().z_axis().cross(axis).length() <= EFF_ZERO => {}
            Some(SurfaceKind::Cone(c))
                if c.semi_angle_deg() == 0.0
                    && c.rev().position().z_axis().cross(axis).length() <= EFF_ZERO
                    && !open.contains(&g) =>
            {
                let fu = select_offset_faceuse(b, g, true, true, OP)?;
                let off = faceuse_offset(k, b, fu, t, b.tolerance())?;
                let Some(SurfaceKind::Cone(off)) = off.as_ref().map(Surface::kind) else {
                    return Ok(None);
                };
                let frame = c.rev().position();
                // A circular cylinder in a canonical frame (not a general revolution).
                if off.base_radius() <= c.base_radius()
                    || c.distance_lower_bound(frame.origin()).is_none()
                {
                    return Ok(None);
                }
                let axis = box3::boxed(frame.z_axis().to_array());
                let length = box3::norm(axis);
                bores.push(Bore {
                    origin: box3::boxed(frame.origin().to_array()),
                    axis: axis.map(|x| x / length),
                    radius: c.base_radius(),
                    inset_radius: off.base_radius(),
                });
            }
            _ => return Ok(None),
        }
    }
    if bores.is_empty() {
        return Ok(None);
    }
    let domain = s.natural_uv_domain_with_nurb(k)?;
    let uv = domain.evaluate(0.0, 0.5);
    let p = surface_point(k, s, uv)?;
    let fu = select_offset_faceuse(b, f, true, true, OP)?;
    let normal = face_normal_at_uv(k, b, f, uv, fu)?;
    let n = box3::boxed(normal.value.to_array()).map(|x| x + Ivl::new(-normal.bound, normal.bound));
    let q = box3::add(p, box3::scale(n, Ivl::from(t)));
    let tol = b.tolerance();
    if !bores.iter().any(|b| {
        box3::norm(b.transverse(p)).lo >= (Ivl::from(b.radius) - Ivl::from(tol)).hi
            && box3::norm(b.transverse(q)).hi < (Ivl::from(b.inset_radius) - Ivl::from(tol)).lo
    }) {
        return Ok(None);
    }
    let Some(u) = clear_ruling(k, s, &domain, &bores, t, tol)? else {
        return Ok(None);
    };
    spline_seam_at(k, s, u, tol)
}

/// Rechart only walls whose existing seam changes material incidence. A face for
/// which no placement is proved keeps its chart. As for analytic seams, the edit
/// stands only if its rebuilt trims pass the face check; no offset is retried.
pub(super) fn clear_crossed_seams(
    k: &mut Kernel,
    b: &mut Brep,
    open: &[FaceId],
    t: f64,
) -> Result<bool> {
    let mut changed = false;
    for f in b.face_list().to_vec() {
        if open.contains(&f) {
            continue;
        }
        if let Some(turned) = native_failure(placement(k, b, f, open, t))?.flatten() {
            changed |= turn_on_copy(k, b, f, turned)?.is_none();
        }
    }
    Ok(changed)
}

/// A round whose law turns where its one face closes. The slopes are read from the
/// definition, in length along its leader, just as a law corner on a closed edge is
/// read before the blend. Interior law knots and the fitted display net decide nothing.
fn law_seam(k: &Kernel, b: &mut Brep, f: FaceId) -> Result<Option<SurfParamType>> {
    let Some(surface) = b.face(f)?.surface.as_ref() else {
        return Ok(None);
    };
    let SurfaceKind::ProceduralBlend(round) = surface.kind() else {
        return Ok(None);
    };
    let Some(law) = round.law().filter(|_| round.order() == 1) else {
        return Ok(None);
    };
    let domain = surface.natural_uv_domain_with_nurb(k)?;
    let side = if round.definition().swapped {
        SurfParamType::V
    } else {
        SurfParamType::U
    };
    let lo = round.definition_parameters(domain.min()).x;
    let hi = round.definition_parameters(domain.max()).x;
    let slope = |at: f64, from_left: bool| -> Result<Option<f64>> {
        let radius = law.evaluate(at, 1, from_left, false)?;
        let leader = round.leader().evaluate(at, 1, from_left, false)?;
        let (Some(dr), Some(tangent)) = (radius.get(1), leader.get(1)) else {
            return Ok(None);
        };
        let speed = tangent.length();
        if speed > 0.0 {
            Ok(Some(dr.x / speed))
        } else {
            Ok(None)
        }
    };
    let (Some(first), Some(last)) = (slope(lo, lo > hi)?, slope(hi, hi > lo)?) else {
        return Ok(None);
    };
    // The same comparison as blend_refusal::law_corner_where_it_closes: a smooth
    // periodic law must keep its existing chart, including rounding in its end jets.
    let turns = (first - last).abs() > EFF_ZERO * (1.0 + first.abs() + last.abs());
    eprintln!("DIAG law face={f:?} side={side:?} s={lo:?}..{hi:?} slopes={first:?},{last:?} turns={turns}");
    if !turns {
        return Ok(None);
    }
    for e in face::edges(b, f, None, false, None)? {
        k.check_cancelled(OP)?;
        if edge::faces(b, e, None)?.as_slice() == [f] && edge::is_seam(k, b, e)? {
            for &use_id in &b.edge(e)?.edgeuses {
                k.check_cancelled(OP)?;
                if let (Some(trim), _) = eu::uv_trim_curve(b, use_id)? {
                    if is_iso_curve(k, trim)?.is_some_and(|(direction, _)| direction == side) {
                        eprintln!("DIAG law seam face={f:?} edge={e:?} side={side:?}");
                        return Ok(Some(side));
                    }
                }
            }
        }
    }
    Ok(None)
}

/// Whether an offset needs two faces on either side of a round's closing law corner.
/// Open faces are kept in place, so their seams need no mitre.
pub(super) fn has_law_seams(k: &Kernel, b: &mut Brep, open: &[FaceId]) -> Result<bool> {
    for f in b.face_list().to_vec() {
        k.check_cancelled(OP)?;
        if !open.contains(&f) && law_seam(k, b, f)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Split only the private offset source at a second isoline of a creased round.
/// Its old seam then lies between distinct faces: their parallel sheets are extended
/// and intersected as at every other crease, instead of lifting both uses of a seam
/// onto one offset surface which opens there by `d (n_lo - n_hi)`.
///
/// Knot insertion and restriction keep the same definition and point set. The second
/// cut is inside the widest knot span, away from the round's other joints. Restrict
/// each surface as well as its face, so the offset cannot wrap across the old crease.
/// The outer operand and its face names are never split.
pub(super) fn split_law_seams(
    k: &mut Kernel,
    b: &mut Brep,
    open: &[FaceId],
    env: &mut NotifyEnv<'_>,
    curve_ref: &dyn Fn(EdgeId, i64) -> ObjectRef,
) -> Result<()> {
    for f in b.face_list().to_vec() {
        k.check_cancelled(OP)?;
        if open.contains(&f) {
            continue;
        }
        let Some(side) = law_seam(k, b, f)? else {
            continue;
        };
        let surface = b.face(f)?.surface.as_ref().ok_or_else(|| {
            SolidError::invalid_input(OP, "a round selected for splitting has no surface")
        })?;
        let domain = surface.natural_uv_domain_with_nurb(k)?;
        let (knots, _) = surface.knots_with_nurb(k, side, None)?;
        let interval = if side == SurfParamType::U {
            domain.u_interval()
        } else {
            domain.v_interval()
        };
        let mut previous = interval.min();
        let mut widest = Extent1d::from_min_max(previous, previous);
        for end in knots.iter().copied().chain(std::iter::once(interval.max())) {
            k.check_cancelled(OP)?;
            let end = end.min(interval.max());
            if end > previous {
                if end - previous > widest.length() {
                    widest = Extent1d::from_min_max(previous, end);
                }
                previous = end;
            }
        }
        let cut = widest.evaluate(0.5);
        let knots = [cut];
        let (u, v): (&[f64], &[f64]) = if side == SurfParamType::U {
            (&knots, &[])
        } else {
            (&[], &knots)
        };
        let mut pieces = subdivide_face_at_knots(k, b, env, curve_ref, f, u, v)?;
        eprintln!("DIAG split face={f:?} side={side:?} cut={cut:?} pieces={pieces:?}");
        if !pieces.contains(&f) {
            pieces.push(f);
        }
        for piece in pieces {
            k.check_cancelled(OP)?;
            let bounds =
                calculate_uv_domain_from_uv_trim_curves(k, b, piece, true, false, false)?.domain;
            let mut restricted = domain;
            let low = if side == SurfParamType::U {
                bounds.mid().x < cut
            } else {
                bounds.mid().y < cut
            };
            let span = if low {
                Extent1d::from_min_max(interval.min(), cut)
            } else {
                Extent1d::from_min_max(cut, interval.max())
            };
            if side == SurfParamType::U {
                restricted.set_u_interval(&span);
            } else {
                restricted.set_v_interval(&span);
            }
            b.face_mut(piece)?
                .surface
                .as_mut()
                .ok_or_else(|| SolidError::invalid_input(OP, "a split round has no surface"))?
                .trim_with_domain(k, &mut restricted)?;
            shrink_geometry(k, b, piece, env.key_of)?;
        }
    }
    b.refresh_cached_topology();
    Ok(())
}
