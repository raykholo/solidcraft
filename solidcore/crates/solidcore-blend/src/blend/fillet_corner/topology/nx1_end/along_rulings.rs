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
//! offsets or a constant round: its section is known in closed form ([`Band`]), and the ruling on
//! the far side of the wall is a line, which must pass it by. The section is the same all along
//! the edge where that is straight between two planes, or a circle between a plane and a cylinder
//! or cone square to it (the rounded end wall of a slot). A wall that is a whole turn has no sides
//! round its axis and is left to the continuation past every side, which keeps it.
//!
//! Not upstream. No recursion.

use super::chord_end::{AlongChords, Chords};
use crate::blend::fillet_geom::p4::rail_crossing_nearest;
use crate::blend::fillet_solver::p1::{
    FilletSolver, FilletSurfaceGenerator, FilletSurfaceGeneratorType,
};
use crate::blend::fillet_tangent_rollover::{planar_section, PlanarSection};
use crate::curve::curve::Curve;
use crate::curve::ellipse::{Ellipse, EllipseOptions};
use crate::curve::line::Line;
use crate::error::Result;
use crate::geom::extent1d::Extent1d;
use crate::kernel::Kernel;
use crate::math::{det, Point2, Point3, Vec3};
use crate::nurbs::knots::Side as KnotSide;
use crate::surface::extend::Continuity;
use crate::surface::implicit::{AnalyticSupport, Implicit};
use crate::surface::side::BoxSide;
use crate::surface::surface::p5::DropPointOptions;
use crate::surface::surface::{p4::NoObject, Surface, SurfaceKind};
use crate::topology::edgeuse::p1 as eu1;
use crate::topology::{edge, vertex, Brep, EdgeId, FaceId, VertexId};

/// A whole turn in a cone's STEP parameters, which are degrees round its axis.
const TURN: f64 = 360.0;

/// The sine of the angle between two faces' lines in a section below which they have no crossing
/// to read a blend's centre from.
const PARALLEL: f64 = 1e-9;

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

/// The section of a straight band between its rails, in the frame of a [`PlanarSection`].
struct Section {
    /// Where it leaves the two blended faces.
    contacts: [(f64, f64); 2],
    /// The centre of a round's arc; a chamfer's section is the straight line.
    centre: Option<(f64, f64)>,
}

impl Section {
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

/// The band of a circular edge between a plane and a cylinder or cone square to it: its section
/// turned about their axis. Its points are `(r, h)`, the distance from the axis and the height
/// along it from `origin`.
struct TurnedBand {
    origin: Point3,
    axis: Vec3,
    /// The direction from the axis to the corner's vertex.
    out: Vec3,
    /// The blended edge.
    edge: (f64, f64),
    /// Where the band leaves the two blended faces.
    contacts: [(f64, f64); 2],
}

impl TurnedBand {
    /// The band of the signed offsets `offsets` from `faces` that ends at `from`, a point of the
    /// edge. `None` where the faces are no plane and cylinder or cone square to it (as far as the
    /// edge reaches, within `tol`), and where the section reaches the axis.
    ///
    /// # Errors
    /// Those of the topology queries, the drops and the evaluations.
    fn of(
        k: &Kernel,
        target: &Brep,
        faces: [FaceId; 2],
        offsets: [f64; 2],
        from: Point3,
        tol: f64,
    ) -> Result<Option<Self>> {
        let (Some(first), Some(second)) = (
            target.face(faces[0])?.surface.as_ref(),
            target.face(faces[1])?.surface.as_ref(),
        ) else {
            return Ok(None);
        };
        let implicit = |s: &Surface| AnalyticSupport::of(s).map(|support| support.implicit());
        let (origin, axis, normal) = match (implicit(first), implicit(second)) {
            (Some(Implicit::Plane { normal, .. }), Some(Implicit::Cone { origin, axis, .. }))
            | (Some(Implicit::Cone { origin, axis, .. }), Some(Implicit::Plane { normal, .. })) => {
                (origin, axis, normal)
            }
            _ => return Ok(None),
        };
        let up = (from - origin).dot(axis);
        let across = from - origin - axis * up;
        let radius = across.length();
        let Ok(out) = across.unitize() else {
            return Ok(None);
        };
        // the plane is square to the axis: all of it the edge reaches is within `tol` of that
        let lean = normal.cross(axis).length() * radius;
        if lean.is_nan() || lean > tol {
            return Ok(None);
        }
        // each face's surface normal at the vertex, in the plane through the axis
        let mut normals = [(0.0, 0.0); 2];
        for (normal, surface) in normals.iter_mut().zip([first, second]) {
            let domain = surface.natural_uv_domain_with_nurb(k)?;
            let foot =
                surface.drop_point::<NoObject>(k, from, &domain, &DropPointOptions::default())?;
            if !foot.success {
                return Ok(None);
            }
            let n = surface.evaluate_normal(k, foot.result_uv, KnotSide::Left, KnotSide::Left)?;
            let (r, h) = (n.dot(out), n.dot(axis));
            let size = det::hypot(r, h);
            if size.is_nan() || size <= 0.0 {
                return Ok(None);
            }
            *normal = (r / size, h / size);
        }
        // the centre is off each face's line through the edge by its offset, and each contact is
        // the centre's foot on that line
        let [(a0, b0), (a1, b1)] = normals;
        let [o0, o1] = offsets;
        let sine = a0 * b1 - b0 * a1;
        if sine.is_nan() || sine.abs() <= PARALLEL {
            return Ok(None);
        }
        let centre = (
            radius + (o0 * b1 - b0 * o1) / sine,
            up + (a0 * o1 - o0 * a1) / sine,
        );
        let contacts = [
            (centre.0 - a0 * o0, centre.1 - b0 * o0),
            (centre.0 - a1 * o1, centre.1 - b1 * o1),
        ];
        let clear = contacts.iter().all(|c| c.0 > tol && c.1.is_finite());
        Ok(clear.then_some(Self {
            origin,
            axis,
            out,
            edge: (radius, up),
            contacts,
        }))
    }

    /// Whether the line through `low` and `high` may meet the band, within `tol`: whether it
    /// passes through the ring that holds the edge and both rails. The section lies in the
    /// triangle of those three points, a round's arc too, which the faces' lines touch at its
    /// ends. A value not finite may.
    fn may_meet(&self, [low, high]: [Point3; 2], tol: f64) -> bool {
        let [first, second] = self.contacts;
        let least_of = |a: f64, b: f64, c: f64| a.min(b).min(c) - tol;
        let most_of = |a: f64, b: f64, c: f64| a.max(b).max(c) + tol;
        let near_axis = least_of(first.0, second.0, self.edge.0);
        let far_out = most_of(first.0, second.0, self.edge.0);
        let bottom = least_of(first.1, second.1, self.edge.1);
        let top = most_of(first.1, second.1, self.edge.1);
        let (start, along) = (low - self.origin, high - low);
        let (up, climb) = (start.dot(self.axis), along.dot(self.axis));
        let (across, drift) = (start - self.axis * up, along - self.axis * climb);
        // the stretch of the line between the ring's two heights
        let (enter, leave) = if climb == 0.0 {
            if up < bottom || up > top {
                return false;
            }
            (f64::NEG_INFINITY, f64::INFINITY)
        } else {
            let (a, b) = ((bottom - up) / climb, (top - up) / climb);
            (a.min(b), a.max(b))
        };
        // the distance from the axis is convex along the line: least at the foot of the axis, or
        // at the end nearest it, and most at an end
        let away = |step: f64| (across + drift * step).length();
        let foot = -across.dot(drift) / drift.dot(drift);
        let nearest = away(foot.max(enter).min(leave));
        let farthest = away(enter).max(away(leave));
        let misses = nearest > far_out || farthest < near_axis;
        !misses
    }

    /// The whole circle of rail `rail`, starting across the axis from the corner's vertex.
    ///
    /// # Errors
    /// Those of making the circle.
    fn rail(&self, k: &Kernel, rail: usize) -> Result<Option<Curve>> {
        let Some(&(radius, height)) = self.contacts.get(rail) else {
            return Ok(None);
        };
        let start = self.out * -1.0;
        let circle = Ellipse::new_circle(
            k,
            self.origin + self.axis * height,
            start,
            self.axis.cross(start),
            Extent1d::from_min_max(0.0, TURN),
            radius,
            &EllipseOptions::default(),
        )?;
        Ok(Some(Curve::from(circle)))
    }
}

/// The band of a constant chamfer or round beside the corner it ends at.
enum Band {
    /// Of a straight edge between two planes, with the size of its section's offsets.
    Straight {
        planes: PlanarSection,
        offsets: [f64; 2],
        section: Section,
    },
    /// Of a circular edge between a plane and a cylinder or cone square to it.
    Turned(TurnedBand),
}

impl Band {
    /// The band of the signed offsets `offsets` from `faces` along `edge`, which ends at the
    /// corner's vertex `at`, a chamfer's (`flat`) or a round's. `None` where its section is not
    /// one of the two known.
    ///
    /// # Errors
    /// Those of the topology queries and of the sections.
    #[allow(clippy::too_many_arguments)] // the blend's edge as the solver holds it
    fn of(
        k: &Kernel,
        target: &Brep,
        edge: EdgeId,
        faces: [FaceId; 2],
        offsets: [f64; 2],
        flat: bool,
        at: VertexId,
        tol: f64,
    ) -> Result<Option<Self>> {
        // the blended edge is the one that ends at this corner
        if !edge::vertices(target, edge, None)?.contains(&Some(at)) {
            return Ok(None);
        }
        let Some(planes) = planar_section(k, target, edge, faces, offsets)? else {
            let from = vertex::point(target, at)?;
            let turned = TurnedBand::of(k, target, faces, offsets, from, tol)?;
            return Ok(turned.map(Self::Turned));
        };
        let (Some(c0), Some(c1)) = (planes.contact(0, offsets[0]), planes.contact(1, offsets[1]))
        else {
            return Ok(None);
        };
        let section = Section {
            contacts: [c0, c1].map(|c| in_section(&planes, c - planes.m)),
            centre: (!flat).then_some(planes.centre),
        };
        Ok(Some(Self::Straight {
            planes,
            offsets,
            section,
        }))
    }

    /// Whether the ruling from `low` to `high`, carried on both ways, may meet the band.
    fn may_meet(&self, [low, high]: [Point3; 2], tol: f64) -> bool {
        match self {
            Self::Straight {
                planes, section, ..
            } => section.may_meet(
                in_section(planes, low - planes.m),
                in_section(planes, high - low),
            ),
            Self::Turned(turned) => turned.may_meet([low, high], tol),
        }
    }

    /// Whether rail `rail` ends on `surface`, the wall continued by `distance`, at the corner's
    /// vertex `from`: within the edge's length and that distance of it, or the blend uses the
    /// edge up; round a circle, on the vertex's side of the axis.
    ///
    /// # Errors
    /// Those of making the rail and of its crossings.
    fn rail_ends_on(
        &self,
        k: &Kernel,
        rail: usize,
        surface: &Surface,
        from: Point3,
        distance: f64,
        tol: f64,
    ) -> Result<bool> {
        let curve = match self {
            Self::Straight {
                planes, offsets, ..
            } => {
                let contact = offsets
                    .get(rail)
                    .and_then(|&offset| planes.contact(rail, offset));
                let Some(contact) = contact else {
                    return Ok(false);
                };
                let near = contact + planes.d * (from - contact).dot(planes.d);
                let [e0, e1] = planes.ends;
                let reach = e0.distance(e1) + distance;
                Curve::from(Line::create_line_segment(
                    3,
                    near - planes.d * reach,
                    near + planes.d * reach,
                    None,
                )?)
            }
            Self::Turned(turned) => match turned.rail(k, rail)? {
                Some(circle) => circle,
                None => return Ok(false),
            },
        };
        let crossing = rail_crossing_nearest(k, &curve, surface, from, tol)?;
        Ok(crossing.is_some_and(|(_, end)| match self {
            Self::Straight { .. } => true,
            Self::Turned(turned) => (end - turned.origin).dot(turned.out) > 0.0,
        }))
    }
}

/// `grown`, the wall `own` continued by its own net, as the wall's own cylinder or cone where
/// that is proved, else as it came.
///
/// # Errors
/// Only a cancelled or unported step: without the label the End is built as before.
pub(super) fn on_own_label(k: &Kernel, own: &Surface, grown: Surface) -> Result<Surface> {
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
/// the constant chamfer or round `solver` ends between two of them at the corner's vertex `at`
/// (module docs). The blended face there runs tangent into the end face;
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
    let Some(band) = Band::of(k, target, edge, [f0, f1], offsets, flat, at, tol)? else {
        return Ok(None);
    };
    // the rail on the blended face across from the tangent one: the side edge `other` is that
    // face's edge with the wall
    let on_first = edge::edgeuse_of_face(target, other, Some(f0))?.is_some();
    let on_second = edge::edgeuse_of_face(target, other, Some(f1))?.is_some();
    let rail = match (on_first, on_second) {
        (true, false) => 0,
        (false, true) => 1,
        _ => return Ok(None),
    };
    // The end rib starts on the seam and never comes back to it: past its start it lies under
    // the tangent face, which has only the seam in common with the wall. So it stays on the wall
    // if it does not pass the ruling on the wall's far side, and every ruling is a line.
    let from = vertex::point(target, at)?;
    for [low, high] in side_rulings(k, own, &rulings)? {
        let along = high - low;
        if (from - low).cross(along).length() <= tol * along.length() {
            continue; // the seam
        }
        let past = band.may_meet([low, high], tol);
        eprintln!("PROBE vertex {at:?} far ruling {low:?} {high:?} met by the band: {past}");
        if past {
            return Ok(None);
        }
    }
    let surface = own.extended_sides(k, rulings.sides, how, distance)?.surface;
    if !band.rail_ends_on(k, rail, &surface, from, distance, tol)? {
        return Ok(None);
    }
    Ok(Some(AlongChords {
        surface: on_own_label(k, own, surface)?,
        sides: rulings.sides,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line through `low` and `high` against the band of an edge at radius 50 and height 12
    /// about z, cut back 1 along the top and 1 down the wall: the ring from 50 to 51 and from 11
    /// to 12.
    fn meets(low: [f64; 3], high: [f64; 3]) -> bool {
        let band = TurnedBand {
            origin: Vec3::ZERO,
            axis: Vec3::Z,
            out: Vec3::new(0.0, -1.0, 0.0),
            edge: (50.0, 12.0),
            contacts: [(51.0, 12.0), (50.0, 11.0)],
        };
        band.may_meet([low, high].map(Vec3::from_array), 1e-9)
    }

    /// Level lines pass under, over, inside of and across the ring; a line along the axis stands
    /// inside, in, or outside of it; a sloped one goes through its heights at one place only.
    #[test]
    fn a_line_meets_a_turned_band_only_through_its_ring() {
        // a pocket's far ruling, at the floor, and one at the band's own height
        assert!(!meets([10.0, -50.0, 8.0], [10.0, -30.0, 8.0]));
        assert!(!meets([10.0, -50.0, 12.5], [10.0, -30.0, 12.5]));
        assert!(meets([10.0, -50.0, 11.5], [10.0, -30.0, 11.5]));
        // past the ring's outside
        assert!(!meets([51.5, 0.0, 11.5], [51.5, 1.0, 11.5]));
        // along the axis
        assert!(!meets([0.0, 49.0, 0.0], [0.0, 49.0, 1.0]));
        assert!(meets([0.0, 50.5, 0.0], [0.0, 50.5, 1.0]));
        assert!(!meets([0.0, 52.0, 0.0], [0.0, 52.0, 1.0]));
        // out by 1 for each 1 up: at the radii 50 to 51 between the heights 11 and 12, or 40 to 41
        assert!(meets([39.0, 0.0, 0.0], [40.0, 0.0, 1.0]));
        assert!(!meets([29.0, 0.0, 0.0], [30.0, 0.0, 1.0]));
        // not a number: it may
        assert!(meets([f64::NAN, 0.0, 11.5], [1.0, 0.0, 11.5]));
    }

    /// The straight section from (0, 0) to (3, 4), and the quarter round about (0, 0) from (5, 0)
    /// to (0, 5): a line meets the section, not its chord carried on or the rest of the circle.
    #[test]
    fn a_line_meets_a_straight_band_only_between_its_rails() {
        let flat = Section {
            contacts: [(0.0, 0.0), (3.0, 4.0)],
            centre: None,
        };
        assert!(flat.may_meet((1.0, 0.0), (0.0, 1.0)));
        assert!(!flat.may_meet((3.5, 0.0), (0.0, 1.0)));
        let round = Section {
            contacts: [(5.0, 0.0), (0.0, 5.0)],
            centre: Some((0.0, 0.0)),
        };
        assert!(round.may_meet((4.0, 0.0), (0.0, 1.0)));
        assert!(!round.may_meet((-4.0, 0.0), (0.0, 1.0)));
        assert!(!round.may_meet((6.0, 0.0), (0.0, 1.0)));
        // along the blended edge: not told
        assert!(round.may_meet((9.0, 9.0), (0.0, 0.0)));
    }
}
