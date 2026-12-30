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
//! offsets or a constant round of a straight edge between two planes: its section is known in
//! closed form, and the ruling on the far side of the wall is a line, which must pass it by. A
//! wall that is a whole turn has no sides round its axis and is left to the continuation past
//! every side, which keeps it.
//!
//! Not upstream. No recursion.

use super::chord_end::{AlongChords, Chords};
use crate::blend::fillet_geom::p4::rail_crossing_nearest;
use crate::blend::fillet_solver::p1::{
    FilletSolver, FilletSurfaceGenerator, FilletSurfaceGeneratorType,
};
use crate::blend::fillet_tangent_rollover::{planar_section, PlanarSection};
use crate::curve::curve::Curve;
use crate::curve::line::Line;
use crate::error::Result;
use crate::kernel::Kernel;
use crate::math::{Point2, Point3, Vec3};
use crate::surface::extend::Continuity;
use crate::surface::implicit::AnalyticSupport;
use crate::surface::side::BoxSide;
use crate::surface::surface::{Surface, SurfaceKind};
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

/// The rulings on the two sides of the box of `own` round its axis, each by its two ends.
///
/// # Errors
/// Those of the evaluations.
fn side_rulings(k: &Kernel, own: &Surface, rulings: &Chords) -> Result<[[Point3; 2]; 2]> {
    let (low, high) = (rulings.face_box.min(), rulings.face_box.max());
    let corner = |u: f64, v: f64| own.evaluate_point(k, Point2::new(u, v));
    Ok(if rulings.along_u {
        [
            [corner(low.x, low.y)?, corner(high.x, low.y)?],
            [corner(low.x, high.y)?, corner(high.x, high.y)?],
        ]
    } else {
        [
            [corner(low.x, low.y)?, corner(low.x, high.y)?],
            [corner(high.x, low.y)?, corner(high.x, high.y)?],
        ]
    })
}

/// The vector `v` seen along the blended edge, in the frame of `section`.
fn in_section(section: &PlanarSection, v: Vec3) -> (f64, f64) {
    (v.dot(section.x), v.dot(section.y))
}

/// The band's section between its rails, in the frame of a [`PlanarSection`].
struct Band {
    /// Where it leaves the two blended faces.
    contacts: [(f64, f64); 2],
    /// The centre of a round's arc; a chamfer's section is the straight line.
    centre: Option<(f64, f64)>,
}

impl Band {
    /// Whether the line through `point` along `along` meets the section, its ends included. A
    /// line that runs along the blended edge (`along` nothing) may, and so may one that is not
    /// told (a value not finite).
    fn may_meet(&self, point: (f64, f64), along: (f64, f64)) -> bool {
        let dot = |v: (f64, f64), w: (f64, f64)| v.0 * w.0 + v.1 * w.1;
        let cross = |v: (f64, f64), w: (f64, f64)| v.0 * w.1 - v.1 * w.0;
        let less = |v: (f64, f64), w: (f64, f64)| (v.0 - w.0, v.1 - w.1);
        let [first, second] = self.contacts;
        let square = dot(along, along);
        if square.is_nan() || square <= 0.0 {
            return true;
        }
        let Some(centre) = self.centre else {
            // both ends on one side of the line: it misses the straight section
            let sides = cross(along, less(first, point)) * cross(along, less(second, point));
            return sides.is_nan() || sides <= 0.0;
        };
        // the line's crossings with the whole circle, and whether one is within the arc, which
        // is less than half a turn
        let (start, end) = (less(first, centre), less(second, centre));
        let to = less(point, centre);
        let half = dot(to, along);
        let room = half * half - square * (dot(to, to) - dot(start, start));
        if room < 0.0 {
            return false;
        }
        let turn = cross(start, end);
        let root = room.sqrt();
        [-half - root, -half + root].into_iter().any(|step| {
            let far = step / square;
            let crossing = (to.0 + along.0 * far, to.1 + along.1 * far);
            let (after, before) = (cross(start, crossing) * turn, cross(crossing, end) * turn);
            after.is_nan() || before.is_nan() || (after >= 0.0 && before >= 0.0)
        })
    }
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
    let Some(rulings) = rulings_of(k, own)? else {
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
    // the rail on the blended face across from the tangent one: the side edge `other` is that
    // face's edge with the wall
    let on_first = edge::edgeuse_of_face(target, other, Some(f0))?.is_some();
    let on_second = edge::edgeuse_of_face(target, other, Some(f1))?.is_some();
    let contact = match (on_first, on_second) {
        (true, false) => c0,
        (false, true) => c1,
        _ => return Ok(None),
    };
    // The end rib starts on the seam and never comes back to it: past its start it lies under
    // the tangent face, which has only the seam in common with the wall. So it stays on the wall
    // if it does not pass the ruling on the wall's far side, and every ruling is a line.
    let band = Band {
        contacts: [c0, c1].map(|c| in_section(&section, c - section.m)),
        centre: (!flat).then_some(section.centre),
    };
    for [low, high] in side_rulings(k, own, &rulings)? {
        let along = high - low;
        if (from - low).cross(along).length() <= tol * along.length() {
            continue; // the seam
        }
        let through = in_section(&section, low - section.m);
        let past = band.may_meet(through, in_section(&section, along));
        eprintln!("PROBE vertex {at:?} far ruling {low:?} {high:?} met by the band: {past}");
        if past {
            return Ok(None);
        }
    }
    // the rail ends on the wall within the edge's length, or the blend uses the edge up
    let surface = own.extended_sides(k, rulings.sides, how, distance)?.surface;
    let near = contact + section.d * (from - contact).dot(section.d);
    let reach = e0.distance(e1) + distance;
    let rail = Curve::from(Line::create_line_segment(
        3,
        near - section.d * reach,
        near + section.d * reach,
        None,
    )?);
    if rail_crossing_nearest(k, &rail, &surface, from, tol)?.is_none() {
        return Ok(None);
    }
    Ok(Some(AlongChords {
        surface: on_own_label(k, own, surface)?,
        sides: rulings.sides,
    }))
}
