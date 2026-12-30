//! An End on a cylinder or cone that a blended face runs tangent into: the wall keeps itself.
//!
//! The cap of an End is a piece of the end face's surface continued ([`super`]), and once the
//! edge between the two is taken away the face has that surface. Continued past every side, a
//! wall that is part of a turn is also turned on round its axis. The turn is added as arcs of
//! their own, each at its own speed, and no cylinder or cone has that parametrisation: the
//! surface lies on the wall's own cylinder and can still not be labelled as one. So the wall
//! came out of the blend as a spline face (#44916).
//!
//! At a tangent end nothing lies out there. The blended face touches the wall along one of the
//! wall's rulings, the tangent rail ends on that ruling run on past the vertex, and the cap lies
//! on the wall's side of it. If the other rail ends within the wall's own sweep too, the cap lies
//! between two rulings the wall has, and only the ends of the rulings are to be moved. That keeps
//! the arcs as they are, so the continuation is the wall's own cylinder or cone, on its own axis
//! and radius ([`AnalyticSupport::build`], which proves it).
//!
//! Whether the cap lies there is decided here, before the trace, for a chamfer of constant
//! offsets or a constant round of a straight edge between two planes, whose rails are straight
//! lines known in closed form. A wall that is a whole turn has no sides round its axis and is
//! left to the continuation past every side, which keeps it.
//!
//! Not upstream. No recursion.

use super::chord_end::{AlongChords, Chords};
use crate::blend::fillet_geom::p4::rail_crossing_nearest;
use crate::blend::fillet_solver::p1::{
    FilletSolver, FilletSurfaceGenerator, FilletSurfaceGeneratorType,
};
use crate::blend::fillet_tangent_rollover::planar_section;
use crate::curve::curve::Curve;
use crate::curve::line::Line;
use crate::error::Result;
use crate::kernel::Kernel;
use crate::math::{Point3, Vec3};
use crate::surface::extend::Continuity;
use crate::surface::implicit::AnalyticSupport;
use crate::surface::side::BoxSide;
use crate::surface::surface::p5::DropPointOptions;
use crate::surface::surface::{p4::NoObject, Surface, SurfaceKind};
use crate::topology::edgeuse::p1 as eu1;
use crate::topology::{edge, vertex, Brep, EdgeId, VertexId};

/// A whole turn in a cone's STEP parameters, which are degrees round its axis.
const TURN: f64 = 360.0;

/// The rulings of `own`, where it is a cylinder or cone that is part of a turn; `None` for any
/// other surface.
///
/// # Errors
/// Those of making the surface's net.
fn rulings_of(k: &Kernel, own: &Surface) -> Result<Option<Chords>> {
    let SurfaceKind::Cone(wall) = own.kind() else {
        return Ok(None);
    };
    let sweep = own.step_uv_domain_with_nurb(k)?.u_interval().length();
    if sweep.is_nan() || sweep >= TURN {
        return Ok(None);
    }
    // the rulings run along the net's v, or along u when the cone's parameters are swapped
    let along_u = wall.canonical().swap_uv;
    Ok(Some(Chords {
        along_u,
        sides: if along_u {
            &[BoxSide::UMin, BoxSide::UMax]
        } else {
            &[BoxSide::VMin, BoxSide::VMax]
        },
        face_box: own.natural_uv_domain_with_nurb(k)?,
    }))
}

/// `grown`, the wall `own` continued by its own net, as the wall's own cylinder or cone where
/// that is proved, else as it came.
///
/// # Errors
/// Only a cancelled or unported step: without the label the End is built as before.
fn on_own_label(k: &Kernel, own: &Surface, grown: Surface) -> Result<Surface> {
    let Some(label) = AnalyticSupport::of(own) else {
        return Ok(grown);
    };
    let built = match grown.kind() {
        SurfaceKind::BSpline(form) => label.build(k, form.clone()),
        _ => return Ok(grown),
    };
    match built {
        Ok(wall) => Ok(wall),
        Err(e) if e.is_unported_or_cancelled() => Err(e),
        Err(_) => Ok(grown),
    }
}

/// The end face's surface `own` continued by `distance` along its rulings only, where the band of
/// the constant chamfer or round `solver` between two planes ends between two of them at the
/// corner's vertex `at` (module docs). The blended face there runs tangent into the end face;
/// `other` is the side edge on the other blended face, which that face's rail ends on. `None`
/// where `own` is not part of a turn of a cylinder or cone, the blend is another one, or the rail
/// ends past the wall's sweep: the end face is then continued past every side.
///
/// # Errors
/// Those of the topology queries, of the blend's section, of the continuation along the rulings
/// ([`Surface::extended_sides`], which the continuation past every side asks for as well), and
/// of the rail's crossing with it. None of them means `None`.
#[allow(clippy::too_many_arguments)] // the End as `finish_nx1_end` holds it
pub(super) fn band_ends_along_rulings(
    k: &Kernel,
    target: &Brep,
    solver: &FilletSolver,
    own: &Surface,
    how: Continuity,
    distance: f64,
    at: VertexId,
    other: EdgeId,
    tol: f64,
) -> Result<Option<AlongChords>> {
    let flat = match solver
        .fsg
        .as_ref()
        .map(FilletSurfaceGenerator::fillet_surface_generator_type)
    {
        Some(FilletSurfaceGeneratorType::Linear) => true,
        Some(FilletSurfaceGeneratorType::Circular) => false,
        _ => return Ok(None),
    };
    let (Some(rulings), SurfaceKind::Cone(wall)) = (rulings_of(k, own)?, own.kind()) else {
        return Ok(None);
    };
    let [Some(u0), Some(u1)] = solver.edgeuses else {
        return Ok(None);
    };
    let (Some(edge), Some(f0), Some(f1)) = (
        eu1::edge(target, u0)?,
        eu1::face(target, u0)?,
        eu1::face(target, u1)?,
    ) else {
        return Ok(None);
    };
    let (Some(s0), Some(s1)) = (solver.surface(0)?, solver.surface(1)?) else {
        return Ok(None);
    };
    let offsets = [s0.surface.offset_distance(), s1.surface.offset_distance()];
    let Some(section) = planar_section(k, target, edge, [f0, f1], offsets)? else {
        return Ok(None);
    };
    let from = vertex::point(target, at)?;
    let [e0, e1] = section.ends;
    // the blended edge is the one that ends at this corner
    if e0.distance(from) > tol && e1.distance(from) > tol {
        return Ok(None);
    }
    let (Some(c0), Some(c1)) = (
        section.contact(0, offsets[0]),
        section.contact(1, offsets[1]),
    ) else {
        return Ok(None);
    };
    // from the band's middle line to each contact: the round's normals there, the contacts of a
    // ball at the section's centre
    let [w0, w1] = [0_usize, 1].map(|rail| {
        let n = section.n2.get(rail).copied().unwrap_or((0.0, 0.0));
        let offset = offsets.get(rail).copied().unwrap_or(0.0);
        (section.x * n.0 + section.y * n.1) * -offset
    });
    // the rail on the blended face across from the tangent one: the side edge `other` is that
    // face's edge with the wall
    let on_first = edge::edgeuse_of_face(target, other, Some(f0))?.is_some();
    let on_second = edge::edgeuse_of_face(target, other, Some(f1))?.is_some();
    let (contact, across, tangent) = match (on_first, on_second) {
        (true, false) => (c0, w0, w1),
        (false, true) => (c1, w1, w0),
        _ => return Ok(None),
    };
    let surface = own.extended_sides(k, rulings.sides, how, distance)?.surface;
    let over = surface.natural_uv_domain_with_nurb(k)?;
    // the ruling through a point of that surface
    let ruling = |point: Point3| -> Result<Option<Vec3>> {
        let foot = surface.drop_point::<NoObject>(k, point, &over, &DropPointOptions::default())?;
        if !foot.success || foot.gap > tol {
            return Ok(None);
        }
        let uv = foot.result_uv;
        let station = if rulings.along_u { uv.y } else { uv.x };
        rulings.at(k, &surface, station).map(Some)
    };
    // that rail ends on the wall within the edge's length, or the blend uses the edge up
    let near = contact + section.d * (from - contact).dot(section.d);
    let reach = e0.distance(e1) + distance;
    let rail = Curve::from(Line::create_line_segment(
        3,
        near - section.d * reach,
        near + section.d * reach,
        None,
    )?);
    let Some((_, end)) = rail_crossing_nearest(k, &rail, &surface, from, tol)? else {
        return Ok(None);
    };
    let (Some(start), Some(end)) = (ruling(from)?, ruling(end)?) else {
        return Ok(None);
    };
    // The end rib runs from one ruling to the other without going past either while every ruling
    // between them crosses the band the same way. A flat has one normal. Each of a round's lies
    // between its two at the contacts, so it is enough that the rulings cross both of those the
    // same way. The seam's ruling lies in the tangent face, along which every ruling of a
    // cylinder then runs, so for a cylinder only the other contact's normal counts.
    let same_way = |n: Vec3, p: Vec3, q: Vec3| p.dot(n) * q.dot(n) > 0.0;
    let one_run = same_way(across, start, end)
        && if flat {
            same_way(section.d.cross(c1 - c0), start, end)
        } else {
            wall.is_cylinder() || end.dot(tangent) * end.dot(across) > 0.0
        };
    if !one_run {
        return Ok(None);
    }
    Ok(Some(AlongChords {
        surface: on_own_label(k, own, surface)?,
        sides: rulings.sides,
    }))
}
