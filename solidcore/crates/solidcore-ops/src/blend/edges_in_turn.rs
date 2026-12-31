//! Not upstream (tangency-labs/solidcraft#42377): the chamfers of several separate edges, each made on what
//! the ones before it left, where all of them in one pass are refused, or come out off their own lines
//! ([`super::other_side::on_its_lines_first`]).
//!
//! The two edges of a flat on a tapered shaft have the same two faces, so in one pass each trace can end on
//! the other edge, and the ways that keep them apart ([`super::other_side`]) are for one edge only. One after
//! the other each is a chamfer of one edge. Edges with no corner in common, whose chamfers do not reach
//! each other, give the same part in any order, and that is all this is asked of. It is tried last, so
//! nothing that builds in one pass with the distances asked comes out differently.
//!
//! What comes out is taken only where each edge's chamfer lies along its own lines
//! ([`own_lines`]), as for one edge: chamfers that reach each other do not, nor does one whose size was let
//! go. An edge whose lines are not known (any but one between a flat and the outside of a cone or a
//! cylinder) is taken along with such ones only where its chamfer's reach ([`ChamferReach`]) is clear of every
//! other's: it is then the chamfer that edge has alone. Edges none of whose lines are known are left refused.

use solidcore::blend::chamfer_reach::ChamferReach;
use solidcore::blend::chamfer_side::faces_along;
use solidcore::blend::cone_flat_band::{own_lines, OwnLines};
use solidcore::geom::attribute::{ids, Attribute, AttributeHandle, Behavior};
use solidcore::prism::transform::scale_value;
use solidcore::surface::procedural_blend::chamfer::ChamferSize;
use solidcore::topology::{edge, EdgeId, FaceId};
use solidcore::{Brep, EntityRef, Kernel, Vec3};

use super::other_side::{lies_along, meets_another, NEAR_ITS_LINES};
use super::{
    blend_expect, done, edge_end_points, estimated_sizes, first_faces, half_way, in_a_last_try,
    rim_chamfers, same_ends, size_ok, solids_and_shells, stops_the_work, Along, NamedEdge,
    RimChamfers, RunOutMade,
};
use crate::body::{Body, Contract, Expect, FinishJudge};
use crate::boolean::boolean;
use crate::session::with_body;
use crate::{BooleanOp, Error, Result};

/// The attribute id, on [`RunOutMade`], of the faces the chamfers so far have made: ops' own, below
/// `ids::USER_1` (`-1..=-13` are used).
const MADE_ID: u64 = ids::USER_1 - 14;

/// How near an edge's middle the edge of a part with other edges chamfered is looked for, in tolerances of
/// the part.
const NEAR_THE_MIDDLE: f64 = 10.0;

/// The chamfers of several edges, by two distances each, as they were asked for.
#[derive(Clone, Copy)]
pub(super) struct Asked<'a> {
    pub(super) order: Option<&'a crate::Order>,
    pub(super) edges: &'a [usize],
    /// The face each first distance is along; `None` for equal distances, where it is either.
    pub(super) along: Option<Along<'a>>,
    /// The distances: one pair for all, or one an edge.
    pub(super) sizes: &'a [[f64; 2]],
    pub(super) contract: Contract,
    pub(super) judge: Option<FinishJudge>,
}

/// The chamfer of one edge on a body: the edge's place in its list, the outward normal of the face the first
/// distance is along, and the two distances.
#[derive(Clone, Copy)]
pub(super) struct One {
    pub(super) edge: usize,
    pub(super) normal: [f64; 3],
    pub(super) size: [f64; 2],
}

/// One of the edges, as it is on the part before any is chamfered.
struct Planned {
    middle: [f64; 3],
    ends: Option<[Vec3; 2]>,
    /// The outward normal at the middle of the face the first distance is along.
    normal: [f64; 3],
    size: [f64; 2],
    /// Its chamfer's own lines, where they are known.
    lines: Option<OwnLines>,
    near: f64,
}

/// The chamfers `asked` of `body`, which everything else has `refused`, one edge after another by `chamfer`: a
/// chamfer of one edge of the body it is given, which returns the faces it made. The faces made are
/// returned by index in `body`'s native face list.
///
/// `named` is what the edges named before the first try. Where they name something else by now, nothing is
/// tried.
///
/// # Errors
/// `refused`, with what was noted of it and `body` untouched, where this does not build them; a cancel, a
/// spent budget, or a change of the body meanwhile as it comes.
pub(super) fn or_in_turn(
    body: &Body,
    asked: Asked<'_>,
    named: Option<&[NamedEdge]>,
    refused: Error,
    chamfer: impl Fn(&Body, One) -> Result<Vec<usize>>,
) -> Result<Vec<usize>> {
    let Some(named) = named.filter(|_| {
        asked.edges.len() > 1
            && !stops_the_work(&refused)
            // (a size only tried to see what fits, and a try inside another last one)
            && !estimated_sizes()
            && !in_a_last_try()
            && !matches!(rim_chamfers(), RimChamfers::Only | RimChamfers::Asked)
    }) else {
        return Err(refused);
    };
    let note = crate::session::note();
    let failed = crate::session::failed_so_far();
    match crate::attempts::run_opt("ops.blend.chamfer_edges_in_turn", || {
        in_turn(body, asked, named, &chamfer)
    }) {
        Ok(Some(made)) => Ok(made),
        Err(e) if stops_the_work(&e) => Err(e),
        Ok(None) | Err(_) => {
            crate::session::note_back(note);
            crate::session::failure_back(failed);
            Err(refused)
        }
    }
}

/// [`or_in_turn`]'s work; `None`, `body` untouched, where the edges are not such ones or what comes out is
/// not the chamfers asked for.
///
/// # Errors
/// The kernel's errors from the reads and the booleans, and those of the chamfers.
fn in_turn(
    body: &Body,
    asked: Asked<'_>,
    named: &[NamedEdge],
    chamfer: &impl Fn(&Body, One) -> Result<Vec<usize>>,
) -> Result<Option<Vec<usize>>> {
    let (snapshot, order, seen) = if let Some(o) = asked.order {
        let (copy, mapped, seen) = body.copy_counted_with_order(o)?;
        (copy, Some(mapped), seen)
    } else {
        let (copy, seen) = body.copy_counted()?;
        (copy, None, seen)
    };
    if NamedEdge::all(body, asked.order, asked.edges).as_deref() != Some(named) {
        return Ok(None);
    }
    let found = with_body("edges_in_turn", &snapshot, |k, b| {
        Ok(Ok::<_, Error>(plan(k, b, order.as_ref(), asked)?))
    })??;
    let Some((planned, expect)) = found else {
        return Ok(None);
    };
    let mut out = snapshot.copy()?;
    for (i, one) in planned.iter().enumerate() {
        let next = match chamfered(&out, one, chamfer) {
            Err(e) if stops_the_work(&e) => return Err(e),
            Ok(Some(next)) => Some(next),
            // the edge has lost its twin to the chamfer before it, so what builds it on the part as it was
            // may not on what is left. What comes off is the same.
            Ok(None) | Err(_) if i > 0 => cut_off(&snapshot, &out, one, chamfer)?,
            Ok(None) | Err(_) => None,
        };
        let Some(next) = next else {
            return Ok(None);
        };
        out = next;
    }
    if solids_and_shells(&out)? != solids_and_shells(&snapshot)? {
        return Ok(None);
    }
    for lines in planned.iter().filter_map(|one| one.lines.as_ref()) {
        if !lies_along(lines, &snapshot, &out, NEAR_ITS_LINES)? {
            return Ok(None);
        }
    }
    let made = with_body("edges_in_turn", &out, |k, b| {
        if let Err(e) = done(k, b, expect, asked.contract)? {
            return Ok(Err(e));
        }
        let mut made = Vec::new();
        for (i, f) in b.face_list().to_vec().into_iter().enumerate() {
            while let Some(h) = made_mark(b, f) {
                b.remove_attribute(EntityRef::Face(f), h)?;
                if made.last() != Some(&i) {
                    made.push(i);
                }
            }
        }
        Ok(Ok::<_, Error>(made))
    })??;
    if !body.take_from_unchanged(&out, seen) {
        return Err(Error::ChangedMeanwhile);
    }
    Ok(Some(made))
}

/// Each of the edges `asked` on `b`, and what the result must be. `None` where one is named twice or not
/// there, two meet at a corner, a distance is no size, or the lines of one are not known and its chamfer is not
/// clear of the others ([`clear_of_each_other`]).
///
/// # Errors
/// The kernel's errors from the reads.
fn plan(
    k: &mut Kernel,
    b: &mut Brep,
    order: Option<&crate::Order>,
    asked: Asked<'_>,
) -> solidcore::Result<Option<(Vec<Planned>, Expect)>> {
    if ![1, asked.edges.len()].contains(&asked.sizes.len()) {
        return Ok(None);
    }
    let list = order.map_or_else(|| b.edge_list(), |o| o.edges.as_slice());
    let mut picked: Vec<EdgeId> = Vec::new();
    for &i in asked.edges {
        match list.get(i) {
            Some(e) if b.edge_list().contains(e) && !picked.contains(e) => picked.push(*e),
            _ => return Ok(None),
        }
    }
    let firsts = if let Some(along) = asked.along {
        first_faces(k, b, order, &picked, along)?
    } else {
        let mut either = Vec::new();
        for &e in &picked {
            either.extend(edge::faces(b, e, None)?.first().copied());
        }
        Some(either)
    };
    let Some(firsts) = firsts.filter(|firsts| firsts.len() == picked.len()) else {
        return Ok(None);
    };
    let near = scale_value(b.tolerance(), NEAR_THE_MIDDLE);
    let mut planned = Vec::new();
    for (i, (&e, &first)) in picked.iter().zip(&firsts).enumerate() {
        let Some(&size) = asked.sizes.get(i).or_else(|| asked.sizes.first()) else {
            return Ok(None);
        };
        if !size.iter().all(|&d| size_ok(d)) || meets_another(b, e, &picked)? {
            return Ok(None);
        }
        let lines = own_lines(k, b, e, first, ChamferSize::Distances(size))?;
        let Some(normal) = normal_of(k, b, e, first)? else {
            return Ok(None);
        };
        let found = b.edge(e)?;
        let Some(curve) = found.curve.as_ref() else {
            return Ok(None);
        };
        let at = half_way(found.interval.min(), found.interval.max());
        let middle = curve.evaluate_point(k, at)?;
        planned.push(Planned {
            middle: [middle.x, middle.y, middle.z],
            ends: edge_end_points(b, e)?,
            normal,
            size,
            lines,
            near,
        });
    }
    if !clear_of_each_other(k, b, &picked, &planned)? {
        return Ok(None);
    }
    let expect = blend_expect(k, b, asked.contract)?.judged_by(asked.judge);
    Ok(Some((planned, expect)))
}

/// Whether each chamfer `planned`, of the edge at its place in `picked`, is held to something: to its own lines
/// where they are known, and else to its reach, which is then clear of every other's. False where the lines of
/// none are known.
///
/// # Errors
/// The kernel's errors from the reads.
fn clear_of_each_other(
    k: &Kernel,
    b: &mut Brep,
    picked: &[EdgeId],
    planned: &[Planned],
) -> solidcore::Result<bool> {
    if planned.iter().all(|one| one.lines.is_some()) {
        return Ok(true);
    }
    if planned.iter().all(|one| one.lines.is_none()) {
        return Ok(false);
    }
    let mut reaches = Vec::new();
    for (&e, one) in picked.iter().zip(planned) {
        let size = ChamferSize::Distances(one.size);
        let Some(reach) = ChamferReach::of(k, b, &[e], &[size])? else {
            return Ok(false);
        };
        reaches.push((reach, one.lines.is_some()));
    }
    let tol = b.tolerance();
    Ok(reaches.iter().enumerate().all(|(i, (reach, known))| {
        *known
            || reaches
                .iter()
                .enumerate()
                .all(|(j, (other, _))| i == j || reach.apart(other, tol))
    }))
}

/// The outward unit normal of the face `first` of `e` at the middle of `e`; `None` where it is none of its
/// faces.
///
/// # Errors
/// Those of [`faces_along`].
fn normal_of(
    k: &Kernel,
    b: &mut Brep,
    e: EdgeId,
    first: FaceId,
) -> solidcore::Result<Option<[f64; 3]>> {
    let mut normal = [0.0; 3];
    for (part, dir) in normal.iter_mut().zip([Vec3::X, Vec3::Y, Vec3::Z]) {
        let leans = faces_along(k, b, e, dir)?;
        let Some(&(_, lean)) = leans.iter().find(|(f, _)| *f == first) else {
            return Ok(None);
        };
        *part = lean;
    }
    Ok(Some(normal))
}

/// A copy of `on` with the edge `one` chamfered, the faces made marked; `None` where the edge is not on it as it
/// was.
///
/// # Errors
/// The kernel's errors from the copy and the marks, and those of the chamfer.
fn chamfered(
    on: &Body,
    one: &Planned,
    chamfer: &impl Fn(&Body, One) -> Result<Vec<usize>>,
) -> Result<Option<Body>> {
    let next = on.copy()?;
    let Some(edge) = crate::pick::edges(&next, &[one.middle], one.near)?
        .ok()
        .and_then(|found| found.first().copied())
    else {
        return Ok(None);
    };
    let whole = with_body("edges_in_turn", &next, |_, b| {
        let Some(&e) = b.edge_list().get(edge) else {
            return Ok(Ok::<_, Error>(false));
        };
        let near = one.near.max(edge::tolerance(b, e)?);
        Ok(Ok(same_ends(edge_end_points(b, e)?, one.ends, near)?))
    })??;
    if !whole {
        return Ok(None);
    }
    let made = chamfer(
        &next,
        One {
            edge,
            normal: one.normal,
            size: one.size,
        },
    )?;
    with_body("edges_in_turn", &next, |_, b| {
        let faces = b.face_list().to_vec();
        for f in made.iter().filter_map(|&i| faces.get(i)) {
            b.add_attribute(
                EntityRef::Face(*f),
                Attribute::application(MADE_ID, Behavior::Copy, RunOutMade),
            )?;
        }
        Ok(Ok::<_, Error>(()))
    })??;
    Ok(Some(next))
}

/// `out` less what the chamfer of the edge `one` alone takes off `snapshot`, the part before any.
///
/// # Errors
/// As [`chamfered`], and those of the booleans.
fn cut_off(
    snapshot: &Body,
    out: &Body,
    one: &Planned,
    chamfer: &impl Fn(&Body, One) -> Result<Vec<usize>>,
) -> Result<Option<Body>> {
    let Some(alone) = chamfered(snapshot, one, chamfer)? else {
        return Ok(None);
    };
    let Some(taken) = boolean(snapshot.copy()?, alone, BooleanOp::Subtract)? else {
        return Ok(None);
    };
    boolean(out.copy()?, taken, BooleanOp::Subtract)
}

/// The mark of a face made ([`MADE_ID`]) on `f`, if it carries one.
fn made_mark(b: &Brep, f: FaceId) -> Option<AttributeHandle> {
    b.entity_attributes(EntityRef::Face(f))
        .iter()
        .find(|(_, a)| a.attribute_id() == MADE_ID)
        .map(|&(h, _)| h)
}
