//! Not upstream (tangency-labs/solidcraft#43332): a chamfer that came out on the wrong side of its
//! cut. Where two faces meet along two edges (a flat cut on a cone's side), the blend executives
//! can cut the right corner off and then keep the corner and drop the part. The kernel says which
//! points of a part a chamfer cannot get to ([`solidcore::blend::chamfer_reach`]); here every pass of
//! a chamfer is held to them ([`Watch`]), and the part is built from what is known to come off it
//! ([`other_side`]).

use std::cell::RefCell;

use solidcore::blend::chamfer_reach::{between_twins, Between, ChamferReach, Witness};
use solidcore::blend::fillet_executive::session::with_rail_ends_on_the_picked_edge;
use solidcore::blend::fillet_geom::p2::edges_apart_on_the_same_faces;
use solidcore::geom::attribute::{Attribute, Behavior};
use solidcore::query::api_queries::face_internal_point;
use solidcore::topology::brep::p3::brep_copy;
use solidcore::topology::EdgeId;
use solidcore::{Brep, EntityRef, Kernel, Point3};

use super::apex_cone::Sizes;
use super::{
    blend_expect, chamfer_sides_once, done, first_faces, half_way, run_out_mark, side_size,
    solids_and_shells, stops_the_work, without_run_out_marks, Along, InTurn, RunOutMade, Section,
    RUN_OUT_MADE_ID,
};
use crate::body::{make_box, Body, Contract, Expect, FinishJudge};
use crate::boolean::boolean;
use crate::measure::{locate_points, Located};
use crate::session::with_body;
use crate::{BooleanOp, ChamferSecond, Error, PointClass, Result};

/// Why a chamfer that lost the part's far side is not kept.
const WRONG_SIDE: &str = "the chamfer kept the corner it should cut off, not the part";

/// What [`watching`] has seen on this thread.
enum Seen {
    /// It is not running.
    Off,
    /// It is, and no chamfer has come out on the wrong side.
    None,
    /// The first that has, as it came out.
    WrongSide(Body),
}

thread_local! {
    static SEEN: RefCell<Seen> = const { RefCell::new(Seen::Off) };
}

/// `f`, and the first chamfer refused in it for the side it kept ([`Watch::refused`]), as it came
/// out: what should have been cut off.
pub(super) fn watching<T>(f: impl FnOnce() -> T) -> (T, Option<Body>) {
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
        Seen::WrongSide(chip) => Some(chip),
        Seen::Off | Seen::None => None,
    };
    (made, chip)
}

/// Whether [`watching`] has seen a chamfer come out on the wrong side of its cut.
pub(super) fn seen_a_wrong_side() -> bool {
    SEEN.with(|s| matches!(*s.borrow(), Seen::WrongSide(_)))
}

/// The points of a part that one pass's chamfer cannot get to.
pub(super) struct Watch(Vec<Witness>);

impl Watch {
    /// Those of `b` for a pass of `edges` with `section`; `None` for one that is no chamfer, or whose reach the
    /// kernel does not bound. `b` is left as it was, trim curves included.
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
        let watched = b.with_rollback(
            |b| {
                let Some(reach) = ChamferReach::of(k, b, edges, sizes)? else {
                    return Ok(None);
                };
                reach.beyond(k, b, edges).map(Some)
            },
            |_| false,
        );
        match watched {
            Ok(points) => Ok(points.filter(|p| !p.is_empty()).map(Watch)),
            Err(e) if e.is_cancelled() => Err(e),
            Err(_) => Ok(None),
        }
    }

    /// Whether a point is gone from the boundary of `b`, the part after the pass.
    fn lost(&self, k: &Kernel, b: &Brep) -> bool {
        let unnamed: Vec<[f64; 3]> = self
            .0
            .iter()
            .filter(|w| !w.still_named(k, b))
            .map(|w| [w.at.x, w.at.y, w.at.z])
            .collect();
        !unnamed.is_empty()
            && locate_points(k, b, &unnamed)
                .iter()
                .any(|at| matches!(at, Ok(Located::InRegion { .. })))
    }

    /// The refusal of the pass's result `b` where it lost a point the chamfer cannot get to, noted
    /// for [`watching`].
    ///
    /// # Errors
    /// Those of the copy that is noted.
    pub(super) fn refused(&self, k: &mut Kernel, b: &Brep) -> solidcore::Result<Option<Error>> {
        if !self.lost(k, b) {
            return Ok(None);
        }
        if SEEN.with(|s| matches!(*s.borrow(), Seen::None)) {
            let chip = Body::new(brep_copy(k, b)?);
            SEEN.with(|s| s.replace(Seen::WrongSide(chip)));
        }
        Ok(Some(Error::Unsupported(WRONG_SIDE)))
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
    expect: Expect,
}

/// `asked` of `body`, or `None` for more edges than one and for a chamfer that cannot be checked.
fn plan(body: &Body, asked: Asked<'_>) -> Result<Option<Planned>> {
    let &[edge] = asked.edges else {
        return Ok(None);
    };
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
            return Ok(Ok(None));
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
            return Ok(Ok(None));
        };
        let size = side_size(distance, second);
        let Some(reach) = ChamferReach::of(k, b, &[e], &[size])? else {
            return Ok(Ok(None));
        };
        let far = reach.beyond(k, b, &[e])?;
        let found = b.edge(e)?;
        let Some(curve) = found.curve.as_ref().filter(|_| !far.is_empty()) else {
            return Ok(Ok(None));
        };
        let middle =
            curve.evaluate_point(k, half_way(found.interval.min(), found.interval.max()))?;
        let between = between_twins(k, b, e, first, size)?;
        let expect = blend_expect(k, b, asked.contract)?.judged_by(asked.judge);
        Ok(Ok::<_, Error>(Some((
            (distance, second),
            reach,
            Watch(far),
            middle,
            between,
            expect,
        ))))
    })??;
    Ok(
        laid_out.map(|(size, reach, watch, middle, between, expect)| Planned {
            snapshot,
            seen,
            size,
            reach,
            watch,
            middle,
            between,
            expect,
        }),
    )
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
/// they meet along one, and no rail can end on the other.
///
/// The faces made are returned by index in `body`'s native face list. `None`, `body` untouched,
/// where neither gives the chamfer asked for: the piece runs out of the chamfer's reach, the
/// picked edge is still there, a point out of its reach is gone, or the part comes apart.
///
/// # Errors
/// The kernel's errors from the reads and the booleans; the contract's refusals;
/// [`Error::ChangedMeanwhile`] where another call changed `body` meanwhile.
pub(super) fn other_side(
    body: &Body,
    asked: Asked<'_>,
    chip: Option<Body>,
) -> Result<Option<Vec<usize>>> {
    let Some(planned) = plan(body, asked)? else {
        return Ok(None);
    };
    if let Some(chip) = chip {
        match without(body, &planned, chip, asked.contract) {
            Ok(None) => {}
            Err(e) if !stops_the_work(&e) => {}
            made => return made,
        }
    }
    match taken_when_cut_apart(&planned)? {
        Some(taken) => without(body, &planned, taken, asked.contract),
        None => Ok(None),
    }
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

/// `body` less `taken`, where that is the chamfer planned ([`other_side`]).
fn without(
    body: &Body,
    planned: &Planned,
    taken: Body,
    contract: Contract,
) -> Result<Option<Vec<usize>>> {
    // where each face of the piece is, and whether all of the piece is within the chamfer's reach
    let inner = with_body("other_side", &taken, |k, b| {
        let tol = b.tolerance();
        for v in b.vertex_list().to_vec() {
            if !planned.reach.holds(b.vertex(v)?.point, tol) {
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
    if made.is_empty() {
        return Ok(None);
    }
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
    let Some(out) = boolean(planned.snapshot.copy()?, taken, BooleanOp::Subtract)? else {
        return Ok(None);
    };
    let m = planned.middle;
    if solids_and_shells(&out)? != whole
        || out.classify_point([m.x, m.y, m.z])? != PointClass::Outside
    {
        return Ok(None);
    }
    let made = with_body("other_side", &out, |k, b| {
        if planned.watch.lost(k, b) {
            return Ok(Ok(None));
        }
        if let Err(e) = done(k, b, planned.expect, contract)? {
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
    use solidcore::surface::procedural_blend::chamfer::ChamferSize;

    /// The top front edge of the box 10 by 10 by 10 at the origin.
    const EDGE: [f64; 3] = [5.0, 0.0, 10.0];

    fn cube() -> Body {
        make_box([0.0; 3], [10.0; 3]).unwrap()
    }

    fn edge_at(b: &Body, p: [f64; 3]) -> usize {
        crate::pick::edges(b, &[p], 1e-6).unwrap().unwrap()[0]
    }

    fn less(a: &Body, b: &Body) -> Body {
        boolean(a.copy().unwrap(), b.copy().unwrap(), BooleanOp::Subtract)
            .unwrap()
            .unwrap()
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
        let corner = less(&cube, &right);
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
        assert!((chip.unwrap().volume(1e-9).unwrap() - 5.0).abs() < 1e-6);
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
        let elsewhere = less(&whole, &chamfered([5.0, 10.0, 0.0]));
        let made = other_side(&whole, asked, Some(elsewhere)).unwrap();
        assert!(made.is_none());
        assert!((whole.volume(1e-9).unwrap() - 1000.0).abs() < 1e-6);
        let corner = less(&whole, &chamfered(EDGE));
        let made = other_side(&whole, asked, Some(corner)).unwrap();
        assert_eq!(made.map(|faces| faces.len()), Some(1));
        assert!((whole.volume(1e-9).unwrap() - 995.0).abs() < 1e-6);
    }
}
