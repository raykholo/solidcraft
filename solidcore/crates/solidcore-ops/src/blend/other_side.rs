//! Not upstream (tangency-labs/solidcraft#43332): a chamfer that came out on the wrong side of its
//! cut. Where two faces meet along two edges (a flat cut on a cone's side), the blend executives
//! can cut the right corner off and then keep the corner and drop the part. The kernel says which
//! points of a part a chamfer cannot get to ([`solidcore::blend::chamfer_reach`]); here every pass of
//! a chamfer is held to them ([`Watch`]), and the part is built from what is known to come off it
//! ([`other_side`]).
//!
//! A chamfer can also keep the right side and cut far too much or too little of it, as a sound solid
//! (tangency-labs/solidcraft#42377). Between a flat and the outside of a cone or a cylinder the chamfer's own
//! lines are known without a trace ([`own_lines`]), so there every pass is held to them too, roughly: a
//! chamfer that comes near none of them is refused ([`OwnMarks`]).
//!
//! One that is only somewhat off them is refused too as long as there are other ways to build it, and taken
//! where none of those does ([`on_its_lines_first`]).

use std::cell::{Cell, RefCell};

use solidcore::blend::chamfer_reach::{between_twins, Between, ChamferReach, Witness};
use solidcore::blend::cone_flat_band::{own_lines, OwnLines};
use solidcore::blend::fillet_executive::session::{
    open_chains_one_offset, with_rail_ends_on_the_picked_edge,
};
use solidcore::blend::fillet_geom::p2::edges_apart_on_the_same_faces;
use solidcore::geom::attribute::{Attribute, Behavior};
use solidcore::query::api_queries::face_internal_point;
use solidcore::surface::procedural_blend::chamfer::ChamferSize;
use solidcore::surface::surface::SurfaceKind;
use solidcore::topology::brep::p3::brep_copy;
use solidcore::topology::{EdgeId, FaceId};
use solidcore::{Brep, EntityRef, Kernel, Point3};

use super::apex_cone::Sizes;
use super::{
    blend_expect, chamfer_sides_once, done, estimated_sizes, first_faces, half_way, in_a_last_try,
    rim_chamfers, run_out_mark, side_size, solids_and_shells, stops_the_work,
    without_run_out_marks, Along, InTurn, NamedEdge, RimChamfers, RunOutMade, Section,
    RUN_OUT_MADE_ID,
};
use crate::body::{make_box, Body, Contract, Expect, FinishJudge};
use crate::boolean::boolean;
use crate::measure::{locate_points, locate_points_with_tolerances, Located};
use crate::session::with_body;
use crate::sweep::{loft_with, Curve, LoftOptions};
use crate::{BooleanOp, ChamferSecond, Error, PointClass, Result};

/// Why a chamfer that lost the part's far side is not kept.
const WRONG_SIDE: &str = "the chamfer kept the corner it should cut off, not the part";

/// Why a chamfer that is nowhere near its own lines is not kept.
const WRONG_SIZE: &str = "the chamfer came out at other distances than the two asked";

/// How far a pass's chamfer may be from its own lines, as a part of how deep they cut under the corner
/// ([`OwnMarks`]): both distances a quarter too large or too small. Far over what is left to chance by one pair
/// of offsets kept for all of the edge: this refuses a chamfer that is another one, not one a tenth off.
///
/// A part of the distances would not do: on a flat 3.5 wide on a cylinder of radius 5.73 the lines of a chamfer
/// by 0.6 and 0.6 are 0.13 deep. One pair of offsets takes off 2.07 for the 0.591 there and is 0.08 from them,
/// under a quarter of 0.6.
const FAR_FROM_ITS_LINES: f64 = 0.25;

/// How far a piece that comes off the part may be from the chamfer's own lines, as a part of the smaller
/// distance asked ([`keeps_its_lines`]): well over what a trace is fitted to, well under what is seen.
pub(super) const NEAR_ITS_LINES: f64 = 1e-3;

/// The same for a piece made with one pair of offsets: the tenth up to which such a chamfer stands on its
/// right side too (`one_pair_changes_the_sizes` in the kernel's `two_offsets`).
const NEAR_ENOUGH_ON_ONE_PAIR: f64 = 0.1;

/// How far a chamfer may be from its own lines while there are other ways to build it
/// ([`on_its_lines_first`]), as a part of how deep they cut under the corner: both distances a thousandth too
/// large or too small. A trace is never held closer than it is fitted ([`OwnLines::marks_with_room`]).
const ON_ITS_LINES: f64 = 1e-3;

/// A chamfer that came out on the wrong side of its cut: what should have been cut off.
pub(super) struct Chip {
    body: Body,
    /// Whether it was made with one pair of offsets for the whole edge, so its sizes are not those asked
    /// all along.
    one_pair: bool,
}

impl Chip {
    /// Of two, the one to build the part from: the first, but one that keeps its sizes before one that
    /// does not.
    pub(super) fn better(first: Option<Chip>, second: Option<Chip>) -> Option<Chip> {
        match (first, second) {
            (Some(a), Some(b)) if a.one_pair && !b.one_pair => Some(b),
            (a, b) => a.or(b),
        }
    }
}

/// What [`watching`] has seen on this thread.
enum Seen {
    /// It is not running.
    Off,
    /// It is, and no chamfer has come out on the wrong side.
    None,
    /// The first that has, as it came out.
    WrongSide(Box<Chip>),
}

/// What the chamfers of this thread are held to ([`on_its_lines_first`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HeldTo {
    /// Outside it: roughly to their lines ([`FAR_FROM_ITS_LINES`]).
    Unasked,
    /// Its first try: closely too ([`ON_ITS_LINES`]).
    Lines,
    /// Its second: roughly only.
    Roughly,
}

thread_local! {
    static HELD_TO: Cell<HeldTo> = const { Cell::new(HeldTo::Unasked) };
    /// How many chamfers this thread has passed over for being somewhat off their own lines.
    static OFF_LINES: Cell<u64> = const { Cell::new(0) };
    static SEEN: RefCell<Seen> = const { RefCell::new(Seen::Off) };
    /// How many chamfers this thread has refused for being nowhere near their own lines.
    static WRONG_SIZES: Cell<u64> = const { Cell::new(0) };
}

/// How many chamfers this thread has refused for being nowhere near their own lines ([`Watch::refused`]): a
/// chamfer that failed with the count moved has such lines, and can be cut by them ([`other_side`]).
pub(super) fn wrong_sizes() -> u64 {
    WRONG_SIZES.with(Cell::get)
}

/// How many chamfers this thread has passed over for being somewhat off their own lines, though not far
/// ([`on_its_lines_first`]).
pub(super) fn off_lines() -> u64 {
    OFF_LINES.with(Cell::get)
}

/// Notes one more of [`off_lines`].
fn note_off_lines() {
    OFF_LINES.with(|n| n.set(n.get().wrapping_add(1)));
}

/// Whether the chamfers made now are held closely to their own lines. A size only tried to see what fits is
/// not.
fn held_closely() -> bool {
    HELD_TO.with(Cell::get) == HeldTo::Lines && !estimated_sizes()
}

/// `f`, with the chamfers it makes on this thread held `to` that.
pub(super) fn holding<T>(to: HeldTo, f: impl FnOnce() -> T) -> T {
    struct Restore(HeldTo);
    impl Drop for Restore {
        fn drop(&mut self) {
            let before = self.0;
            HELD_TO.with(|c| c.set(before));
        }
    }
    let _restore = Restore(HELD_TO.with(|c| c.replace(to)));
    f()
}

/// `run`, all the ways to chamfer `edges` of `body`, with each result held closely to the chamfer's own lines
/// where those are known. One pair of offsets kept along the edge can make a sound chamfer that is
/// some parts in a hundred too large, and of two edges at once it is taken before the ways that hold the
/// distances are come to. Where nothing is on its lines, `run` again without that: what it always made, or its
/// refusal.
///
/// A result on its lines is what `run` alone makes: up to there the two are the same.
///
/// # Errors
/// Those of `run`; [`Error::ChangedMeanwhile`] where the edges name something else by the second time.
pub(super) fn on_its_lines_first<T>(
    body: &Body,
    order: Option<&crate::Order>,
    edges: &[usize],
    run: impl Fn() -> Result<T>,
) -> Result<T> {
    if HELD_TO.with(Cell::get) != HeldTo::Unasked
        || estimated_sizes()
        || in_a_last_try()
        || matches!(rim_chamfers(), RimChamfers::Only | RimChamfers::Asked)
    {
        eprintln!("DIAG held {:?} estimated {} last {} : run as it is", HELD_TO.with(Cell::get) == HeldTo::Unasked, estimated_sizes(), in_a_last_try());
        return run();
    }
    eprintln!("DIAG on its lines first, edges {edges:?}");
    let named = NamedEdge::all(body, order, edges);
    let (note, failed) = (crate::session::note(), crate::session::failed_so_far());
    let before = off_lines();
    match holding(HeldTo::Lines, &run) {
        Err(e) if off_lines() != before && !stops_the_work(&e) => {}
        made => {
            eprintln!("DIAG first pass kept, ok {} noted {}", made.is_ok(), off_lines() != before);
            return made;
        }
    }
    eprintln!("DIAG none on its lines, again roughly");
    if NamedEdge::all(body, order, edges) != named {
        return Err(Error::ChangedMeanwhile);
    }
    crate::session::note_back(note);
    crate::session::failure_back(failed);
    crate::attempts::run("ops.blend.chamfer_off_its_lines", || {
        holding(HeldTo::Roughly, &run)
    })
}

/// `f`, and the first chamfer refused in it for the side it kept ([`Watch::refused`]), as it came
/// out: what should have been cut off.
pub(super) fn watching<T>(f: impl FnOnce() -> T) -> (T, Option<Chip>) {
    struct Restore(Option<Seen>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(before) = self.0.take() {
                SEEN.with(|s| s.replace(before));
            }
        }
    }
    let mut restore = Restore(Some(SEEN.with(|s| s.replace(Seen::None))));
    let made = f();
    let seen = match restore.0.take() {
        Some(before) => SEEN.with(|s| s.replace(before)),
        None => Seen::Off,
    };
    let chip = match seen {
        Seen::WrongSide(chip) => Some(*chip),
        Seen::Off | Seen::None => None,
    };
    (made, chip)
}

/// Whether [`watching`] has seen a chamfer come out on the wrong side of its cut.
pub(super) fn seen_a_wrong_side() -> bool {
    SEEN.with(|s| matches!(*s.borrow(), Seen::WrongSide(_)))
}

/// What one pass's chamfer is held to: the points of the part it cannot get to, and the lines it lies along.
pub(super) struct Watch {
    far: Vec<Witness>,
    lines: Vec<OwnMarks>,
    /// Points all along the chamfers' own lines, each with how near the part's boundary is to it after the pass;
    /// none where the chamfers are not held closely ([`close_marks`]).
    close: Vec<Mark>,
}

/// A point, and how near the part's boundary is to it.
type Mark = ([f64; 3], f64);

/// The edges of a pass whose chamfers have lines that are known, with those.
type Known = Vec<(EdgeId, OwnLines)>;

/// The own lines ([`own_lines`]) of the chamfer of each of `edges` for a pass of `section`, on the part `b`; an
/// edge where they are not known is left out.
///
/// # Errors
/// A cancellation. Lines that cannot be worked out are no reason to refuse a chamfer.
fn known_lines(
    k: &Kernel,
    b: &mut Brep,
    edges: &[EdgeId],
    section: Section<'_>,
) -> solidcore::Result<Known> {
    let Section::Chamfer { sizes, along } = section else {
        return Ok(Vec::new());
    };
    let mut known = Vec::new();
    for (i, &e) in edges.iter().enumerate() {
        let Some(&size) = sizes.get(i).or_else(|| sizes.first()) else {
            continue;
        };
        let first = match (along.get(i), size) {
            (Some(&first), _) => Some(first),
            // (equal distances: either face is the first)
            (None, ChamferSize::Distances([one, two])) if one == two => {
                solidcore::topology::edge::faces(b, e, None)?
                    .first()
                    .copied()
            }
            (None, _) => None,
        };
        let Some(first) = first else {
            continue;
        };
        let found = own_lines(k, b, e, first, size);
        eprintln!("DIAG known_lines edge {e:?} {:?}", found.as_ref().map(|l| l.as_ref().map(|l| l.tool.len())));
        match found {
            Err(e) if e.is_cancelled() => return Err(e),
            Ok(Some(lines)) => known.push((e, lines)),
            Ok(None) | Err(_) => {}
        }
    }
    Ok(known)
}

/// The points a pass that is held closely ([`on_its_lines_first`]) leaves on the part's boundary: both ends and the
/// middle of lines all along each chamfer whose lines are `known`, wherever the part `b` has them.
///
/// None where the ways that follow the lines could not build the chamfers either, so that nothing is gained by
/// passing over this one: the lines of no edge are known, two edges meet at a corner, or one chamfer
/// reaches over the lines of another. An edge whose lines are not known is no reason: beside it the others are
/// built in turn where it is clear of them ([`super::edges_in_turn`]).
///
/// # Errors
/// The kernel's from the topology reads.
fn close_marks(
    k: &Kernel,
    b: &Brep,
    edges: &[EdgeId],
    known: &[(EdgeId, OwnLines)],
) -> solidcore::Result<Vec<Mark>> {
    if !held_closely() || known.is_empty() {
        return Ok(Vec::new());
    }
    for &e in edges {
        if meets_another(b, e, edges)? {
            return Ok(Vec::new());
        }
    }
    let mut marks = Vec::new();
    for (e, lines) in known {
        let some = lines.spread_with_room(ON_ITS_LINES);
        for (other, theirs) in known.iter().filter(|(other, _)| other != e) {
            let Some(on_flat) = shares_a_face(b, *e, *other)? else {
                continue;
            };
            if some
                .iter()
                .any(|&([p, _, q], _)| theirs.reach_over(&[p, q], on_flat))
            {
                return Ok(Vec::new());
            }
        }
        for (line, room) in some {
            marks.extend(line.map(|x| ([x.x, x.y, x.z], room)));
        }
    }
    let points: Vec<[f64; 3]> = marks.iter().map(|&(p, _)| p).collect();
    let at = locate_points(k, b, &points);
    Ok(marks
        .into_iter()
        .zip(at)
        .filter(|(_, at)| !hollow(at))
        .map(|(mark, _)| mark)
        .collect())
}

/// Whether a point is where the part has no material.
fn hollow<E>(at: &std::result::Result<Located, E>) -> bool {
    matches!(
        at,
        Ok(Located::InRegion {
            material: Some(false),
            ..
        })
    )
}

/// Some of the own lines ([`own_lines`]) of the chamfer of one edge of a pass, each by its two ends and its
/// middle, all on the part before the pass: the ends on its boundary, the middle inside it. Each with how near
/// the part's boundary is to its three points where the part has it after the pass.
///
/// The chamfer is kept where it has one of them. Its ends, a cut across it or another feature may take some
/// away, but nothing else in the pass takes all. A chamfer that cuts far too much has taken the ends off with
/// it; one that cuts far too little leaves them on the part's faces, and the middle inside. The close checks
/// are [`keeps_its_lines`] and the kernel's own of one pair of offsets.
struct OwnMarks {
    lines: Vec<([[f64; 3]; 3], f64)>,
}

impl OwnMarks {
    /// Those of each of `edges`, on the part `b`, by the lines `known` of them. An edge has none where its lines are
    /// not known, where it meets another picked edge at a corner (the two chamfers end each other there), and
    /// where the chamfer beside it on the same face reaches over all of them.
    ///
    /// # Errors
    /// The kernel's from the topology reads.
    fn of(
        k: &Kernel,
        b: &Brep,
        edges: &[EdgeId],
        known: &[(EdgeId, OwnLines)],
    ) -> solidcore::Result<Vec<OwnMarks>> {
        let mut out = Vec::new();
        for (e, lines) in known {
            if meets_another(b, *e, edges)? {
                continue;
            }
            let mut beside = Vec::new();
            for (other, theirs) in known.iter().filter(|(other, _)| other != e) {
                if let Some(on_flat) = shares_a_face(b, *e, *other)? {
                    beside.push((theirs, on_flat));
                }
            }
            let count = lines.between.len();
            // a quarter, half, and three quarters of the way along
            let some = [count >> 2, count >> 1, count - (count >> 2)]
                .into_iter()
                .filter_map(|i| lines.line_and_part_of_its_depth(i, FAR_FROM_ITS_LINES))
                .filter(|(line, _)| {
                    !beside
                        .iter()
                        .any(|(theirs, on_flat)| theirs.reach_over(line, *on_flat))
                })
                .map(|([p, q], near)| ([p, p + (q - p) * 0.5, q].map(|x| [x.x, x.y, x.z]), near))
                .filter(|(line, _)| {
                    let at = locate_points(k, b, line);
                    matches!(
                        at.as_slice(),
                        [
                            Ok(Located::OnBoundary),
                            Ok(Located::InRegion {
                                material: Some(true),
                                ..
                            }),
                            Ok(Located::OnBoundary)
                        ]
                    )
                })
                .collect::<Vec<_>>();
            if !some.is_empty() {
                out.push(OwnMarks { lines: some });
            }
        }
        Ok(out)
    }

    /// Whether `b`, the part after the pass, has none of them.
    fn lost(&self, k: &Kernel, b: &Brep) -> bool {
        !self.lines.iter().any(|(line, near)| {
            let points = line.map(|p| (p, *near));
            locate_points_with_tolerances(k, b, &points)
                .iter()
                .all(|at| matches!(at, Ok(Located::OnBoundary)))
        })
    }
}

/// Whether `e` has a vertex in common with another of `edges`.
///
/// # Errors
/// The kernel's from the topology reads.
pub(super) fn meets_another(b: &Brep, e: EdgeId, edges: &[EdgeId]) -> solidcore::Result<bool> {
    let ends = |e| {
        solidcore::topology::edge::start_end_vertices(b, e)
            .map(|(start, end)| [start, end].into_iter().flatten())
    };
    let own: Vec<_> = ends(e)?.collect();
    for &other in edges.iter().filter(|&&other| other != e) {
        if ends(other)?.any(|v| own.contains(&v)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `one` and `other` have a face in common, and whether a flat one is.
///
/// # Errors
/// The kernel's from the topology reads.
fn shares_a_face(b: &Brep, one: EdgeId, other: EdgeId) -> solidcore::Result<Option<bool>> {
    let theirs = solidcore::topology::edge::faces(b, other, None)?;
    let mut shared = None;
    for f in solidcore::topology::edge::faces(b, one, None)? {
        if theirs.contains(&f) {
            let flat = b
                .face(f)?
                .surface
                .as_ref()
                .is_some_and(|s| matches!(s.kind(), SurfaceKind::Plane(_)));
            shared = Some(flat || shared == Some(true));
        }
    }
    Ok(shared)
}

impl Watch {
    /// That of `b` for a pass of `edges` with `section`; `None` for one that is no chamfer, or that is held
    /// to nothing: its reach is not bounded by the kernel, and its lines are not known. `b` is left as it was, trim curves included.
    ///
    /// # Errors
    /// A cancellation. A point that cannot be read is no reason to refuse a chamfer: the pass then
    /// runs unwatched, as before.
    pub(super) fn of(
        k: &Kernel,
        b: &mut Brep,
        edges: &[EdgeId],
        section: Section<'_>,
    ) -> solidcore::Result<Option<Watch>> {
        let Section::Chamfer { sizes, .. } = section else {
            return Ok(None);
        };
        let far = |b: &mut Brep| {
            let Some(reach) = ChamferReach::of(k, b, edges, sizes)? else {
                return Ok(Vec::new());
            };
            reach.beyond(k, b, edges)
        };
        let lines = |b: &mut Brep| -> solidcore::Result<(Vec<OwnMarks>, Vec<Mark>)> {
            let known = known_lines(k, b, edges, section)?;
            Ok((
                OwnMarks::of(k, b, edges, &known)?,
                close_marks(k, b, edges, &known)?,
            ))
        };
        let (far, lines) = b.with_rollback(|b| Ok((far(b), lines(b))), |_| false)?;
        let (far, (lines, close)) = (unless_cancelled(far)?, unless_cancelled(lines)?);
        let held = !far.is_empty() || !lines.is_empty() || !close.is_empty();
        Ok(held.then_some(Watch { far, lines, close }))
    }

    /// Whether a point out of the chamfer's reach is gone from the boundary of `b`, the part after the pass.
    fn lost(&self, k: &Kernel, b: &Brep) -> bool {
        let unnamed: Vec<[f64; 3]> = self
            .far
            .iter()
            .filter(|w| !w.still_named(k, b))
            .map(|w| [w.at.x, w.at.y, w.at.z])
            .collect();
        !unnamed.is_empty()
            && locate_points(k, b, &unnamed)
                .iter()
                .any(|at| matches!(at, Ok(Located::InRegion { .. })))
    }

    /// Whether a point of the chamfers' own lines that is looked at closely is not on the boundary of `b`, the
    /// part after the pass.
    fn off_its_lines(&self, k: &Kernel, b: &Brep) -> bool {
        !self.close.is_empty()
            && !locate_points_with_tolerances(k, b, &self.close)
                .iter()
                .all(|at| matches!(at, Ok(Located::OnBoundary)))
    }

    /// The refusal of the pass's result `b` where it lost a point the chamfer cannot get to, noted
    /// for [`watching`], or where the chamfer of an edge has none of its own lines, or, held closely, is not
    /// on all of them ([`on_its_lines_first`]).
    ///
    /// # Errors
    /// Those of the copy that is noted.
    pub(super) fn refused(&self, k: &mut Kernel, b: &Brep) -> solidcore::Result<Option<Error>> {
        if !self.lost(k, b) {
            let far_off = self.lines.iter().any(|marks| marks.lost(k, b));
            let off = !far_off && self.off_its_lines(k, b);
            eprintln!("DIAG pass: far_off {far_off} off {off} closely looked at {}", self.close.len());
            if off {
                note_off_lines();
            }
            if far_off || off {
                WRONG_SIZES.with(|n| n.set(n.get().wrapping_add(1)));
                return Ok(Some(Error::Unsupported(WRONG_SIZE)));
            }
            return Ok(None);
        }
        if SEEN.with(|s| matches!(*s.borrow(), Seen::None)) {
            let chip = Chip {
                body: Body::new(brep_copy(k, b)?),
                one_pair: open_chains_one_offset(),
            };
            SEEN.with(|s| s.replace(Seen::WrongSide(Box::new(chip))));
        }
        Ok(Some(Error::Unsupported(WRONG_SIDE)))
    }
}

/// `found`, or nothing where it could not be read: no reason to refuse a chamfer.
///
/// # Errors
/// A cancellation.
fn unless_cancelled<T: Default>(found: solidcore::Result<T>) -> solidcore::Result<T> {
    match found {
        Err(e) if !e.is_cancelled() => Ok(T::default()),
        found => found,
    }
}

/// A chamfer as it was asked for.
#[derive(Clone, Copy)]
pub(super) struct Asked<'a> {
    pub(super) order: Option<&'a crate::Order>,
    pub(super) edges: &'a [usize],
    pub(super) sizes: Sizes<'a>,
    pub(super) contract: Contract,
    pub(super) judge: Option<FinishJudge>,
}

/// The chamfer of one edge, on a copy of the part.
struct Planned {
    snapshot: Body,
    /// The part's count of changes when it was copied.
    seen: u64,
    /// The first distance, and the second size.
    size: (f64, ChamferSecond),
    reach: ChamferReach,
    watch: Watch,
    middle: Point3,
    between: Option<Between>,
    /// Its own lines and the tool that cuts it, where they are worked out without a trace
    /// ([`own_lines`]).
    lines: Option<OwnLines>,
    expect: Expect,
}

/// `asked` of `body`, or `None` for more edges than one and for a chamfer that cannot be checked.
fn plan(body: &Body, asked: Asked<'_>) -> Result<Option<Planned>> {
    let &[edge] = asked.edges else {
        return Ok(None);
    };
    eprintln!("DIAG plan edge {edge}");
    let (snapshot, order, seen) = if let Some(o) = asked.order {
        let (copy, mapped, seen) = body.copy_counted_with_order(o)?;
        (copy, Some(mapped), seen)
    } else {
        let (copy, seen) = body.copy_counted()?;
        (copy, None, seen)
    };
    let laid_out = with_body("other_side", &snapshot, |k, b| {
        let picked = order
            .as_ref()
            .map_or_else(|| b.edge_list(), |o| o.edges.as_slice())
            .get(edge)
            .copied()
            .filter(|e| b.edge_list().contains(e));
        let Some(e) = picked else {
            { eprintln!("DIAG plan gives up at exit 0"); return Ok(Ok(None)); }
        };
        let (along, distance, second) = match asked.sizes {
            Sizes::Equal(d) => (None, d, ChamferSecond::Distance(d)),
            Sizes::Sides {
                along,
                distance,
                second,
            } => (Some(along), distance, second),
        };
        let first = match along {
            // (equal distances: either face is the first)
            None => solidcore::topology::edge::faces(b, e, None)?
                .first()
                .copied(),
            Some(along) => first_faces(k, b, order.as_ref(), &[e], along)?
                .and_then(|faces| faces.first().copied()),
        };
        let Some(first) = first else {
            { eprintln!("DIAG plan gives up at exit 1"); return Ok(Ok(None)); }
        };
        let size = side_size(distance, second);
        let Some(reach) = ChamferReach::of(k, b, &[e], &[size])? else {
            { eprintln!("DIAG plan gives up at exit 2"); return Ok(Ok(None)); }
        };
        let far = reach.beyond(k, b, &[e])?;
        let found = b.edge(e)?;
        let Some(curve) = found.curve.as_ref() else {
            { eprintln!("DIAG plan gives up at exit 3"); return Ok(Ok(None)); }
        };
        let middle =
            curve.evaluate_point(k, half_way(found.interval.min(), found.interval.max()))?;
        let between = between_twins(k, b, e, first, size)?;
        // (lines that cannot be worked out take nothing from the ways that do without)
        let lines = match own_lines(k, b, e, first, size) {
            Err(e) if e.is_cancelled() => return Err(e),
            Err(_) => None,
            Ok(lines) => lines,
        };
        // Where the two faces meet at very different angles along the edge, the reach is over the whole
        // part, and no point is out of it. The chamfer's own lines then say what comes off.
        if far.is_empty() && lines.is_none() {
            { eprintln!("DIAG plan gives up at exit 4"); return Ok(Ok(None)); }
        }
        let expect = blend_expect(k, b, asked.contract)?.judged_by(asked.judge);
        Ok(Ok::<_, Error>(Some((
            (distance, second),
            reach,
            // (its own lines are looked at more closely here: [`keeps_its_lines`])
            Watch {
                far,
                lines: Vec::new(),
                close: Vec::new(),
            },
            middle,
            between,
            lines,
            expect,
        ))))
    })??;
    Ok(laid_out.map(
        |(size, reach, watch, middle, between, lines, expect)| Planned {
            snapshot,
            seen,
            size,
            reach,
            watch,
            middle,
            between,
            lines,
            expect,
        },
    ))
}

/// Whether the picked edge's faces also meet along another edge apart from it, so that
/// [`with_rail_ends_on_the_picked_edge`] can make a difference.
///
/// # Errors
/// The kernel's errors from the copy and the reads.
pub(super) fn has_a_twin(body: &Body, asked: Asked<'_>) -> Result<bool> {
    let (copy, order) = match asked.order {
        Some(o) => {
            let (copy, mapped) = body.copy_with_order(o)?;
            (copy, Some(mapped))
        }
        None => (body.copy()?, None),
    };
    with_body("other_side", &copy, |k, b| {
        let list: Vec<EdgeId> = order
            .as_ref()
            .map_or_else(|| b.edge_list().to_vec(), |o| o.edges.clone());
        for e in asked.edges.iter().filter_map(|&i| list.get(i)) {
            if b.edge_list().contains(e) && !edges_apart_on_the_same_faces(k, b, *e)?.is_empty() {
                return Ok(Ok::<_, Error>(true));
            }
        }
        Ok(Ok(false))
    })?
}

/// The chamfer `asked` of one edge of `body`, as the part less what the chamfer takes off it. That
/// is `chip`, a chamfer that came out on the wrong side, where it lies at the picked edge. Else it is
/// what the same chamfer takes off the part cut between the two edges its faces meet along: there
/// they meet along one, and no rail can end on the other. Where that fails too, or the two edges are
/// too close for a cut between them, and the faces are a flat and the outside of a cone, it is what a
/// tool made of the chamfer's own lines takes off ([`cut_by_its_lines`]): nothing is traced there.
/// Where those lines are known, a piece that is not cut along them is not taken ([`keeps_its_lines`]).
/// A `chip` made with one pair of offsets has other sizes than asked along the edge, so it comes last, and
/// only within a tenth of the lines where they are known.
///
/// The faces made are returned by index in `body`'s native face list. `None`, `body` untouched,
/// where none gives the chamfer asked for: the piece runs out of the chamfer's reach, the
/// picked edge is still there, a point out of its reach is gone, or the part comes apart.
///
/// # Errors
/// The kernel's errors from the reads and the booleans; the contract's refusals;
/// [`Error::ChangedMeanwhile`] where another call changed `body` meanwhile.
pub(super) fn other_side(
    body: &Body,
    asked: Asked<'_>,
    chip: Option<Chip>,
) -> Result<Option<Vec<usize>>> {
    let planned = plan(body, asked);
    match &planned { Err(e) => eprintln!("DIAG plan error {e:?}"), Ok(None) => eprintln!("DIAG plan none"), Ok(Some(p)) => eprintln!("DIAG planned: far {} between {} lines {}", p.watch.far.len(), p.between.is_some(), p.lines.is_some()) }
    let Some(planned) = planned? else {
        return Ok(None);
    };
    let (chip, one_pair) = match chip {
        Some(chip) if chip.one_pair => (None, Some(chip.body)),
        chip => (chip.map(|chip| chip.body), None),
    };
    if let Some(chip) = chip {
        let made = without(body, &planned, chip, asked.contract, NEAR_ITS_LINES);
        eprintln!("DIAG of the chip: {made:?}");
        match made {
            Ok(None) => {}
            Err(e) if !stops_the_work(&e) => {}
            made => return made,
        }
    }
    let cut_apart = taken_when_cut_apart(&planned).and_then(|taken| match taken {
        Some(taken) => without(body, &planned, taken, asked.contract, NEAR_ITS_LINES),
        None => Ok(None),
    });
    eprintln!("DIAG cut apart: {cut_apart:?}");
    match cut_apart {
        Ok(None) => {}
        Err(e) if !stops_the_work(&e) => {}
        made => return made,
    }
    let by_its_lines = cut_by_its_lines(body, &planned, asked.contract);
    match (by_its_lines, one_pair) {
        (Err(e), _) if stops_the_work(&e) => Err(e),
        (Ok(None) | Err(_), Some(chip)) => without(
            body,
            &planned,
            chip,
            asked.contract,
            NEAR_ENOUGH_ON_ONE_PAIR,
        ),
        (made, _) => made,
    }
}

/// `body` less a tool made of the chamfer's own lines ([`own_lines`]), where the part has nothing
/// else in the tool's way.
///
/// What the tool and the part share is looked at first. Of its faces only the chamfer may be inside the
/// part, and once: another side of the tool there, or an end of it, would cut the part where no
/// chamfer does.
fn cut_by_its_lines(
    body: &Body,
    planned: &Planned,
    contract: Contract,
) -> Result<Option<Vec<usize>>> {
    let Some(lines) = &planned.lines else {
        eprintln!("DIAG no lines, middle {:?}", planned.middle);
        return Ok(None);
    };
    eprintln!("DIAG by lines: middle {:?} sections {} first {:?} last {:?} between {}", planned.middle, lines.tool.len(), lines.tool.first(), lines.tool.last(), lines.between.len());
    let sections: Vec<Vec<Curve>> = lines
        .tool
        .iter()
        .map(|corners| {
            let [p, q, corner] = corners.map(|x| [x.x, x.y, x.z]);
            [(p, q), (q, corner), (corner, p)]
                .map(|(start, end)| Curve::Line { start, end })
                .to_vec()
        })
        .collect();
    let options = LoftOptions {
        turns_matched: true,
        ..LoftOptions::default()
    };
    let tool = match loft_with(&sections, 3, true, options) {
        Err(e) => {
            eprintln!("DIAG loft {e:?}");
            return Err(e.into());
        }
        Ok(t) => t,
    };
    eprintln!("DIAG tool volume {:?} counts {:?} check {:?}", tool.volume(1e-9), tool.counts(), tool.check(crate::CheckLevel::All).map(|c| c.failures));
    let part = planned.snapshot.copy()?;
    let shared = boolean(part, tool.copy()?, BooleanOp::Intersect);
    if let Err(e) = &shared {
        eprintln!("DIAG intersect {e:?}");
    }
    let Some(shared) = shared? else {
        eprintln!("DIAG intersect none");
        return Ok(None);
    };
    eprintln!("DIAG shared solids {:?} volume {:?} counts {:?} made {:?}", shared.solid_count(), shared.volume(1e-9), shared.counts(), made_on(planned, &shared).map(|m| m.map(|m| m.len())));
    let alone = shared.solid_count()? == 1
        && made_on(planned, &shared)?.is_some_and(|made| made.len() == 1);
    if !alone {
        return Ok(None);
    }
    // the tool's sides cross the part's faces, where the shared piece's lie on them
    let sides = with_body("other_side", &tool, |_, b| {
        Ok(Ok::<_, Error>(b.face_list().to_vec()))
    })??;
    less(body, planned, tool, sides, contract)
}

/// What the chamfer takes off the part cut between the picked edge and its twins.
fn taken_when_cut_apart(planned: &Planned) -> Result<Option<Body>> {
    let Some(between) = planned.between else {
        return Ok(None);
    };
    let far = make_box(between.corner, between.lengths)?;
    far.transform(&between.frame)?;
    let Some(half) = boolean(planned.snapshot.copy()?, far, BooleanOp::Subtract)? else {
        return Ok(None);
    };
    let (distance, second) = planned.size;
    let m = between.middle;
    let Ok(edges) = crate::pick::edges(&half, &[[m.x, m.y, m.z]], between.near)? else {
        return Ok(None);
    };
    let n = between.first;
    let chamfered = |kept: bool| -> Result<Body> {
        let left = half.copy()?;
        let run = || {
            chamfer_sides_once(
                &left,
                None,
                &edges,
                Along::Facing([n.x, n.y, n.z]),
                distance,
                second,
                Contract::Closed,
                InTurn::Yes,
            )
        };
        if kept {
            with_rail_ends_on_the_picked_edge(run)?;
        } else {
            run()?;
        }
        Ok(left)
    };
    let left = match chamfered(false) {
        Err(e) if !stops_the_work(&e) => chamfered(true),
        made => made,
    }?;
    boolean(half, left, BooleanOp::Subtract)
}

/// `body` less `taken`, where that is the chamfer planned ([`other_side`]), to within `near` of its lines.
fn without(
    body: &Body,
    planned: &Planned,
    taken: Body,
    contract: Contract,
    near: f64,
) -> Result<Option<Vec<usize>>> {
    match made_on(planned, &taken)? {
        Some(made) if keeps_its_lines(planned, &taken, near)? => {
            less(body, planned, taken, made, contract)
        }
        _ => Ok(None),
    }
}

/// Whether `taken`, a piece of the part, is cut along the chamfer's own lines, to within `near` of the
/// smaller distance asked. On a narrow flat the other edge is within the chamfer's reach, so a piece one
/// of whose ends is on that edge passes [`made_on`].
///
/// Both ends and the middle of each line are looked at. Where the part has such a point, it is on the
/// piece's boundary: a piece too small does not come to it, one too large has the middle inside. A
/// part that is hollow there has nothing to cut. True where the lines are not known.
fn keeps_its_lines(planned: &Planned, taken: &Body, near: f64) -> Result<bool> {
    match &planned.lines {
        Some(lines) => lies_along(lines, &planned.snapshot, taken, near),
        None => Ok(true),
    }
}

/// Whether both ends and the middle of each of a chamfer's own `lines` are on the boundary of `cut`, to within
/// `near` of the smaller distance asked, wherever `part`, the part before the chamfer, has them. `cut` is what
/// the chamfer takes off the part, or the part it leaves: the chamfer bounds both.
///
/// Held closely ([`on_its_lines_first`]) it is to within [`ON_ITS_LINES`] instead, whatever `near` is, and one that
/// is not is noted: it may still be taken where nothing else builds.
///
/// # Errors
/// The kernel's errors from the reads.
pub(super) fn lies_along(lines: &OwnLines, part: &Body, cut: &Body, near: f64) -> Result<bool> {
    let closely = held_closely();
    let on_lines: Vec<(Point3, f64)> = if closely {
        lines.marks_with_room(ON_ITS_LINES)
    } else {
        let room = lines.part_of_the_smaller(near);
        lines.marks().into_iter().map(|x| (x, room)).collect()
    };
    let marks: Vec<Mark> = on_lines
        .into_iter()
        .map(|(x, room)| ([x.x, x.y, x.z], room))
        .collect();
    let points: Vec<[f64; 3]> = marks.iter().map(|&(p, _)| p).collect();
    let there = with_body("other_side", part, |k, b| {
        let at = locate_points(k, b, &points);
        Ok(Ok::<_, Error>(
            at.iter().map(|at| !hollow(at)).collect::<Vec<bool>>(),
        ))
    })??;
    let wanted: Vec<Mark> = marks
        .into_iter()
        .zip(there)
        .filter(|&(_, there)| there)
        .map(|(mark, _)| mark)
        .collect();
    let on_them = with_body("other_side", cut, |k, b| {
        let at = locate_points_with_tolerances(k, b, &wanted);
        Ok(Ok::<_, Error>(
            at.iter().all(|at| matches!(at, Ok(Located::OnBoundary))),
        ))
    })??;
    eprintln!("DIAG lies_along closely {closely} near {near} on {on_them}");
    if closely && !on_them {
        note_off_lines();
    }
    Ok(on_them)
}

/// The faces of `taken`, a piece of the part, that the chamfer made: those not on the part's boundary.
/// `None` where there are none, or the piece is not all within the chamfer's reach.
fn made_on(planned: &Planned, taken: &Body) -> Result<Option<Vec<FaceId>>> {
    // where each face of the piece is, and whether all of the piece is within the chamfer's reach
    let inner = with_body("other_side", taken, |k, b| {
        let tol = b.tolerance();
        for v in b.vertex_list().to_vec() {
            if !planned.reach.holds(b.vertex(v)?.point, tol) {
                let out_of_it = b.vertex(v)?.point;
                eprintln!("DIAG vertex out of reach {out_of_it:?}");
                return Ok(Ok(None));
            }
        }
        for e in b.edge_list().to_vec() {
            let e = b.edge(e)?;
            let Some(curve) = e.curve.as_ref() else {
                continue;
            };
            let at = curve.evaluate_point(k, half_way(e.interval.min(), e.interval.max()))?;
            if !planned.reach.holds(at, tol) {
                eprintln!("DIAG edge middle out of reach {at:?}");
                return Ok(Ok(None));
            }
        }
        let mut inner = Vec::new();
        for f in b.face_list().to_vec() {
            inner.push((f, face_internal_point(k, b, f)?));
        }
        Ok(Ok::<_, Error>(Some(inner)))
    })??;
    let Some(inner) = inner else {
        return Ok(None);
    };
    // the piece's faces on the part's boundary are the part's own; the others are the chamfer's
    let mut made = Vec::new();
    for (f, p) in inner {
        if planned.snapshot.classify_point([p.x, p.y, p.z])? == PointClass::Inside {
            made.push(f);
        }
    }
    Ok((!made.is_empty()).then_some(made))
}

/// `body` less `taken`, whose faces `made` are the chamfer's, where that leaves the part whole, without the
/// picked edge and with all that is out of the chamfer's reach.
fn less(
    body: &Body,
    planned: &Planned,
    taken: Body,
    made: Vec<FaceId>,
    contract: Contract,
) -> Result<Option<Vec<usize>>> {
    with_body("other_side", &taken, |_, b| {
        for f in made {
            b.add_attribute(
                EntityRef::Face(f),
                Attribute::application(RUN_OUT_MADE_ID, Behavior::Copy, RunOutMade),
            )?;
        }
        Ok(Ok::<_, Error>(()))
    })??;
    let whole = solids_and_shells(&planned.snapshot)?;
    let out = boolean(planned.snapshot.copy()?, taken, BooleanOp::Subtract);
    if let Err(e) = &out {
        eprintln!("DIAG less subtract {e:?}");
    }
    let Some(out) = out? else {
        eprintln!("DIAG less none");
        return Ok(None);
    };
    let m = planned.middle;
    eprintln!("DIAG less volume {:?} whole {:?} now {:?} middle {:?}", out.volume(1e-9), whole, solids_and_shells(&out), out.classify_point([m.x, m.y, m.z]));
    if solids_and_shells(&out)? != whole
        || out.classify_point([m.x, m.y, m.z])? != PointClass::Outside
    {
        return Ok(None);
    }
    let made = with_body("other_side", &out, |k, b| {
        if planned.watch.lost(k, b) {
            eprintln!("DIAG less: something far lost");
            return Ok(Ok(None));
        }
        if let Err(e) = done(k, b, planned.expect, contract)? {
            eprintln!("DIAG less: contract {e:?}");
            return Ok(Err(e));
        }
        let faces = b.face_list().iter().copied().enumerate();
        let made: Vec<usize> = faces
            .filter(|&(_, f)| run_out_mark(b, f).is_some())
            .map(|(i, _)| i)
            .collect();
        without_run_out_marks(b)?;
        Ok(Ok::<_, Error>(Some(made)))
    })??;
    let Some(made) = made.filter(|made| !made.is_empty()) else {
        return Ok(None);
    };
    if !body.take_from_unchanged(&out, planned.seen) {
        return Err(Error::ChangedMeanwhile);
    }
    Ok(Some(made))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blend::{blend, Blend, Corners};

    /// The top front edge of the box 10 by 10 by 10 at the origin.
    const EDGE: [f64; 3] = [5.0, 0.0, 10.0];

    fn cube() -> Body {
        make_box([0.0; 3], [10.0; 3]).unwrap()
    }

    fn edge_at(b: &Body, p: [f64; 3]) -> usize {
        crate::pick::edges(b, &[p], 1e-6).unwrap().unwrap()[0]
    }

    fn cut(a: &Body, b: &Body) -> Body {
        boolean(a.copy().unwrap(), b.copy().unwrap(), BooleanOp::Subtract)
            .unwrap()
            .unwrap()
    }

    /// `body` as a chip that has its sizes.
    fn exact(body: Body) -> Chip {
        Chip {
            body,
            one_pair: false,
        }
    }

    /// The box with its edge at `p` chamfered 1.
    fn chamfered(p: [f64; 3]) -> Body {
        let b = cube();
        let edge = [edge_at(&b, p)];
        blend(&b, Blend::Chamfer, &edge, &[1.0], &[], Corners::Filled).unwrap();
        b
    }

    /// A chamfer's result without the part's far edges is not accepted, and what came out is handed
    /// on. The same cut kept on its right side is accepted.
    #[test]
    fn a_result_without_the_far_edges_is_refused_and_the_right_one_is_not() {
        let cube = cube();
        let edge = edge_at(&cube, EDGE);
        let right = chamfered(EDGE);
        let corner = cut(&cube, &right);
        let watch = with_body("other_side", &cube, |k, b| {
            let e = b.edge_list()[edge];
            let sizes = [ChamferSize::Distances([1.0, 1.0])];
            let section = Section::Chamfer {
                sizes: &sizes,
                along: &[],
            };
            Ok(Ok::<_, Error>(Watch::of(k, b, &[e], section)?))
        })
        .unwrap()
        .unwrap()
        .unwrap();
        let refused = |b: &Body| {
            with_body("other_side", b, |k, b| {
                Ok(Ok::<_, Error>(watch.refused(k, b)?))
            })
            .unwrap()
            .unwrap()
        };
        let (none, chip) = watching(|| refused(&right));
        assert!(none.is_none() && chip.is_none());
        let (error, chip) = watching(|| refused(&corner));
        assert!(matches!(error, Some(Error::Unsupported(WRONG_SIDE))));
        // the corner: a prism of section 1/2, 10 long
        let chip = chip.unwrap();
        assert!(!chip.one_pair);
        assert!((chip.body.volume(1e-9).unwrap() - 5.0).abs() < 1e-6);
    }

    /// From the corner a chamfer kept, the part: the box less a prism of 5, with one face made. The
    /// corner of another edge, of the same volume, is not taken for it.
    #[test]
    fn the_part_is_built_from_the_corner_at_the_picked_edge_only() {
        let whole = cube();
        let edges = [edge_at(&whole, EDGE)];
        let asked = Asked {
            order: None,
            edges: &edges,
            sizes: Sizes::Equal(1.0),
            contract: Contract::Closed,
            judge: None,
        };
        let elsewhere = cut(&whole, &chamfered([5.0, 10.0, 0.0]));
        let made = other_side(&whole, asked, Some(exact(elsewhere))).unwrap();
        assert!(made.is_none());
        assert!((whole.volume(1e-9).unwrap() - 1000.0).abs() < 1e-6);
        let corner = cut(&whole, &chamfered(EDGE));
        let made = other_side(&whole, asked, Some(exact(corner))).unwrap();
        assert_eq!(made.map(|faces| faces.len()), Some(1));
        assert!((whole.volume(1e-9).unwrap() - 995.0).abs() < 1e-6);
    }

    /// A cone of radius 13 to 9.2, 18.7 high, with the flat y = -8.03 on it.
    fn shaft() -> Body {
        let cone = crate::body::make_cone([0.0; 3], 13.0, 9.2, 18.7).unwrap();
        cut(
            &cone,
            &make_box([-99.0, -99.0, -9.0], [198.0, 90.97, 40.0]).unwrap(),
        )
    }

    fn face_count(b: &Body) -> usize {
        with_body("other_side", b, |_, b| {
            Ok(Ok::<_, Error>(b.face_list().len()))
        })
        .unwrap()
        .unwrap()
    }

    /// The tool made of the chamfer's lines, on its own, whatever the traces do: on either edge of the flat
    /// it leaves the volume worked out by hand (`REFUSED_ON_FLATTED_CONES` in `tests/blend.rs`) and one
    /// new face. Two edges of a box give no such tool.
    #[test]
    fn the_chamfers_own_lines_cut_it_on_either_edge_of_a_flat_on_a_cone() {
        for side in [1.0, -1.0] {
            let part = shaft();
            let faces = face_count(&part);
            let edges = [edge_at(&part, [side * 7.663_491_4, -8.03, 9.35])];
            let asked = Asked {
                order: None,
                edges: &edges,
                sizes: Sizes::Sides {
                    along: Along::Facing([0.0, 1.0, 0.0]),
                    distance: 1.7,
                    second: ChamferSecond::Distance(1.38),
                },
                contract: Contract::Closed,
                judge: None,
            };
            let planned = plan(&part, asked).unwrap().unwrap();
            let made = cut_by_its_lines(&part, &planned, Contract::Closed).unwrap();
            assert_eq!(made.map(|faces| faces.len()), Some(1), "side {side}");
            assert_eq!(face_count(&part), faces + 1, "side {side}");
            let left = part.volume(1e-10).unwrap();
            assert!((left - 6_646.326_289).abs() < 1e-3, "side {side}: {left}");
        }
        let cube = cube();
        let edges = [edge_at(&cube, EDGE)];
        let asked = Asked {
            order: None,
            edges: &edges,
            sizes: Sizes::Equal(1.0),
            contract: Contract::Closed,
            judge: None,
        };
        assert!(plan(&cube, asked).unwrap().unwrap().lines.is_none());
    }

    /// Where the edge of [`shaft`] at +X is half way up.
    const ON_THE_SHAFT: [f64; 3] = [7.663_491_4, -8.03, 9.35];

    /// The chamfer of `edges` with `sizes`, the first along the face that looks to +Y most: on [`shaft`] the
    /// round one.
    fn two_distances(edges: &[usize], [distance, second]: [f64; 2]) -> Asked<'_> {
        Asked {
            order: None,
            edges,
            sizes: Sizes::Sides {
                along: Along::Facing([0.0, 1.0, 0.0]),
                distance,
                second: ChamferSecond::Distance(second),
            },
            contract: Contract::Closed,
            judge: None,
        }
    }

    /// What the chamfer of `sizes` takes off [`shaft`].
    fn corner_of(sizes: [f64; 2]) -> Body {
        let part = shaft();
        let edges = [edge_at(&part, ON_THE_SHAFT)];
        let planned = plan(&part, two_distances(&edges, sizes)).unwrap().unwrap();
        let made = cut_by_its_lines(&part, &planned, Contract::Closed).unwrap();
        assert!(made.is_some());
        cut(&shaft(), &part)
    }

    /// A corner cut off with other sizes than asked is not taken for the chamfer, though it is within its
    /// reach: with one distance too small, one too large, or both exchanged. The part is still built, with
    /// the sizes asked. One made with one pair of offsets is taken last and no further off than a tenth:
    /// 3 % off is, 30 % is not.
    #[test]
    fn a_corner_of_other_sizes_is_not_taken_for_the_chamfer_asked() {
        let part = shaft();
        let edges = [edge_at(&part, ON_THE_SHAFT)];
        let asked = two_distances(&edges, [1.7, 1.38]);
        let planned = plan(&part, asked).unwrap().unwrap();
        let keeps = |sizes, near| keeps_its_lines(&planned, &corner_of(sizes), near).unwrap();
        assert!(keeps([1.7, 1.38], NEAR_ITS_LINES));
        for sizes in [[1.2, 1.38], [1.7, 1.8], [1.38, 1.7], [1.75, 1.42]] {
            assert!(!keeps(sizes, NEAR_ITS_LINES), "{sizes:?}");
        }
        assert!(keeps([1.75, 1.42], NEAR_ENOUGH_ON_ONE_PAIR));
        assert!(!keeps([1.2, 1.38], NEAR_ENOUGH_ON_ONE_PAIR));
        for one_pair in [false, true] {
            let part = shaft();
            let chip = Chip {
                body: corner_of([1.2, 1.38]),
                one_pair,
            };
            let made = other_side(&part, asked, Some(chip)).unwrap();
            assert_eq!(made.map(|faces| faces.len()), Some(1));
            let left = part.volume(1e-10).unwrap();
            assert!((left - 6_646.326_289).abs() < 1e-3, "{one_pair}: {left}");
        }
    }

    /// A pass that cuts the shaft at the picked edge, but to far other distances than asked, is refused though
    /// all that is out of its reach is still there: here to twice both, and to half of both. Its lines are then
    /// about as far off as they are deep, 0.56 to 0.76, and half as far; a quarter of that is let go. A few parts
    /// in a hundred off is not looked at here.
    #[test]
    fn a_pass_far_from_its_own_lines_is_refused() {
        let part = shaft();
        let edge = edge_at(&part, ON_THE_SHAFT);
        let watch = with_body("other_side", &part, |k, b| {
            let e = b.edge_list()[edge];
            let along = Along::Facing([0.0, 1.0, 0.0]);
            let along = first_faces(k, b, None, &[e], along)?.unwrap();
            let section = Section::Chamfer {
                sizes: &[ChamferSize::Distances([1.7, 1.38])],
                along: &along,
            };
            Ok(Ok::<_, Error>(Watch::of(k, b, &[e], section)?))
        })
        .unwrap()
        .unwrap()
        .unwrap();
        assert_eq!(watch.lines.len(), 1);
        assert_eq!(watch.lines[0].lines.len(), 3);
        let refused = |sizes| {
            let left = cut(&shaft(), &corner_of(sizes));
            with_body("other_side", &left, |k, b| {
                Ok(Ok::<_, Error>(watch.refused(k, b)?))
            })
            .unwrap()
            .unwrap()
        };
        for sizes in [[1.7, 1.38], [1.75, 1.42]] {
            assert!(refused(sizes).is_none(), "{sizes:?}");
        }
        let before = wrong_sizes();
        for sizes in [[3.4, 2.76], [0.85, 0.69]] {
            let error = refused(sizes);
            assert!(
                matches!(error, Some(Error::Unsupported(WRONG_SIZE))),
                "{sizes:?}: {error:?}"
            );
        }
        assert_eq!(wrong_sizes(), before + 2);
    }

    /// Both distances 3 % too large pass where a chamfer is held roughly to its lines, and are passed over, and
    /// counted, where it is held closely. The distances asked pass there too.
    #[test]
    fn a_pass_somewhat_off_its_lines_is_passed_over_only_when_held_closely() {
        let part = shaft();
        let edge = edge_at(&part, ON_THE_SHAFT);
        let refused = |to, sizes| {
            let left = cut(&shaft(), &corner_of(sizes));
            holding(to, || {
                let watch = with_body("other_side", &part, |k, b| {
                    let e = b.edge_list()[edge];
                    let along = Along::Facing([0.0, 1.0, 0.0]);
                    let along = first_faces(k, b, None, &[e], along)?.unwrap();
                    let section = Section::Chamfer {
                        sizes: &[ChamferSize::Distances([1.7, 1.38])],
                        along: &along,
                    };
                    Ok(Ok::<_, Error>(Watch::of(k, b, &[e], section)?))
                })
                .unwrap()
                .unwrap()
                .unwrap();
                assert_eq!(watch.close.is_empty(), to != HeldTo::Lines);
                with_body("other_side", &left, |k, b| {
                    Ok(Ok::<_, Error>(watch.refused(k, b)?))
                })
                .unwrap()
                .unwrap()
            })
        };
        let before = off_lines();
        assert!(refused(HeldTo::Unasked, [1.75, 1.42]).is_none());
        assert!(refused(HeldTo::Roughly, [1.75, 1.42]).is_none());
        assert!(refused(HeldTo::Lines, [1.7, 1.38]).is_none());
        assert_eq!(off_lines(), before);
        let error = refused(HeldTo::Lines, [1.75, 1.42]);
        assert!(matches!(error, Some(Error::Unsupported(WRONG_SIZE))));
        assert_eq!(off_lines(), before + 1);
    }

    /// What builds held closely is taken at once. What fails is run once more, held roughly, only where a chamfer
    /// was passed over in it, and a cancel ends it.
    #[test]
    fn a_chamfer_is_run_again_only_where_one_was_passed_over() {
        let part = cube();
        let tried = |passes_over: bool, first: Result<u8>| {
            let runs = Cell::new(0_usize);
            let made = on_its_lines_first(&part, None, &[0], || {
                runs.set(runs.get() + 1);
                if !held_closely() {
                    return Ok(2);
                }
                if passes_over {
                    note_off_lines();
                }
                first.clone()
            });
            (made, runs.get())
        };
        let refused = || Err(Error::Unsupported("refused"));
        assert_eq!(tried(true, Ok(1)), (Ok(1), 1));
        assert_eq!(tried(false, refused()), (refused(), 1));
        assert_eq!(tried(true, refused()), (Ok(2), 2));
        let cancelled = || Err(Error::Cancelled);
        assert_eq!(tried(true, cancelled()), (cancelled(), 1));
        assert!(!held_closely());
    }

    /// Of two corners cut off, one with its sizes kept goes before one made with one pair of offsets, and
    /// else the first.
    #[test]
    fn a_corner_with_its_sizes_goes_before_one_of_one_pair_of_offsets() {
        let chip = |one_pair| {
            Some(Chip {
                body: cube(),
                one_pair,
            })
        };
        let of_one_pair = |a, b| Chip::better(a, b).map(|c| c.one_pair);
        assert_eq!(of_one_pair(chip(true), chip(false)), Some(false));
        assert_eq!(of_one_pair(chip(false), chip(true)), Some(false));
        assert_eq!(of_one_pair(chip(true), None), Some(true));
        assert_eq!(of_one_pair(None, chip(true)), Some(true));
        assert_eq!(of_one_pair(None, None), None);
    }

    /// The lines of a chamfer on the shaft, by either distance first, run from the flat to the cone within
    /// its ends. A block against the same cone, its top in the plane of that flat, meets it along the same
    /// edges in a hollow corner: a chamfer there fills it, and has no tool that cuts.
    #[test]
    fn a_hollow_corner_between_a_flat_and_a_cone_has_no_tool() {
        let lines = |part: &Body| {
            let edge = edge_at(part, ON_THE_SHAFT);
            with_body("other_side", part, |k, b| {
                let e = b.edge_list()[edge];
                let size = ChamferSize::Distances([1.7, 1.38]);
                let faces = solidcore::topology::edge::faces(b, e, None)?;
                let first = own_lines(k, b, e, faces[0], size)?;
                let second = own_lines(k, b, e, faces[1], size)?;
                Ok(Ok::<_, Error>([first, second]))
            })
            .unwrap()
            .unwrap()
        };
        for found in lines(&shaft()) {
            let found = found.unwrap();
            assert!(found.tool.len() > 64 && found.between.len() > 24);
            for [p, q] in found.between {
                assert!((p.y + 8.03).abs() < 1e-9 && p.z > 0.0 && p.z < 18.7);
                let radius = 13.0 - 3.8 * q.z / 18.7;
                assert!((q.x * q.x + q.y * q.y - radius * radius).abs() < 1e-9);
                assert!(q.z > 0.0 && q.z < 18.7);
            }
        }
        let cone = crate::body::make_cone([0.0; 3], 13.0, 9.2, 18.7).unwrap();
        let block = make_box([-30.0, -30.0, -1.0], [60.0, 21.97, 21.0]).unwrap();
        let beside = boolean(cone, block, BooleanOp::Union).unwrap().unwrap();
        assert_eq!(lines(&beside), [None, None]);
    }
}
