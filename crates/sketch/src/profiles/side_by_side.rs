//! Splines that share both ends and lie a hair apart all the way between them, without crossing
//! (#44445). The search for areas takes one of them, and here each area gets the one that bounds it.

use super::{APART, Island, IslandLoop, LoopParamSpan, LoopSegSource, bounds_a_region};
use crate::model::{CurveKind, Sketch};
use cad_geom::side_by_side::{Side, keeps_clear, part_clearly, same_ends, side_beside};
use cad_values::{Loop2, Seg2, Vec2};
use solidcraft_geom::prelude::*;

/// The most curves with the same two ends that are compared with each other.
const MOST_TOGETHER: usize = 32;

/// One curve of a [`Sheaf`], run the way they all run there.
#[derive(Clone)]
struct Strand {
    curve: usize,
    id: String,
    segs: Vec<Seg2>,
    /// One for each of `segs`.
    sources: Vec<LoopSegSource>,
}

impl Strand {
    fn new(sk: &Sketch, curve: usize) -> Option<Strand> {
        let id = sk.curves.get(curve)?.id.clone();
        let segs = sk.exact_segs(curve)?;
        let seg_count = segs.len();
        let source = |seg_index: usize| {
            let span = Some(LoopParamSpan::Exact { seg_index, seg_count, u0: 0.0, u1: 1.0 });
            LoopSegSource { curve, id: id.clone(), span, closed: false }
        };
        let sources = (0..seg_count).map(source).collect();
        Some(Strand { curve, id, segs, sources })
    }

    fn start(&self) -> Option<Vec2> {
        self.segs.first().map(Seg2::start)
    }

    fn end(&self) -> Option<Vec2> {
        self.segs.last().map(Seg2::end)
    }

    fn reversed(&self) -> Strand {
        Strand {
            curve: self.curve,
            id: self.id.clone(),
            segs: self.segs.iter().rev().map(Seg2::reversed).collect(),
            sources: self.sources.iter().rev().map(LoopSegSource::reversed).collect(),
        }
    }
}

/// Curves that share both ends and lie side by side between them, no two further apart than
/// [`APART`] ([`side_beside`]).
pub(super) struct Sheaf {
    /// From the rightmost to the leftmost, all run the same way.
    strands: Vec<Strand>,
    /// The curve drawn first, which the search takes for all of them.
    searched: usize,
}

impl Sheaf {
    /// Every sheaf of two or more among `curves` that the other curves keep clear of, but for
    /// passing or ending at its ends. Beside curves that cross one of its own, or end on one, it
    /// matters where each of them runs, so there the search needs them all.
    pub(super) fn all(sk: &Sketch, curves: &[usize]) -> Vec<Sheaf> {
        let splines: Vec<(usize, (Vec2, Vec2))> = curves
            .iter()
            .filter_map(|&ci| {
                let kind = &sk.curves.get(ci)?.kind;
                let (a, b) = kind.ends().filter(|_| matches!(kind, CurveKind::Spline { .. }))?;
                let (a, b) = (sk.point(a)?, sk.point(b)?);
                (a.is_finite() && b.is_finite()).then_some((ci, (a, b)))
            })
            .collect();
        let ends: Vec<(Vec2, Vec2)> = splines.iter().map(|(_, ends)| *ends).collect();
        let mut sheaves: Vec<Sheaf> = Vec::new();
        for group in same_ends(&ends).iter().filter(|group| group.len() <= MOST_TOGETHER) {
            let mut found: Vec<Sheaf> = Vec::new();
            for strand in group.iter().filter_map(|i| Strand::new(sk, splines.get(*i)?.0)) {
                if !found.iter_mut().any(|sheaf| sheaf.takes(&strand)) {
                    found.push(Sheaf { searched: strand.curve, strands: vec![strand] });
                }
            }
            sheaves.extend(found.into_iter().filter(|sheaf| sheaf.strands.len() > 1));
        }
        if sheaves.is_empty() {
            return sheaves;
        }
        let drawn: Vec<(usize, Vec<Seg2>)> = curves.iter().map(|&ci| (ci, sk.exact_segs(ci).unwrap_or_else(|| sk.segs(ci)))).collect();
        sheaves.retain(|sheaf| sheaf.keeps_apart_from(&drawn));
        sheaves
    }

    /// Takes `strand` in at its place where it is certain to lie beside every curve already here,
    /// and says whether it did.
    fn takes(&mut self, strand: &Strand) -> bool {
        let turned = self.strands.first().and_then(Strand::start) != strand.start();
        let placed = if turned { strand.reversed() } else { strand.clone() };
        let sides: Option<Vec<Side>> = self.strands.iter().map(|other| side_beside(&other.segs, &placed.segs, APART)).collect();
        let Some(sides) = sides else { return false };
        // It is to the left of the ones before its place and to the right of the ones after.
        let at = sides.iter().take_while(|side| **side == Side::Left).count();
        if sides.iter().skip(at).any(|side| *side == Side::Left) {
            return false;
        }
        self.strands.insert(at, placed);
        true
    }

    /// Whether every curve of `drawn` that is not of this sheaf keeps clear of it, and those that end
    /// at its ends keep clear of each other: where a side is drawn twice there, the search finds its
    /// second drawing with all the curves.
    fn keeps_apart_from(&self, drawn: &[(usize, Vec<Seg2>)]) -> bool {
        let Some(one) = self.strands.first() else { return false };
        let ours = |ci: usize| self.strands.iter().any(|s| s.curve == ci);
        let others: Vec<&[Seg2]> = drawn.iter().filter(|(ci, _)| !ours(*ci)).map(|(_, segs)| segs.as_slice()).collect();
        others.iter().flat_map(|segs| segs.iter()).all(|seg| keeps_clear(seg, &one.segs, APART))
            && [one.start(), one.end()].into_iter().flatten().all(|p| part_clearly(p, &others, APART))
    }

    /// The curves that the search goes without.
    pub(super) fn left_out(&self) -> impl Iterator<Item = usize> + '_ {
        self.strands.iter().map(|s| s.curve).filter(|ci| *ci != self.searched)
    }

    /// Whether the searched curve bounds a region of `island`, and is whole in each that has it.
    pub(super) fn bounds_whole(&self, island: &Island) -> bool {
        let Some(own) = self.strands.iter().find(|s| s.curve == self.searched) else { return false };
        let back = own.reversed();
        let beside: Vec<&IslandLoop> = island.loops.iter().filter(|l| l.seg_sources.iter().any(|s| s.curve == own.curve)).collect();
        !beside.is_empty() && beside.iter().all(|l| run_of(l, own, &back).is_some())
    }

    /// Gives each region of `island` beside the searched curve the one of this sheaf that bounds it,
    /// and adds the strips between them. A region lies to the left of its outline: beside one that
    /// runs along the curves that is the leftmost, beside one that runs back the rightmost.
    ///
    /// The other curves are noted beside it, so that a pick saved with their names finds its region.
    pub(super) fn spread(&self, island: &mut Island) {
        let Some(own) = self.strands.iter().find(|s| s.curve == self.searched) else { return };
        let (Some(rightmost), Some(leftmost)) = (self.strands.first(), self.strands.last()) else { return };
        let (back, rightmost) = (own.reversed(), rightmost.reversed());
        let mut comp = None;
        for l in &mut island.loops {
            let Some((first, along)) = run_of(l, own, &back) else { continue };
            comp = comp.or(Some(l.comp));
            self.bound(l, first, own, if along { leftmost } else { &rightmost });
        }
        let Some(comp) = comp else { return };
        island.loops.extend(self.strands.iter().zip(self.strands.iter().skip(1)).filter_map(|(right, left)| strip(right, left, comp)));
    }

    /// Puts `new` in the place of the searched curve `own`, whose run in `l` starts at `first`.
    fn bound(&self, l: &mut IslandLoop, first: usize, own: &Strand, new: &Strand) {
        // The segments and their sources after the run, in order.
        let n = l.lp.segs.len();
        let rest = || (own.segs.len()..n).map(|k| (first + k) % n);
        let segs = new.segs.iter().copied().chain(rest().filter_map(|i| l.lp.segs.get(i).copied())).collect();
        let sources = new.sources.iter().cloned().chain(rest().filter_map(|i| l.seg_sources.get(i).cloned())).collect();
        let mut ids = std::mem::take(&mut l.ids);
        let mut alternates = std::mem::take(&mut l.alternates);
        alternates.resize(ids.len(), Vec::new());
        for (id, others) in ids.iter_mut().zip(&mut alternates) {
            if *id == own.id {
                id.clone_from(&new.id);
                others.extend(self.strands.iter().filter(|s| s.curve != new.curve).map(|s| s.id.clone()));
            }
        }
        let mut complete = l.complete.take();
        if let Some(complete) = &mut complete {
            complete.iter_mut().filter(|id| **id == own.id).for_each(|id| id.clone_from(&new.id));
            complete.sort();
        }
        let split_from = l.split_from.take();
        *l = IslandLoop::new(Loop2 { segs }, ids, l.comp, complete, l.key).with_alternates(alternates).with_seg_sources(sources);
        l.split_from = split_from;
    }
}

/// Where the outline of `l` starts to run along the whole curve `own`, and whether it runs its way
/// or as `back` does. `None` where it has none of it, only a part, or has it twice.
fn run_of(l: &IslandLoop, own: &Strand, back: &Strand) -> Option<(usize, bool)> {
    let (segs, sources) = (&l.lp.segs, &l.seg_sources);
    let n = segs.len();
    let on = |i: usize| sources.get(i % n).is_some_and(|s| s.curve == own.curve);
    if n == 0 || sources.len() != n || (0..n).filter(|i| on(*i)).count() != own.segs.len() {
        return None;
    }
    let first = (0..n).find(|i| on(*i) && !on(i + n - 1))?;
    let runs = |s: &Strand| s.segs.iter().enumerate().all(|(k, seg)| segs.get((first + k) % n) == Some(seg));
    if runs(own) { Some((first, true)) } else { runs(back).then_some((first, false)) }
}

/// The region between two neighbours of a sheaf. `None` where it is no wider than round-off.
fn strip(right: &Strand, left: &Strand, comp: usize) -> Option<IslandLoop> {
    let back = left.reversed();
    let lp = Loop2 { segs: right.segs.iter().chain(&back.segs).copied().collect() };
    let sources: Vec<LoopSegSource> = right.sources.iter().chain(&back.sources).cloned().collect();
    let ids: Vec<String> = sources.iter().map(|s| s.id.clone()).collect();
    let alternates = vec![Vec::new(); ids.len()];
    // After every loop that was traced from the same curve.
    let key = (1, right.curve.min(left.curve), usize::MAX);
    bounds_a_region(lp.signed_area(), lp.segs.iter().map(Seg2::length).sum())
        .then(|| IslandLoop::new(lp, ids, comp, None, key).with_alternates(alternates).with_seg_sources(sources))
}
