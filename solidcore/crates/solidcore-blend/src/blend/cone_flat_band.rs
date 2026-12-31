//! The chamfer between a flat and the round side of a cone or a cylinder in closed form, as the
//! sections of a tool that cuts it: for an edge along which no ball's trace holds its sizes.
//!
//! Not upstream (solidcore's, tangency-labs/solidcraft#42377 and #43332). A flat cut on a tapered shaft
//! meets it along two edges, and a trace along one of them can end on the other. Nothing is traced
//! or solved here: each line of the chamfer follows from the angle about the axis alone.
//!
//! # The lines
//!
//! Along one straight line of the cone (its generator at an angle) the outward normal `n` is the same
//! all the way. With `m` the flat's outward normal, `d = n.m` and `S = sqrt(1 - d^2)`, the section square
//! to both faces has their tangents crossing at `M`, the contact `Q` on the cone the distance `c` asked
//! along it from `M`, and the contact `P` on the flat the distance `f` asked along it. `M` is on the
//! flat, so `Q` is `c S` in from it. How far in a point is grows evenly along the generator, so
//! that names one point `Q`, and then
//!
//! `M = Q + (m - d n) c / S`, `P = M - (n - d m) f / S`.
//!
//! These are the sections of a chamfer held at every station (`chamfer`'s setbacks): both contacts are
//! the distances asked from the same `M`, in the plane square to both faces.
//!
//! # The tool
//!
//! Each section of the tool is a triangle in that plane: the line `PQ` made longer at both ends, and
//! a corner past `M`. The line's ends are outside the part, one past the flat and one past the
//! cone's tangent plane, and so is the corner past both. So the two other sides are outside a part
//! that lies within the flat and the cone, and only the side through `PQ` cuts it. The sections run on
//! past both ends of the edge until all of each is past the face there. Where they would fold over
//! each other first, there is no tool: the chamfer meets another one, or doubles back, and is not this.
//!
//! Where the part goes on past an end of the edge (a boss stands on a plate, a flat stops at a shelf
//! under the boss's head), the edge runs into a wall, and the chamfer stops there. The tool runs on
//! through that wall like past any end, and is cut off along it ([`Wall`]): what is left of the tool
//! touches the wall and takes nothing behind it. A wall is flat or a cylinder, hollow or round. Between a
//! cylinder and a flat that leans little against its axis, the sections go far along the edge by a small
//! turn about the axis, so the sections past a wall start from the last one that is all behind it.
//!
//! A contact on the flat that is past the other edge is not on the face: that chamfer is too large, and has
//! no tool either.
//!
//! The angle goes by even steps of `asinh(tan)` from the line of the cone nearest the flat, where the two
//! edges would meet. Those are close together where the edge bends most and spread out where it
//! runs straight.

use crate::blend::chamfer_reach::far_box;
use crate::blend::chamfer_side::outward;
use crate::blend::fillet_solver::p5::is_concave_edge;
use crate::error::Result;
use crate::kernel::Kernel;
use crate::math::{det, Point3, Vec3};
use crate::surface::implicit::{AnalyticSupport, Implicit};
use crate::surface::procedural_blend::chamfer::ChamferSize;
use crate::topology::edgeuse::p1 as eu1;
use crate::topology::face::p2 as face2;
use crate::topology::{edge, vertex, EdgeId, FaceId, VertexId};
use crate::Brep;

const OP: &str = "blend::cone_flat_band";

/// How much longer than `PQ` its line is at each end, as a part of it.
const OVERHANG: f64 = 0.1;

/// How far past `M` the third corner is, as a part of the distance from the middle of `PQ` to `M`.
const PAST_THE_CROSSING: f64 = 0.25;

/// How far past the face at an end of the edge the sections there are, as a part of `c + f`.
const PAST_THE_END: f64 = 0.05;

/// How many sections are past each end by that much.
const SECTIONS_PAST: usize = 2;

/// The edge's own length in steps, for finding how far the sections run on.
const EDGE_STEPS: f64 = 64.0;

/// The most steps past an end: four times the edge's own.
const MOST_PAST: usize = 256;

/// The same where the part goes on past that end. By a small turn the sections go far along an edge on a
/// flat that leans little, so the way to the wall can be many times the edge's steps.
const MOST_PAST_A_WALL: usize = 4096;

/// The most a flat leans against a cylinder's axis, as the sine of the angle between them, for an edge
/// that [`runs_on_far`].
const LEANS_LITTLE: f64 = 0.1;

/// How many times as long as the edge half the loop is that it is part of, for an edge that
/// [`runs_on_far`].
const FAR: f64 = 4.0;

/// The steps from the first section to the last: the first of these that is close enough.
const STEPS: [usize; 3] = [64, 128, 256];

/// How far the loft through the tool's sections may be from the chamfer, as a part of what the part's points
/// are told apart by.
const OFF_THE_LINES: f64 = 0.1;

/// In how many steps the tool is gone along for the lines a chamfer made another way is held to
/// ([`OwnLines::between`]).
const LINES: usize = 48;

/// The least sine between the two faces' normals, and the least rate (a sine too) at which a generator
/// leaves the flat, for which a section is worked out: below, rounding moves it.
const LEAST_SINE: f64 = 1e-4;

/// A flat and a cone's or cylinder's side, and the distances asked along them.
#[derive(Debug, Clone, Copy)]
struct Supports {
    /// The point of the axis where the radius is `radius`.
    origin: Point3,
    axis: Vec3,
    radius: f64,
    /// How much the radius grows by a unit along the axis.
    slope: f64,
    /// Unit, square to the axis: from it to the line of the cone the angle is measured from.
    towards: Vec3,
    /// Square to `axis` and `towards`.
    across: Vec3,
    /// A point of the flat.
    flat: Point3,
    /// The flat's outward unit normal, `m`.
    normal: Vec3,
    /// The distance along the cone, `c`, and along the flat, `f`.
    sizes: [f64; 2],
}

/// The chamfer's section at one angle.
#[derive(Debug, Clone, Copy)]
struct Station {
    /// The contacts on the flat and on the cone, `P` and `Q`.
    feet: [Point3; 2],
    /// Where the tangents cross, `M`.
    cross: Point3,
    /// The unit normal of the section's plane.
    along: Vec3,
}

/// What stops a chamfer at an end of its edge: a face of the part that looks back along the edge.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stop {
    /// The flat through `origin`; the unit `into` points into the part, away from the edge.
    Flat { origin: Point3, into: Vec3 },
    /// The cylinder about `axis` through `origin`: the wall of a hole or a hollow, with the edge inside, or
    /// a round wall, with the edge outside.
    Round {
        origin: Point3,
        axis: Vec3,
        radius: f64,
        hollow: bool,
    },
}

impl Stop {
    /// How far `x` is behind the wall; negative on the edge's side of it.
    fn behind(&self, x: Point3) -> f64 {
        match *self {
            Self::Flat { origin, into } => (x - origin).dot(into),
            Self::Round {
                origin,
                axis,
                radius,
                hollow,
            } => {
                let out = x - origin;
                let off = (out - axis * out.dot(axis)).length() - radius;
                if hollow {
                    off
                } else {
                    -off
                }
            }
        }
    }

    /// The body that cuts a tool within `span` of `at`, a point of the wall, off along it.
    fn wall(self, at: Point3, span: f64) -> Result<Wall> {
        match self {
            Self::Flat { into, .. } => {
                let (corner, lengths, frame) = far_box(at - into * self.behind(at), into, span)?;
                Ok(Wall {
                    stop: self,
                    shape: WallShape::Block { corner, lengths },
                    frame,
                    keeps_inside: false,
                })
            }
            Self::Round {
                origin,
                axis,
                radius,
                hollow,
            } => {
                let along = (at - origin).dot(axis);
                let foot = origin + axis * along;
                // the seam of the cylinder made is across from the tool
                let x = (foot - at).unitize()?;
                let y = axis.cross(x);
                Ok(Wall {
                    stop: self,
                    shape: WallShape::Cylinder {
                        base: [0.0, 0.0, -2.0 * span],
                        radius,
                        height: 4.0 * span,
                    },
                    frame: [
                        [x.x, x.y, x.z, 0.0],
                        [y.x, y.y, y.z, 0.0],
                        [axis.x, axis.y, axis.z, 0.0],
                        [foot.x, foot.y, foot.z, 1.0],
                    ],
                    keeps_inside: hollow,
                })
            }
        }
    }
}

/// The shape of a [`Wall`]'s body before it is placed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WallShape {
    /// A box: a corner and its lengths.
    Block {
        /// The corner with the least coordinates.
        corner: [f64; 3],
        /// The lengths along x, y and z.
        lengths: [f64; 3],
    },
    /// A cylinder about z.
    Cylinder {
        /// The middle of its lower end.
        base: [f64; 3],
        /// Its radius.
        radius: f64,
        /// Its height.
        height: f64,
    },
}

/// The body that cuts the tool off along a face the edge ends at, where the part goes on behind it
/// (module docs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wall {
    stop: Stop,
    /// The body, before `frame`.
    pub shape: WallShape,
    /// Where it goes: the images of x, y and z, then of the origin.
    pub frame: [[f64; 4]; 4],
    /// Whether the part of the tool inside the body is the one that cuts; else the part outside.
    pub keeps_inside: bool,
}

/// An end of the edge.
#[derive(Debug, Clone, Copy)]
struct End {
    at: Point3,
    /// The unit normal there of the face the edge ends at, pointing away from the edge.
    out: Vec3,
    /// That face, where the part goes on behind it.
    stop: Option<Stop>,
}

impl End {
    /// How far `x` is past this end: past the tangent plane of a face at which the part ends, or behind a
    /// wall.
    fn past(&self, x: Point3) -> f64 {
        match &self.stop {
            None => (x - self.at).dot(self.out),
            Some(stop) => stop.behind(x),
        }
    }
}

impl Station {
    /// Whether all of the tool's section is past `end` by `clear`.
    fn is_past(&self, end: &End, clear: f64) -> bool {
        self.corners().iter().all(|x| end.past(*x) >= clear)
    }

    /// The tool's triangle: the end of the chamfer's line past the flat, that past the cone, the corner.
    fn corners(&self) -> [Point3; 3] {
        let [p, q] = self.feet;
        let over = (q - p) * OVERHANG;
        let middle = p + (q - p) * 0.5;
        [
            p - over,
            q + over,
            self.cross + (self.cross - middle) * PAST_THE_CROSSING,
        ]
    }

    /// Whether all of `next` is on the side of this section that `along * sense` points to, and all of
    /// this is on the other side of `next`: the tool between them does not fold.
    fn before(&self, next: &Station, sense: f64) -> bool {
        next.corners()
            .iter()
            .all(|x| (*x - self.cross).dot(self.along) * sense > 0.0)
            && self
                .corners()
                .iter()
                .all(|x| (*x - next.cross).dot(next.along) * sense < 0.0)
    }
}

impl Supports {
    /// The angle's measure at `p`, a point of the edge; `None` a quarter turn or more from the line it is
    /// measured from.
    fn measure(&self, p: Point3) -> Option<f64> {
        let out = p - self.origin;
        let near = out.dot(self.towards);
        (near > 0.0).then(|| det::asinh(out.dot(self.across) / near))
    }

    /// The section at the measure `s` of the angle (module docs); `None` where there is none.
    fn at(&self, s: f64) -> Option<Station> {
        let [along_cone, along_flat] = self.sizes;
        let tan = det::sinh(s);
        let cos = 1.0 / det::hypot(1.0, tan);
        let out = self.towards * cos + self.across * (tan * cos);
        let n = (out - self.axis * self.slope) * (1.0 / det::hypot(1.0, self.slope));
        let m = self.normal;
        let d = n.dot(m);
        let sine = det::sqrt((1.0 - d * d).max(0.0));
        // the generator, by the way along the axis, and how far in from the flat its points are
        let foot = self.origin + out * self.radius;
        let way = self.axis + out * self.slope;
        let rate = -way.dot(m);
        if !(sine > LEAST_SINE && rate.abs() > LEAST_SINE) {
            return None;
        }
        let up = (along_cone * sine - (self.flat - foot).dot(m)) / rate;
        let radius = self.radius + self.slope * up;
        if !(radius > 0.0 && radius.is_finite()) {
            return None;
        }
        let on_cone = foot + way * up;
        let cross = on_cone + (m - n * d) * (along_cone / sine);
        let on_flat = cross - (n - m * d) * (along_flat / sine);
        Some(Station {
            feet: [on_flat, on_cone],
            cross,
            along: m.cross(n) * (1.0 / sine),
        })
    }

    /// Whether `p`, a point of the flat's plane, is on the flat of the part: within the cone.
    fn on_the_flat(&self, p: Point3) -> bool {
        let out = p - self.origin;
        let up = out.dot(self.axis);
        (out - self.axis * up).length() < self.radius + self.slope * up
    }

    /// Whether the chamfer's line stays on the flat between the measures `from` and `to`, by even steps,
    /// wherever it is not past one of `ends`.
    fn fits(&self, from: f64, to: f64, ends: &[End; 2]) -> bool {
        let [steps, ..] = STEPS;
        (0..=steps).all(|i| {
            let s = from + (to - from) * (i as f64 / steps as f64);
            self.at(s).is_some_and(|here| {
                let [p, _] = here.feet;
                self.on_the_flat(p) || ends.iter().any(|end| end.past(p) > 0.0)
            })
        })
    }

    /// The measure of the last section past the end `from` of the edge, going by `step`: all of it, and
    /// of the one before, past `end` by `clear`. `None` where the sections fold or end first.
    fn past(&self, from: f64, step: f64, sense: f64, end: &End, clear: f64) -> Option<f64> {
        let mut s = from;
        let most = if end.stop.is_some() {
            // the section at the end's own angle can be far behind the wall: from the last that is not
            for _ in 0..MOST_PAST_A_WALL {
                let nearer = self.at(s - step);
                if !nearer.is_some_and(|station| station.is_past(end, clear)) {
                    break;
                }
                s -= step;
            }
            if s != from {
                return Some(s + step);
            }
            MOST_PAST_A_WALL
        } else {
            MOST_PAST
        };
        let mut last = self.at(s)?;
        let mut beyond = None;
        let mut met = 0;
        for _ in 0..most {
            let next = s + step;
            let Some(station) = self.at(next) else {
                break;
            };
            let follows = if step > 0.0 {
                last.before(&station, sense)
            } else {
                station.before(&last, sense)
            };
            if !follows {
                break;
            }
            (s, last) = (next, station);
            if station.is_past(end, clear) {
                beyond = Some(s);
                met += 1;
                if met >= SECTIONS_PAST {
                    break;
                }
            }
        }
        beyond
    }

    /// The tool's sections between the measures `from` and `to`, close enough together that a cubic through
    /// them is within `tol` of the chamfer half way between, or `None`: where they fold, or where no
    /// number of steps tried is enough.
    fn sections(&self, from: f64, to: f64, sense: f64, tol: f64) -> Option<Vec<[Point3; 3]>> {
        for steps in STEPS {
            let measure = |i: f64| from + (to - from) * (i / steps as f64);
            let stations: Vec<Station> = (0..=steps)
                .map(|i| self.at(measure(i as f64)))
                .collect::<Option<_>>()?;
            let follow = |w: &[Station]| matches!(w, [a, b] if a.before(b, sense));
            if !stations.windows(2).all(follow) {
                return None;
            }
            let corners: Vec<[Point3; 3]> = stations.iter().map(Station::corners).collect();
            let mut off = 0.0_f64;
            for (i, w) in corners.windows(4).enumerate() {
                let &[a, b, c, d] = w else {
                    continue;
                };
                let half = self.at(measure(i as f64 + 1.5))?.corners();
                for ((((a, b), c), d), half) in a.iter().zip(b).zip(c).zip(d).zip(half) {
                    // the cubic through four even steps, at the middle
                    let cubic = ((b + c) * 9.0 - (*a + d)) * (1.0 / 16.0);
                    off = off.max(cubic.distance(half));
                }
            }
            if off <= tol {
                return Some(corners);
            }
        }
        None
    }
}

/// A chamfer by its own lines ([`own_lines`]).
#[derive(Debug, Clone, PartialEq)]
pub struct OwnLines {
    /// The sections of the tool that cuts it: the corners of each triangle, the side from the first to
    /// the second being the chamfer. They go round alike, to the left seen from the last section.
    pub tool: Vec<[Point3; 3]>,
    /// The chamfer's lines at even steps of the angle, from the contact on the flat to that on the cone, where
    /// both are short of the faces at the ends.
    pub between: Vec<[Point3; 2]>,
    /// The bodies that cut the tool off where the edge runs into the part, one for each such end.
    pub walls: Vec<Wall>,
    /// The smaller of the two distances asked.
    smaller: f64,
}

impl OwnLines {
    /// The contact on the flat, the middle and the contact on the cone of each of the lines
    /// [`Self::between`].
    #[must_use]
    pub fn marks(&self) -> Vec<Point3> {
        self.between
            .iter()
            .flat_map(|&[p, q]| [p, p + (q - p) * 0.5, q])
            .collect()
    }

    /// The length that is `part` of the smaller distance asked.
    #[must_use]
    pub fn part_of_the_smaller(&self, part: f64) -> f64 {
        part * self.smaller
    }

    /// Whether `p` is on one of the walls the tool is cut off along, to within `tol`.
    #[must_use]
    pub fn on_a_wall(&self, p: Point3, tol: f64) -> bool {
        self.walls
            .iter()
            .any(|wall| wall.stop.behind(p).abs() <= tol)
    }
}

/// What [`chamfer_lines`] finds.
#[derive(Debug, Clone, PartialEq)]
pub enum ChamferLines {
    /// The chamfer is not one of these ([`own_lines`]).
    None,
    /// It is one that runs into a wall, and somewhere between its ends it is wider than the flat.
    WiderThanTheFlat,
    /// Its lines.
    Found(OwnLines),
}

/// Whether a trace along `e` that runs on past its ends goes far: `e` is between a flat and a cylinder
/// that leans little against it, so the two meet in a loop many times as long as the edge. A trace ends
/// where its faces do, and those have no end near the edge's.
///
/// # Errors
///
/// Those of the topology reads.
pub fn runs_on_far(b: &Brep, e: EdgeId) -> Result<bool> {
    let mut round = None;
    let mut flat = None;
    for f in edge::faces(b, e, None)? {
        let support = face2::surface(b, f)?.and_then(AnalyticSupport::of);
        match support.map(|a| a.implicit()) {
            Some(Implicit::Plane { normal, .. }) if flat.is_none() => flat = Some(normal),
            Some(Implicit::Cone {
                axis,
                radius,
                tan_angle: 0.0,
                ..
            }) if round.is_none() => round = Some((axis, radius)),
            _ => return Ok(false),
        }
    }
    let (Some((axis, radius)), Some(normal)) = (round, flat) else {
        return Ok(false);
    };
    let (Some(start), Some(end)) = edge::start_end_vertices(b, e)? else {
        return Ok(false);
    };
    let lean = axis.dot(normal).abs();
    if start == end || !(lean > LEAST_SINE && lean < LEANS_LITTLE) {
        return Ok(false);
    }
    let across = vertex::point(b, start)?.distance(vertex::point(b, end)?);
    Ok(radius > FAR * across * lean)
}

/// The one face at the end `v` of `e` that is not in `own`, and its outward normal there; `None` where
/// there are more, or none.
fn end_face(
    k: &Kernel,
    b: &mut Brep,
    e: EdgeId,
    v: VertexId,
    own: [FaceId; 2],
) -> Result<Option<(FaceId, Vec3)>> {
    let mut found: Option<(FaceId, Vec3)> = None;
    for x in vertex::edges(b, v, None)? {
        k.check_cancelled(OP)?;
        if x == e {
            continue;
        }
        let (start, _) = edge::start_end_vertices(b, x)?;
        let interval = b.edge(x)?.interval;
        let at = if start == Some(v) {
            interval.min()
        } else {
            interval.max()
        };
        for eu in b.edge(x)?.edgeuses.clone() {
            let Some(f) = eu1::face(b, eu)?.filter(|f| !own.contains(f)) else {
                continue;
            };
            match found {
                None => found = Some(outward(k, b, eu, at)?),
                Some((seen, _)) if seen == f => {}
                Some(_) => return Ok(None),
            }
        }
    }
    Ok(found)
}

/// The end `v` of `e`, whose middle is `middle`: with the wall there, where the face it ends at looks back
/// along it. `None` where more than one other face meets the end, or that wall is not flat nor a
/// cylinder.
fn end_of(
    k: &Kernel,
    b: &mut Brep,
    e: EdgeId,
    v: VertexId,
    own: [FaceId; 2],
    middle: Point3,
) -> Result<Option<End>> {
    let Some((f, normal)) = end_face(k, b, e, v, own)? else {
        return Ok(None);
    };
    let at = vertex::point(b, v)?;
    if (at - middle).dot(normal) > 0.0 {
        return Ok(Some(End {
            at,
            out: normal,
            stop: None,
        }));
    }
    let support = face2::surface(b, f)?.and_then(AnalyticSupport::of);
    let stop = match support.map(|a| a.implicit()) {
        Some(Implicit::Plane { origin, normal: n }) => Stop::Flat {
            origin,
            into: n * -n.dot(normal).signum(),
        },
        Some(Implicit::Cone {
            origin,
            axis,
            radius,
            tan_angle: 0.0,
        }) => {
            let out = at - origin;
            Stop::Round {
                origin,
                axis,
                radius,
                hollow: (out - axis * out.dot(axis)).dot(normal) < 0.0,
            }
        }
        _ => return Ok(None),
    };
    let end = End {
        at,
        out: -normal,
        stop: Some(stop),
    };
    // the wall is at the end and the edge before it
    Ok((end.past(middle) < 0.0).then_some(end))
}

/// The lines of the chamfer of `e` by `size`, its first distance along `first` ([`chamfer_lines`]), where
/// it has them.
///
/// # Errors
///
/// Those of the topology reads and the evaluations.
pub fn own_lines(
    k: &Kernel,
    b: &mut Brep,
    e: EdgeId,
    first: FaceId,
    size: ChamferSize,
) -> Result<Option<OwnLines>> {
    Ok(match chamfer_lines(k, b, e, first, size)? {
        ChamferLines::Found(lines) => Some(lines),
        ChamferLines::None | ChamferLines::WiderThanTheFlat => None,
    })
}

/// The chamfer of `e` by `size`, its first distance along `first`, by its own lines (module docs). A loft
/// of degree three through the tool's sections is within [`OFF_THE_LINES`] of the part's tolerance of
/// the chamfer.
///
/// [`ChamferLines::None`] for a chamfer that is not this one: sizes that are not two distances, faces that are not a
/// flat and the outside of a cone or a cylinder, a straight or closed edge, a concave one (its
/// chamfer fills the corner, on the other side of both faces), one that goes a quarter turn
/// or more round the cone from where it is nearest the flat, an end where more than one other face
/// meets it or whose face looks back along it and is neither flat nor a cylinder, a chamfer wider than
/// the flat (told apart where it runs into a wall), or sections that fold before they are past its ends.
/// Nothing here says that the part has no other material in the tool's way: the caller looks.
///
/// # Errors
///
/// Those of the topology reads and the evaluations.
pub fn chamfer_lines(
    k: &Kernel,
    b: &mut Brep,
    e: EdgeId,
    first: FaceId,
    size: ChamferSize,
) -> Result<ChamferLines> {
    let ChamferSize::Distances([one, two]) = size else {
        return Ok(ChamferLines::None);
    };
    let (Some(start), Some(end)) = edge::start_end_vertices(b, e)? else {
        return Ok(ChamferLines::None);
    };
    if start == end {
        return Ok(ChamferLines::None);
    }
    let middle = b.edge(e)?.interval.evaluate(0.5);
    let Some(curve) = b.edge(e)?.curve.as_ref() else {
        return Ok(ChamferLines::None);
    };
    let at_middle = curve.evaluate_point(k, middle)?;
    let mut cone = None;
    let mut flat = None;
    for eu in b.edge(e)?.edgeuses.clone() {
        if eu1::face(b, eu)?.is_none() {
            return Ok(ChamferLines::None);
        }
        let (f, normal) = outward(k, b, eu, middle)?;
        let Some(surface) = face2::surface(b, f)? else {
            return Ok(ChamferLines::None);
        };
        match AnalyticSupport::of(surface).map(|a| a.implicit()) {
            Some(Implicit::Plane { origin, normal: n }) => {
                let n = n * n.dot(normal).signum();
                flat = Some((f, origin, n));
            }
            Some(Implicit::Cone {
                origin,
                axis,
                radius,
                tan_angle,
            }) => {
                let out = at_middle - origin;
                // the outside of a round side only: a hole's wall looks at the axis
                if (out - axis * out.dot(axis)).dot(normal) <= 0.0 {
                    return Ok(ChamferLines::None);
                }
                cone = Some((f, origin, axis, radius, tan_angle));
            }
            _ => return Ok(ChamferLines::None),
        }
    }
    let (Some((on_cone, origin, axis, radius, slope)), Some((on_flat, flat, normal))) =
        (cone, flat)
    else {
        return Ok(ChamferLines::None);
    };
    let sizes = if first == on_cone {
        [one, two]
    } else if first == on_flat {
        [two, one]
    } else {
        return Ok(ChamferLines::None);
    };
    let square = normal - axis * normal.dot(axis);
    if square.length() <= LEAST_SINE {
        return Ok(ChamferLines::None);
    }
    let mut towards = square.unitize()?;
    if (at_middle - origin).dot(towards) < 0.0 {
        towards = -towards;
    }
    let supports = Supports {
        origin,
        axis,
        radius,
        slope,
        towards,
        across: axis.cross(towards),
        flat,
        normal,
        sizes,
    };
    if is_concave_edge(k, b, e)? {
        return Ok(ChamferLines::None);
    }
    let own = [on_cone, on_flat];
    let (Some(first_end), Some(last_end)) = (
        end_of(k, b, e, start, own, at_middle)?,
        end_of(k, b, e, end, own, at_middle)?,
    ) else {
        return Ok(ChamferLines::None);
    };
    let (Some(from), Some(half), Some(to)) = (
        supports.measure(first_end.at),
        supports.measure(at_middle),
        supports.measure(last_end.at),
    ) else {
        return Ok(ChamferLines::None);
    };
    if (half - from) * (to - half) <= 0.0 {
        return Ok(ChamferLines::None);
    }
    // by rising measure
    let ((from, near), (to, far)) = if from < to {
        ((from, first_end), (to, last_end))
    } else {
        ((to, last_end), (from, first_end))
    };
    let (Some(low), Some(high)) = (supports.at(from), supports.at(to)) else {
        return Ok(ChamferLines::None);
    };
    let sense = (high.cross - low.cross).dot(low.along).signum();
    let step = (to - from) / EDGE_STEPS;
    let clear = PAST_THE_END * (one + two);
    let (Some(from), Some(to)) = (
        supports.past(from, -step, sense, &near, clear),
        supports.past(to, step, sense, &far, clear),
    ) else {
        return Ok(ChamferLines::None);
    };
    k.check_cancelled(OP)?;
    if from >= to {
        return Ok(ChamferLines::None);
    }
    let ends = [near, far];
    if !supports.fits(from, to, &ends) {
        return Ok(if ends.iter().any(|end| end.stop.is_some()) {
            ChamferLines::WiderThanTheFlat
        } else {
            ChamferLines::None
        });
    }
    let Some(mut tool) = supports.sections(from, to, sense, OFF_THE_LINES * b.tolerance()) else {
        return Ok(ChamferLines::None);
    };
    // (the contacts lie on other lines of the cone than the edge at their height: on a slim cone all
    // those between the ends can be past the edge's own angles, so all the tool's are gone through)
    k.check_cancelled(OP)?;
    let short_of_the_ends = |x: &Point3| ends.iter().all(|end| end.past(*x) < 0.0);
    let between = (1..LINES)
        .filter_map(|i| supports.at(from + (to - from) * (i as f64 / LINES as f64)))
        .map(|here| here.feet)
        .filter(|feet| feet.iter().all(short_of_the_ends))
        .collect();
    // to the left about the way the sections go
    let left = tool
        .first()
        .is_some_and(|&[p, q, corner]| (q - p).cross(corner - p).dot(low.along) * sense > 0.0);
    if !left {
        // the same triangles from the other end of the chamfer's line
        for [p, q, _] in &mut tool {
            std::mem::swap(p, q);
        }
    }
    let mut walls = Vec::new();
    for end in ends {
        if let Some(stop) = end.stop {
            let span = tool
                .iter()
                .flatten()
                .map(|x| x.distance(end.at))
                .fold(0.0, f64::max);
            walls.push(stop.wall(end.at, span)?);
        }
    }
    Ok(ChamferLines::Found(OwnLines {
        tool,
        between,
        walls,
        smaller: one.min(two),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cone about +Z of radius 9.4 at z = 0 and 7.1 at z = 13, the flat y = -6.2 cut on it, chamfered 1.1
    /// along the cone and 0.8 along the flat, at the edge on the side `side` of x.
    fn shaft(side: f64) -> Supports {
        Supports {
            origin: Vec3::ZERO,
            axis: Vec3::Z,
            radius: 9.4,
            slope: (7.1 - 9.4) / 13.0,
            towards: -Vec3::Y,
            across: Vec3::X * side,
            flat: Vec3::new(0.0, -6.2, 0.0),
            normal: -Vec3::Y,
            sizes: [1.1, 0.8],
        }
    }

    /// An end at `at` where the part ends, its face looking to `out`.
    fn open_end(at: Point3, out: Vec3) -> End {
        End {
            at,
            out,
            stop: None,
        }
    }

    /// Where the edge is at the height `z`.
    fn edge_point(side: f64, z: f64) -> Point3 {
        let r = 9.4 + (7.1 - 9.4) * z / 13.0;
        Vec3::new(side * (r * r - 6.2 * 6.2).sqrt(), -6.2, z)
    }

    /// All along the edge, and the same on both: each contact is on its face, and as far from where the
    /// tangents cross as was asked, along its face.
    #[test]
    fn both_distances_are_kept_at_every_section_on_either_edge() {
        for side in [1.0, -1.0] {
            let s = shaft(side);
            for i in 0..=20 {
                let z = 13.0 * f64::from(i) / 20.0;
                let here = s.at(s.measure(edge_point(side, z)).unwrap()).unwrap();
                let [p, q] = here.feet;
                assert!((p.y + 6.2).abs() < 1e-12 && (here.cross.y + 6.2).abs() < 1e-12);
                let radius = 9.4 + s.slope * q.z;
                assert!((det::hypot(q.x, q.y) - radius).abs() < 1e-12);
                assert!((q.distance(here.cross) - 1.1).abs() < 1e-12);
                assert!((p.distance(here.cross) - 0.8).abs() < 1e-12);
                // square to the cone's normal at q, so along its tangent plane
                let n = Vec3::new(q.x / radius, q.y / radius, -s.slope);
                assert!((here.cross - q).dot(n).abs() < 1e-12);
                assert!(q.x * side > 0.0 && p.x * side > 0.0);
            }
        }
    }

    /// The sections run past both flat ends without folding, and only the chamfer's side of the tool is
    /// within the shaft: the other corners are outside the flat or the cone.
    #[test]
    fn the_tool_runs_past_both_ends_and_cuts_with_one_side_only() {
        let s = shaft(1.0);
        let [top, foot] = [13.0, 0.0].map(|z| edge_point(1.0, z));
        let (from, to) = (s.measure(top).unwrap(), s.measure(foot).unwrap());
        assert!(from < to);
        let along = s.at(from).unwrap().along;
        let sense = (foot - top).dot(along).signum();
        let step = (to - from) / EDGE_STEPS;
        let ends = [open_end(top, Vec3::Z), open_end(foot, -Vec3::Z)];
        let from = s.past(from, -step, sense, &ends[0], 0.1).unwrap();
        let to = s.past(to, step, sense, &ends[1], 0.1).unwrap();
        assert!(s.fits(from, to, &ends));
        let sections = s.sections(from, to, sense, 1e-6).unwrap();
        assert!(sections.first().unwrap().iter().all(|x| x.z > 13.05));
        assert!(sections.last().unwrap().iter().all(|x| x.z < -0.05));
        for [p, q, corner] in sections {
            let past_cone = |x: Point3| det::hypot(x.x, x.y) - (9.4 + s.slope * x.z);
            assert!(p.y < -6.2 && corner.y < -6.2);
            assert!(past_cone(q) > 0.0 && past_cone(corner) > 0.0);
        }
    }

    /// The flat is 6.92 wide at its narrow end. A chamfer 6.5 along it fits there, one 7.5 along it goes
    /// past the other edge.
    #[test]
    fn a_chamfer_wider_than_the_flat_does_not_fit() {
        let mut s = shaft(1.0);
        let [top, foot] = [13.0, 0.0].map(|z| edge_point(1.0, z));
        let (from, to) = (s.measure(top).unwrap(), s.measure(foot).unwrap());
        let ends = [open_end(top, Vec3::Z), open_end(foot, -Vec3::Z)];
        for (along_flat, fits) in [(6.5, true), (7.5, false)] {
            s.sizes = [0.5, along_flat];
            assert_eq!(s.fits(from, to, &ends), fits, "{along_flat}");
        }
    }

    /// A chamfer as wide as the narrow end of the flat meets the one on the other edge before it is past
    /// that end: no tool.
    #[test]
    fn sections_that_meet_the_other_edge_before_the_end_are_no_tool() {
        let mut s = shaft(1.0);
        s.sizes = [6.0, 6.0];
        let top = edge_point(1.0, 13.0);
        let foot = edge_point(1.0, 0.0);
        let (from, to) = (s.measure(top).unwrap(), s.measure(foot).unwrap());
        let step = (to - from) / EDGE_STEPS;
        let sense = (foot - top).dot(s.at(from).unwrap().along).signum();
        let end = open_end(top, Vec3::Z);
        assert_eq!(s.past(from, -step, sense, &end, 0.1), None);
    }

    /// A boss of radius 4.66 about +Z on the plate z = 0, with a flat 4.16 off its axis at the foot that
    /// leans in by 0.025 a unit of height, under a shelf on the cylinder of radius 23.8 about the y axis's
    /// parallel through z = 0.5. Both distances are kept at every section, and the tool runs from just
    /// behind the plate to just behind the shelf. At the edge's own angles the sections are about
    /// `0.92 * 0.45 / 0.025 = 16` lower than the edge: so far behind the plate, and so far short of the
    /// shelf.
    #[test]
    fn between_two_walls_the_tool_starts_and_ends_just_behind_them() {
        let lean = 0.025_f64;
        let long = det::hypot(1.0, lean);
        let s = Supports {
            origin: Vec3::ZERO,
            axis: Vec3::Z,
            radius: 4.66,
            slope: 0.0,
            towards: -Vec3::Y,
            across: Vec3::X,
            flat: Vec3::new(0.0, -4.16, 0.0),
            normal: Vec3::new(0.0, -1.0 / long, lean / long),
            sizes: [0.92, 0.6],
        };
        let edge = |z: f64| {
            let y = -4.16 + lean * z;
            Vec3::new((4.66 * 4.66 - y * y).sqrt(), y, z)
        };
        let shelf = |x: f64| 0.5 + (23.8 * 23.8 - x * x).sqrt();
        let foot = edge(0.0);
        // where the edge meets the shelf: x changes with the height by less than a tenth
        let top = (0..60).fold(edge(23.0), |p, _| edge(shelf(p.x)));
        assert!((shelf(top.x) - top.z).abs() < 1e-12);
        let near = End {
            at: foot,
            out: -Vec3::Z,
            stop: Some(Stop::Flat {
                origin: Vec3::ZERO,
                into: -Vec3::Z,
            }),
        };
        let far = End {
            at: top,
            out: Vec3::Z,
            stop: Some(Stop::Round {
                origin: Vec3::new(0.0, 0.0, 0.5),
                axis: Vec3::Y,
                radius: 23.8,
                hollow: true,
            }),
        };
        let (from, to) = (s.measure(foot).unwrap(), s.measure(top).unwrap());
        assert!(from < to);
        assert!(s.at(from).unwrap().cross.z < -10.0 && s.at(to).unwrap().cross.z < top.z - 10.0);
        let sense = (top - foot).dot(s.at(from).unwrap().along).signum();
        let step = (to - from) / EDGE_STEPS;
        let from = s.past(from, -step, sense, &near, 0.076).unwrap();
        let to = s.past(to, step, sense, &far, 0.076).unwrap();
        assert!(s.fits(from, to, &[near, far]));
        let sections = s.sections(from, to, sense, 1e-6).unwrap();
        let [first, .., last] = sections.as_slice() else {
            panic!("sections");
        };
        assert!(first.iter().all(|x| x.z < -0.076 && x.z > -2.0));
        assert!(last
            .iter()
            .all(|x| far.past(*x) > 0.076 && far.past(*x) < 2.0));
        for i in 0..=40 {
            let here = s.at(from + (to - from) * f64::from(i) / 40.0).unwrap();
            let [p, q] = here.feet;
            assert!((det::hypot(q.x, q.y) - 4.66).abs() < 1e-12);
            assert!((p - s.flat).dot(s.normal).abs() < 1e-10);
            assert!((q.distance(here.cross) - 0.92).abs() < 1e-12);
            assert!((p.distance(here.cross) - 0.6).abs() < 1e-12);
        }
    }

    /// The body that cuts a tool off at a wall: for the flat z = 0 with the part below, a box that starts
    /// there and goes down; for a hollow cylinder, that cylinder, its seam across from the point. For
    /// a round post the same cylinder, of which the outside is kept.
    #[test]
    fn the_wall_bodies_lie_along_the_walls() {
        let at = Vec3::new(1.0, 2.0, 0.0);
        let flat = Stop::Flat {
            origin: Vec3::ZERO,
            into: -Vec3::Z,
        };
        let wall = flat.wall(at, 5.0).unwrap();
        let WallShape::Block { corner, lengths } = wall.shape else {
            panic!("a box");
        };
        assert!(!wall.keeps_inside);
        assert_eq!((corner[0], lengths[0]), (0.0, 10.0));
        let [x, _, _, origin] = wall.frame;
        assert_eq!((x[2], origin[2]), (-1.0, 0.0));
        let round = Stop::Round {
            origin: Vec3::new(0.0, 7.0, 0.0),
            axis: Vec3::Y,
            radius: 3.0,
            hollow: true,
        };
        let on = Vec3::new(3.0, 1.0, 0.0);
        assert!(round.behind(on).abs() < 1e-12);
        assert!((round.behind(on + Vec3::X) - 1.0).abs() < 1e-12);
        assert!((round.behind(Vec3::new(0.0, -4.0, 1.0)) + 2.0).abs() < 1e-12);
        let wall = round.wall(on, 5.0).unwrap();
        assert!(wall.keeps_inside);
        let [x, y, z, origin] = wall.frame.map(|[x, y, z, _]| Vec3::new(x, y, z));
        assert!(x.distance(-Vec3::X) < 1e-12 && z.distance(Vec3::Y) < 1e-12);
        assert!(x.cross(y).distance(z) < 1e-12);
        assert!(origin.distance(Vec3::Y) < 1e-12);
        let post = Stop::Round {
            origin: Vec3::new(0.0, 7.0, 0.0),
            axis: Vec3::Y,
            radius: 3.0,
            hollow: false,
        };
        assert!((post.behind(on + Vec3::X) + 1.0).abs() < 1e-12);
        assert!((post.behind(Vec3::new(0.0, -4.0, 1.0)) - 2.0).abs() < 1e-12);
        let around = post.wall(on, 5.0).unwrap();
        assert!(!around.keeps_inside && around.shape == wall.shape);
    }
}
