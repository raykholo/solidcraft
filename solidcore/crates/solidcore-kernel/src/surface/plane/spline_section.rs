//! Plane sections of a loft between translated spline profiles. If each row has a constant signed
//! height and the heights have opposite signs, the plane equation on the net
//! is linear in the loft parameter and independent of the profile parameter.
//! The isocurve keeps the knots of the profile, including across joined spans.
//!
//! [`rulings`] is the other way round: the two rows are one profile moved along a
//! straight line that runs along the plane, so the section is that line at each
//! place the profile meets the plane. [`add_lost_crossings`] adds those the general
//! intersector lost.

use std::f64::consts::PI;

use super::p2::{ClipPurpose, PlaneOwner};
use super::Plane;
use crate::curve::curve::{Curve, CurveKind};
use crate::error::{Result, SolidError};
use crate::geom::expansion as exact;
use crate::geom::extent1d::Extent1d;
use crate::geom::extent2d::Extent2d;
use crate::geom::vector3d::Point3;
use crate::kernel::{Dip, Kernel};
use crate::math::{det, EFF_ZERO, EFF_ZERO_SQRT};
use crate::nurbs::b_spline_curve::BSplineCurve;
use crate::nurbs::b_spline_surface::{BSplineSurface, IsoCurveOptions, SurfParamType};
use crate::nurbs::crv_basic::Curve as NurbCurve;
use crate::nurbs::math::{CPoint, NOW, NOZ};
use crate::nurbs::srf_basic::Direction;
use crate::surface::surf_of_extrusion::{CurveOrientType, SurfOfExtrusion};
use crate::surface::surface::p2::{SurfaceIntersection, TsectCurveType};
use crate::surface::surface::plane_crossings::meetings;
use crate::surface::surface::Surface;

fn height(plane: &Plane, p: CPoint) -> Option<Vec<f64>> {
    if (p.w != NOW && p.w != 1.0) || p.z == NOZ {
        return None;
    }
    let o = plane.position().origin();
    let n = plane.position().z_axis();
    let component = |x, origin, normal| exact::scale(&exact::sub(&[x], &[origin]), normal);
    let xy = exact::add(&component(p.x, o.x, n.x)?, &component(p.y, o.y, n.y)?);
    Some(exact::add(&xy, &component(p.z, o.z, n.z)?))
}

fn iso_parameter(spline: &BSplineSurface, plane: &Plane) -> Option<(SurfParamType, f64, bool)> {
    let net = spline.gw_nurb()?;
    let (direction, knots, rows, last) = match (net.p(), net.n(), net.q(), net.m()) {
        (1, rows, degree, last) if rows >= 1 && degree > 1 => {
            (SurfParamType::U, net.u_knots(), rows, last)
        }
        (degree, last, 1, rows) if rows >= 1 && degree > 1 => {
            (SurfParamType::V, net.v_knots(), rows, last)
        }
        _ => return None,
    };
    let multi_span = rows > 1;
    // Multi-span degree-1 translated extrusions arise when extending a spline wall.
    // Restrict the multi-span fast path to closed profiles (e.g. periodic spline loops)
    // so open extended extrusions stay on the general surface intersector.
    if multi_span {
        let profile_dir = if direction == SurfParamType::U {
            Direction::V
        } else {
            Direction::U
        };
        if !net.is_closed(profile_dir) {
            return None;
        }
    }
    // A clamped degree-1 knot vector with `rows + 1` control rows has length `rows + 3`:
    // `[k_0, k_0, k_1, ..., k_{rows-1}, k_rows, k_rows]`, with strictly increasing spans.
    if knots.len() != rows.checked_add(3)? {
        return None;
    }
    #[allow(clippy::float_cmp)] // clamped end knots repeated as stored
    let clamped = knots.first() == knots.get(1) && knots.get(rows + 1) == knots.get(rows + 2);
    if !clamped {
        return None;
    }
    let span_knots = knots.get(1..=rows + 1)?;
    if !span_knots.windows(2).all(|w| matches!(w, [a, b] if a < b)) {
        return None;
    }
    let at = |row: usize, i: usize| -> Option<CPoint> {
        if direction == SurfParamType::U {
            net.cpt(row, i).ok()
        } else {
            net.cpt(i, row).ok()
        }
    };
    // The profile and its translates have the same knots and derivatives. On a
    // twisted ruled surface the rails used to construct adjoining rounds also
    // depend on the surface parameterization; keep their usual intersection.
    let displacement = |p: CPoint, q: CPoint| {
        [(p.x, q.x), (p.y, q.y), (p.z, q.z)].map(|(x, y)| exact::sub(&[y], &[x]))
    };
    let mut heights: Vec<Vec<f64>> = Vec::new();
    for row in 0..=rows {
        heights.push(height(plane, at(row, 0)?)?);
    }
    let first_h = heights.first()?;
    let last_h = heights.last()?;
    if exact::sign(first_h) * exact::sign(last_h) != -1 {
        return None;
    }
    let overall = exact::sign(&exact::sub(last_h, first_h));
    if overall == 0 {
        return None;
    }
    for w in heights.windows(2) {
        let [a, b] = w else {
            return None;
        };
        if exact::sign(&exact::sub(b, a)) != overall {
            return None;
        }
    }
    for row in 0..rows {
        let h_row = heights.get(row)?;
        let shift = displacement(at(row, 0)?, at(row + 1, 0)?);
        for i in 1..=last {
            let p = at(row, i)?;
            let q = at(row + 1, i)?;
            if (q.w != NOW && q.w != 1.0)
                || q.z == NOZ
                || !exact::is_zero(&exact::sub(&height(plane, p)?, h_row))
                || !displacement(p, q)
                    .iter()
                    .zip(&shift)
                    .all(|(delta, reference)| exact::is_zero(&exact::sub(delta, reference)))
            {
                return None;
            }
        }
    }
    let lo = *span_knots.first()?;
    let hi = *span_knots.last()?;
    for row in 0..rows {
        let a = heights.get(row)?;
        let b = heights.get(row + 1)?;
        let sa = exact::sign(a);
        let sb = exact::sign(b);
        let k0 = *span_knots.get(row)?;
        let k1 = *span_knots.get(row + 1)?;
        if sa == 0 {
            return (k0 > lo && k0 < hi).then_some((direction, k0, multi_span));
        }
        if sa * sb == -1 {
            let fraction = exact::to_f64(a) / exact::to_f64(&exact::sub(a, b));
            let t = (k1 - k0).mul_add(fraction, k0);
            return (t > k0 && t < k1).then_some((direction, t, multi_span));
        }
    }
    None
}

fn section_uv_curves(
    plane: &Plane,
    direction: SurfParamType,
    t: f64,
    curve: &Curve,
) -> Result<Option<(Curve, Curve)>> {
    let ivl = curve.natural_interval();
    let (s0, s1) = (ivl.min(), ivl.max());
    if !(s0 < s1 && s0.is_finite() && s1.is_finite()) {
        return Ok(None);
    }
    let (p0, p1) = if direction == SurfParamType::U {
        (CPoint::new(t, s0, NOZ, NOW), CPoint::new(t, s1, NOZ, NOW))
    } else {
        (CPoint::new(s0, t, NOZ, NOW), CPoint::new(s1, t, NOZ, NOW))
    };
    let spline_uv = Curve::from(BSplineCurve::from_nurb(
        NurbCurve::new(vec![p0, p1], 1, vec![s0, s0, s1, s1])?,
        2,
        false,
    ));
    let CurveKind::BSpline(bsp) = curve.kind() else {
        return Ok(None);
    };
    let Some(nurb) = bsp.gw_nurb() else {
        return Ok(None);
    };
    let mut uv_pw = Vec::new();
    for &pt in nurb.cpts() {
        if (pt.w != NOW && pt.w != 1.0) || pt.z == NOZ {
            return Ok(None);
        }
        let uv = plane.project_point_to_uv_domain(Point3::new(pt.x, pt.y, pt.z));
        if !(uv.x.is_finite() && uv.y.is_finite()) {
            return Ok(None);
        }
        uv_pw.push(CPoint::new(uv.x, uv.y, NOZ, NOW));
    }
    let plane_uv = Curve::from(BSplineCurve::from_nurb(
        NurbCurve::new(uv_pw, nurb.degree(), nurb.knots().to_vec())?,
        2,
        false,
    ));
    Ok(Some((spline_uv, plane_uv)))
}

pub(crate) fn intersect(
    k: &Kernel,
    spline: &BSplineSurface,
    domain: &Extent2d,
    plane: &Plane,
    plane_domain: &Extent2d,
    tolerance: f64,
) -> Result<Option<SurfaceIntersection>> {
    let Some((direction, t, multi_span)) = iso_parameter(spline, plane) else {
        return Ok(None);
    };
    let interval = if direction == SurfParamType::U {
        domain.u_interval()
    } else {
        domain.v_interval()
    };
    let natural = spline.natural_uv_domain();
    let interior = interval.min() < t && t < interval.max();
    if !(interior
        && natural.contains_point(domain.min(), 0.0)
        && natural.contains_point(domain.max(), 0.0))
    {
        return Ok(None);
    }
    let iso = spline.create_iso_parametric_curve(
        k,
        direction,
        t,
        IsoCurveOptions {
            domain: Some(*domain),
            uv_iso_curve: false,
        },
    )?;
    let clip = plane.clip_curve(
        k,
        plane_domain,
        &Curve::from(iso.curve),
        tolerance,
        ClipPurpose::Section,
    )?;
    if !clip.proper_crossings || clip.curves.is_empty() {
        return Ok(None);
    }
    let mut result = SurfaceIntersection::default();
    for curve in clip.curves {
        let Some(bound) = plane
            .curve_deviation(&curve)
            .filter(|&gap| gap <= tolerance)
        else {
            return Ok(None);
        };
        let kind = if curve.is_degenerate(k, EFF_ZERO, None)? {
            TsectCurveType::Touching
        } else {
            TsectCurveType::Crossing
        };
        let (uv1, uv2) = if multi_span {
            if kind == TsectCurveType::Touching {
                return Ok(None);
            }
            let Some((spline_uv, plane_uv)) = section_uv_curves(plane, direction, t, &curve)?
            else {
                return Ok(None);
            };
            (Some(spline_uv), Some(plane_uv))
        } else {
            (None, None)
        };
        result.curves_3d.push(curve);
        result.curve_types.push(kind);
        result.deviations.push(bound);
        result.surface1_uv_curves.push(uv1);
        result.surface2_uv_curves.push(uv2);
    }
    Ok(Some(result))
}

/// A spline net that is one profile and its exact translate, joined by straight lines.
struct Swept<'a> {
    /// Whether the straight direction is u.
    along_u: bool,
    degree: usize,
    profile_knots: &'a [f64],
    /// The two parameters the rows stand at.
    rows_at: (f64, f64),
    /// The first row's control points.
    profile: Vec<CPoint>,
    /// From a point of the first row to its image on the second.
    by: Point3,
}

fn swept(spline: &BSplineSurface) -> Option<Swept<'_>> {
    let net = spline.gw_nurb()?;
    let (along_u, degree, last, profile_knots, ruling_knots) =
        match (net.p(), net.n(), net.q(), net.m()) {
            (1, 1, degree, last) if degree > 1 => {
                (true, degree, last, net.v_knots(), net.u_knots())
            }
            (degree, last, 1, 1) if degree > 1 => {
                (false, degree, last, net.u_knots(), net.v_knots())
            }
            _ => return None,
        };
    let &[a, b, c, d] = ruling_knots else {
        return None;
    };
    #[allow(clippy::float_cmp)] // clamped end knots repeated as stored
    let clamped = a == b && c == d && b < c;
    if !clamped {
        return None;
    }
    let row = |row: usize| -> Option<Vec<CPoint>> {
        (0..=last)
            .map(|i| {
                let p = if along_u {
                    net.cpt(row, i)
                } else {
                    net.cpt(i, row)
                };
                p.ok().filter(|p| (p.w == NOW || p.w == 1.0) && p.z != NOZ)
            })
            .collect()
    };
    let (low, high) = (row(0)?, row(1)?);
    let shift = |p: &CPoint, q: &CPoint| {
        [(p.x, q.x), (p.y, q.y), (p.z, q.z)].map(|(x, y)| exact::sub(&[y], &[x]))
    };
    let (first, moved) = (low.first()?, high.first()?);
    let by = shift(first, moved);
    let translated = low.iter().zip(&high).all(|(p, q)| {
        shift(p, q)
            .iter()
            .zip(&by)
            .all(|(delta, reference)| exact::is_zero(&exact::sub(delta, reference)))
    });
    let by = Point3::new(moved.x - first.x, moved.y - first.y, moved.z - first.z);
    translated.then_some(Swept {
        along_u,
        degree,
        profile_knots,
        rows_at: (b, c),
        profile: low,
        by,
    })
}

/// A profile's height over a plane along its parameter: the spline of the control points'
/// heights, held in the x coordinate.
struct HeightProfile {
    height: Curve,
    degree: usize,
    knots: Vec<f64>,
    /// Two heights closer than this are not told apart.
    noise: f64,
}

impl HeightProfile {
    /// `None` when the heights are not finite or their evaluation has no error bound.
    fn new(net: &Swept<'_>, plane: &Plane) -> Result<Option<Self>> {
        let Some(heights) = net
            .profile
            .iter()
            .map(|&p| {
                let h = exact::to_f64(&height(plane, p)?);
                h.is_finite().then_some(CPoint::new(h, 0.0, 0.0, NOW))
            })
            .collect::<Option<Vec<_>>>()
        else {
            return Ok(None);
        };
        let knots = net.profile_knots.to_vec();
        let height = Curve::from(BSplineCurve::from_nurb(
            NurbCurve::new(heights, net.degree, knots.clone())?,
            3,
            false,
        ));
        // One evaluation's bound is over a hundred times the rounding of the control heights. A
        // comparison has two evaluations.
        let start = height.natural_interval().min();
        Ok(height.point_error_bound(start).map(|error| Self {
            height,
            degree: net.degree,
            knots,
            noise: 4.0 * error,
        }))
    }

    /// The distance from the plane at `t`.
    fn gap(&self, k: &Kernel, t: f64) -> Result<f64> {
        Ok(self.height.evaluate_point(k, t)?.x.abs())
    }

    /// Knot spans whose height is identically zero, from their entire control hull.
    /// Small nonzero heights are never flat, irrespective of the model tolerance.
    fn flat_spans(&self, start: f64, end: f64) -> Vec<Extent1d> {
        let mut spans = Vec::new();
        let CurveKind::BSpline(spline) = self.height.kind() else {
            return spans;
        };
        let Some(nurb) = spline.gw_nurb() else {
            return spans;
        };
        for s in self.degree..nurb.cpts().len() {
            let (Some(&a), Some(&b)) = (self.knots.get(s), self.knots.get(s + 1)) else {
                continue;
            };
            let (a, b) = (a.max(start), b.min(end));
            if a >= b {
                continue;
            }
            let hull = s
                .checked_sub(self.degree)
                .and_then(|first| nurb.cpts().get(first..=s));
            if hull.is_some_and(|h| h.iter().all(|p| p.x == 0.0)) {
                spans.push(Extent1d::from_min_max(a, b));
            }
        }
        spans
    }

    /// The heights between `start` and `end`. On each knot span the height is a polynomial of
    /// degree `n`, read at the `2 n` Chebyshev points. The largest of those readings is at least
    /// `cos(pi / 4)` of the polynomial's largest value there (Ehlich and Zeller).
    fn readings(&self, k: &Kernel, start: f64, end: f64) -> Result<Vec<f64>> {
        let mut readings = Vec::new();
        let count = 2 * self.degree;
        for span in self.knots.windows(2) {
            let &[a, b] = span else {
                continue;
            };
            let (a, b) = (a.max(start), b.min(end));
            if a >= b {
                continue;
            }
            for i in 0..count {
                let angle = PI * (2 * i + 1) as f64 / (2 * count) as f64;
                let t = 0.5 * (a + b) + 0.5 * (b - a) * det::cos(angle);
                readings.push(self.height.evaluate_point(k, t)?.x);
            }
        }
        Ok(readings)
    }

    /// Whether the profile leaves the plane between `from` and `to`: somewhere between them
    /// it is farther from the plane than at either. Between two true contacts, where the
    /// height is zero, no departure above the noise is missed by more than the factor of
    /// [`Self::readings`].
    fn leaves_between(&self, k: &Kernel, from: (f64, f64), to: (f64, f64)) -> Result<bool> {
        let bar = from.1.max(to.1) + self.noise;
        let (start, end) = (from.0.min(to.0), from.0.max(to.0));
        Ok(self.readings(k, start, end)?.iter().any(|h| h.abs() > bar))
    }

    /// The side of the plane the profile runs on between `start` and `end`: `Some(true)` above
    /// it. `None` where it reads on both sides, or nowhere farther from it than the noise.
    fn side_between(&self, k: &Kernel, start: f64, end: f64) -> Result<Option<bool>> {
        let readings = self.readings(k, start, end)?;
        let above = readings.iter().any(|&h| h > self.noise);
        let below = readings.iter().any(|&h| h < -self.noise);
        Ok((above != below).then_some(above))
    }

    /// Whether the profile truly touches the plane at the turning point of its height nearest
    /// `at`, searched by Newton's method between `start` and `end`: its height there is zero
    /// within the noise. A side that stops short of the plane, or dips through it and comes
    /// back, by a few nanometres has a turning point too, but not on the plane.
    fn touches(&self, k: &Kernel, at: f64, start: f64, end: f64) -> Result<bool> {
        let mut t = at;
        for _ in 0..TOUCH_STEPS {
            let read = self.height.evaluate(k, t, 2, false, false)?;
            let (Some(slope), Some(bend)) = (read.get(1), read.get(2)) else {
                return Ok(false);
            };
            if bend.x == 0.0 {
                break;
            }
            let next = t - slope.x / bend.x;
            if !next.is_finite() || next <= start || next >= end {
                return Ok(false);
            }
            if next == t {
                break;
            }
            t = next;
        }
        Ok(self.gap(k, t)? <= self.noise)
    }

    /// The places among `places` where the profile crosses the plane, if `places`, in the
    /// profile's order, are all its contacts with the plane between `start` and `end`, with a true
    /// touch or an exactly flat span among them; `None` if that is not shown. Between two
    /// neighbours the profile must stay on one side or exactly on the plane. On the same side
    /// before and after a place, it must truly touch the plane there ([`Self::touches`]). Then no
    /// contact is missing. A side that misses a touch by a few nanometres has none, or two crossings close
    /// together, and is left to the general intersector.
    fn crossings(
        &self,
        k: &Kernel,
        start: f64,
        end: f64,
        places: &[f64],
    ) -> Result<Option<Vec<f64>>> {
        self.crossings_after_touch(k, start, end, places, false)
    }

    /// Whether a clamped endpoint is a true touch: its height is evaluation noise
    /// and its first derivative vanishes. The scalar contact construction reads
    /// this event; the usual extrusion construction keeps its original decisions.
    fn endpoint_touch(&self, k: &Kernel, start: f64, end: f64, places: &[f64]) -> Result<bool> {
        for &t in places {
            if t == start || t == end {
                let read = self.height.evaluate(k, t, 1, false, false)?;
                if self.gap(k, t)? <= self.noise && read.get(1).is_some_and(|d| d.x == 0.0) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The crossing walk, starting with the touch event already found, if any.
    fn crossings_after_touch(
        &self,
        k: &Kernel,
        start: f64,
        end: f64,
        places: &[f64],
        mut touched: bool,
    ) -> Result<Option<Vec<f64>>> {
        let mut crossed = Vec::new();
        let mut from = start;
        let mut before: Option<bool> = None;
        let flat = self.flat_spans(start, end);
        let is_flat = |a: f64, b: f64| {
            let mut covered = a;
            for span in &flat {
                if span.min() <= covered && span.max() > covered {
                    covered = span.max();
                }
            }
            covered >= b
        };
        for (i, &t) in places.iter().enumerate() {
            let to = places.get(i + 1).copied().unwrap_or(end);
            // (a place at the very end of the profile has one side only)
            if t > from {
                before = self.side_between(k, from, t)?;
                if before.is_none() {
                    if !is_flat(from, t) {
                        return Ok(None);
                    }
                    touched = true;
                }
            }
            if to > t {
                let after = self.side_between(k, t, to)?;
                if after.is_none() {
                    if !is_flat(t, to) {
                        return Ok(None);
                    }
                    touched = true;
                } else if before == after {
                    if !self.touches(k, t, from, to)? {
                        return Ok(None);
                    }
                    touched = true;
                } else if before.is_some() {
                    crossed.push(t);
                }
            }
            from = t;
        }
        Ok(touched.then_some(crossed))
    }
}

/// The most Newton steps to a turning point ([`HeightProfile::touches`]): at a contact of
/// fourth order each step takes a third off the distance, so these take it below 1e-11 of itself.
const TOUCH_STEPS: usize = 64;

/// Which rulings of a section to keep: one for each place the profile meets the plane.
///
/// Where the profile lies almost flat on the plane, the solver stops at several parameters
/// of one contact (a quartic touch gave five). Neighbouring tangent solutions are two places
/// only when the profile leaves the plane between them. Otherwise the contact goes on from
/// one to the other, and the solution nearer to the plane stands for both. A touch and a
/// crossing further on always have such a departure between them: the height is zero at both
/// and is not zero between.
fn separate_places(
    k: &Kernel,
    profile: &HeightProfile,
    places: &[f64],
    types: &[TsectCurveType],
) -> Result<Vec<usize>> {
    let mut kept: Vec<usize> = Vec::new();
    // the last kept solution, when it is tangent: its parameter and distance
    let mut last: Option<(f64, f64)> = None;
    for (i, (&t, &kind)) in places.iter().zip(types).enumerate() {
        if kind != TsectCurveType::Tangent {
            last = None;
            kept.push(i);
            continue;
        }
        let here = (t, profile.gap(k, t)?);
        if let Some(before) = last {
            if !profile.leaves_between(k, before, here)? {
                if here.1 < before.1 {
                    kept.pop();
                    kept.push(i);
                    last = Some(here);
                }
                continue;
            }
        }
        kept.push(i);
        last = Some(here);
    }
    Ok(kept)
}

/// Adds to `found`, the section the general intersector gave a spline wall and a plane, the
/// crossings of the two that it lost ([`rulings`]).
///
/// A plane within a few degrees of the wall is where the general march is weak: a profile
/// that touches the plane and crosses it a little further on gave the touch alone (#38047).
/// With no coincident strip, use the complete scalar section, discarding false
/// contacts. True endpoint and tangent rulings belong to that section too. With
/// a strip, each line found belongs to the ruling nearest to it, and a crossing
/// with none is lost. A nearest line counts only within the requested intersection
/// tolerance: a distant strip boundary does not account for an isolated crossing.
///
/// A crossing close behind its touch makes a strip far thinner than the tolerance, which a boolean
/// may put on the wrong side, and whose edges a later offset cannot move. So an added crossing is
/// noted with where the wall is farthest from the plane between two contacts
/// ([`AddedCrossings`](crate::kernel::AddedCrossings)). The section is independent
/// of how a caller checks its resulting body.
pub(crate) fn add_lost_crossings(
    k: &Kernel,
    spline: &BSplineSurface,
    domain: &Extent2d,
    plane: &Plane,
    plane_domain: &Extent2d,
    approx_tol_3d: Option<f64>,
    found: &mut SurfaceIntersection,
) -> Result<()> {
    let readings = k.contact_readings();
    if !readings.adds_crossings() {
        return Ok(());
    }
    let Some(Rulings {
        section,
        crossing,
        dips,
        coincident_spans,
    }) = rulings(k, spline, domain, plane, plane_domain, approx_tol_3d)?
    else {
        return Ok(());
    };
    // The section can be complete while its imprint is not: a cap cut may have
    // been mistaken for a shared boundary. Keep the existing result-side checks
    // informed even when no ruling is added (#40553).
    readings.crossings().note_withheld(&dips);
    // For a translated profile swept parallel to the plane, every isolated
    // contact gives exactly one ruling. Appending its missing crossings is not
    // enough if the march also left a false contact or patch. Use the complete
    // scalar section, including endpoint contacts, on the first construction.
    // An actual flat strip still needs the general patch's boundary curves.
    if coincident_spans.is_empty() {
        readings.crossings().note_wall();
        readings.crossings().note_dips(&dips);
        *found = section;
        return Ok(());
    }
    // each ruling by a point of it and its unit direction
    let mut lines = Vec::new();
    for curve in &section.curves_3d {
        let ends = curve.natural_interval();
        let from = curve.evaluate_point(k, ends.min())?;
        let Some((_, along)) = (curve.evaluate_point(k, ends.max())? - from).length_and_unit()
        else {
            return Ok(());
        };
        lines.push((from, along));
    }
    let mut lost = crossing;
    for (curve, kind) in found.curves_3d.iter().zip(&found.curve_types) {
        if *kind == TsectCurveType::Touching {
            continue; // a point is no line
        }
        let ends = curve.natural_interval();
        let middle = curve.evaluate_point(k, 0.5 * (ends.min() + ends.max()))?;
        let nearest = lines
            .iter()
            .map(|(from, along)| (middle - *from).cross(*along).length())
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1));
        // A line elsewhere in the section does not account for this ruling.
        // In particular a flat strip's boundary can be the nearest line to a
        // missing crossing several millimetres away.
        let tolerance = approx_tol_3d.unwrap_or(k.tolerances.approx_tol_3d);
        if let Some(own) = nearest
            .filter(|&(_, distance)| distance <= tolerance)
            .and_then(|(i, _)| lost.get_mut(i))
        {
            *own = false;
        }
    }
    let count = found.curves_3d.len();
    found.surface1_uv_curves.resize(count, None);
    found.surface2_uv_curves.resize(count, None);
    let rulings = section
        .curves_3d
        .into_iter()
        .zip(section.curve_types)
        .zip(section.deviations);
    for (((curve, kind), deviation), lost) in rulings.zip(lost) {
        if lost {
            readings.crossings().note_wall();
            readings.crossings().note_dips(&dips);
            found.curves_3d.push(curve);
            found.curve_types.push(kind);
            found.deviations.push(deviation);
            found.surface1_uv_curves.push(None);
            found.surface2_uv_curves.push(None);
        }
    }
    Ok(())
}

/// A wall's plane section ([`rulings`]).
struct Rulings {
    section: SurfaceIntersection,
    /// Which of its rulings are crossings.
    crossing: Vec<bool>,
    /// Where the wall is farthest from the plane between each two neighbouring contacts, on the
    /// stretch of the rulings that lies on both.
    dips: Vec<Dip>,
    /// Profile intervals identically on the plane; these need patch boundaries,
    /// rather than only isolated rulings.
    coincident_spans: Vec<Extent1d>,
}

/// Points at which a profile's height is read between two contacts ([`dips_between`]).
const DIP_READINGS: u32 = 16;

/// Where the profile `generator` with the `heights` is farthest from the plane between each two
/// neighbours of `ends`, moved by `along` onto the stretch of the rulings that is looked at. How
/// far is given in units of `tolerance`.
fn dips_between(
    k: &Kernel,
    generator: &Curve,
    (heights, plane): (&HeightProfile, &Plane),
    ends: &[f64],
    along: Point3,
    tolerance: f64,
) -> Result<Vec<Dip>> {
    let (origin, normal, _) = plane.is_planar();
    let mut dips = Vec::new();
    for pair in ends.windows(2) {
        let &[a, b] = pair else { continue };
        if a >= b {
            continue;
        }
        let (mut far, mut farthest) = (0.0_f64, a);
        for i in 1..DIP_READINGS {
            let t = a + (b - a) * (f64::from(i) / f64::from(DIP_READINGS));
            let gap = heights.gap(k, t)?;
            if gap > far {
                (far, farthest) = (gap, t);
            }
        }
        let at = generator.evaluate_point(k, farthest)? + along;
        let middle = at - 0.5 * normal.dot(at - origin) * normal;
        dips.push(Dip {
            at: [at.x, at.y, at.z],
            middle: [middle.x, middle.y, middle.z],
            tolerances: far / tolerance,
        });
    }
    Ok(dips)
}

/// The plane section of a spline wall kept as its net. Read the scalar Bernstein
/// contacts first, including endpoint touches and crossings after flat strips.
/// If that parameterization cannot be established, retain the general extrusion
/// construction. Both give isolated rulings and exact side witnesses.
fn rulings(
    k: &Kernel,
    spline: &BSplineSurface,
    domain: &Extent2d,
    plane: &Plane,
    plane_domain: &Extent2d,
    approx_tol_3d: Option<f64>,
) -> Result<Option<Rulings>> {
    match rulings_from_contacts(k, spline, domain, plane, plane_domain, approx_tol_3d) {
        Ok(Some(section)) => return Ok(Some(section)),
        Err(e) if e.is_cancelled() || matches!(e, SolidError::PreparationRequired { .. }) => {
            return Err(e);
        }
        Ok(None) | Err(_) => {}
    }
    let Some(net) = swept(spline) else {
        return Ok(None);
    };
    let (Some(&start), Some(&end), Some(first)) = (
        net.profile_knots.first(),
        net.profile_knots.last(),
        net.profile.first(),
    ) else {
        return Ok(None);
    };
    let origin = Point3::new(first.x, first.y, first.z);
    let (profile, ruling) = if net.along_u {
        (domain.v_interval(), domain.u_interval())
    } else {
        (domain.u_interval(), domain.v_interval())
    };
    // the extrusion runs from 0 to 1 over the net's two rows
    let (low, high) = net.rows_at;
    let v0 = (ruling.min() - low) / (high - low);
    let v1 = (ruling.max() - low) / (high - low);
    if !(v0 >= 0.0 && v1 <= 1.0 && profile.min() >= start && profile.max() <= end) {
        return Ok(None);
    }
    let Some(heights) = HeightProfile::new(&net, plane)? else {
        return Ok(None);
    };
    let knots = net.profile_knots.to_vec();
    let generator = Curve::from(BSplineCurve::from_nurb(
        NurbCurve::new(net.profile, net.degree, knots)?,
        3,
        false,
    ));
    let mut extrusion = SurfOfExtrusion::new(
        k,
        generator.clone(),
        origin,
        net.by,
        Extent2d::from_bounds(start, 0.0, end, 1.0),
        false,
    )?;
    // a profile swept within its own plane has no rulings to solve for
    if matches!(
        extrusion.orientation(),
        CurveOrientType::Linear | CurveOrientType::Coplanar
    ) {
        return Ok(None);
    }
    extrusion.make_nurb(k)?;
    let this = Surface::from(extrusion.clone_exact());
    let mut places = Vec::new();
    let solved = extrusion.intersect_with_plane_on(
        k,
        &this,
        &Extent2d::from_bounds(profile.min(), v0, profile.max(), v1),
        plane,
        PlaneOwner::NoFace,
        plane_domain,
        approx_tol_3d,
        &mut places,
    );
    // this only adds to a section the general intersector has: refused, there is nothing to add
    // (a side that lies on the plane to fourth order asks for the plane's face, which it has not)
    let section = match solved {
        Ok(section) => section,
        Err(e) if e.is_cancelled() || matches!(e, SolidError::PreparationRequired { .. }) => {
            return Err(e);
        }
        Err(_) => return Ok(None),
    };
    let tangent = section.curve_types.contains(&TsectCurveType::Tangent);
    let patch = section
        .curve_types
        .contains(&TsectCurveType::RegionBoundary);
    // Point rulings precede the coincident patch's boundary curves, which have
    // no single generator parameter. Keep the former for crossing recovery.
    if section.needs_more_intersections
        || (!patch && !tangent)
        || places.len() > section.curves_3d.len()
        || section
            .curve_types
            .iter()
            .take(places.len())
            .any(|kind| *kind == TsectCurveType::RegionBoundary)
    {
        return Ok(None);
    }
    let kept = separate_places(k, &heights, &places, &section.curve_types)?;
    let mut contacts: Vec<f64> = kept
        .iter()
        .filter_map(|&i| places.get(i))
        .copied()
        .collect();
    for span in heights.flat_spans(profile.min(), profile.max()) {
        contacts.push(span.min());
        contacts.push(span.max());
    }
    contacts.sort_by(f64::total_cmp);
    contacts.dedup();
    let Some(crossed) = heights.crossings(k, profile.min(), profile.max(), &contacts)? else {
        return Ok(None);
    };
    let crossing: Vec<bool> = kept
        .iter()
        .filter_map(|&i| places.get(i))
        .map(|t| crossed.contains(t))
        .collect();
    // from the profile to the middle of a crossing's ruling, which ends where the two faces do
    let Some((ruling, &place)) = kept
        .iter()
        .filter_map(|&i| section.curves_3d.get(i).zip(places.get(i)))
        .find(|(_, t)| crossed.contains(t))
    else {
        return Ok(None);
    };
    let whole = ruling.natural_interval();
    let middle = ruling.evaluate_point(k, 0.5 * (whole.min() + whole.max()))?;
    let along = middle - generator.evaluate_point(k, place)?;
    let mut ends = vec![profile.min()];
    ends.extend(contacts);
    ends.push(profile.max());
    let tolerance = approx_tol_3d.unwrap_or(EFF_ZERO_SQRT).max(EFF_ZERO_SQRT);
    let dips = dips_between(k, &generator, (&heights, plane), &ends, along, tolerance)?;
    let curves = section
        .curves_3d
        .into_iter()
        .zip(section.curve_types)
        .zip(section.deviations);
    let mut result = SurfaceIntersection::default();
    for (i, ((curve, kind), deviation)) in curves.enumerate() {
        if kept.contains(&i) {
            result.curves_3d.push(curve);
            result.curve_types.push(kind);
            result.deviations.push(deviation);
            result.surface1_uv_curves.push(None);
            result.surface2_uv_curves.push(None);
        }
    }
    Ok(Some(Rulings {
        section: result,
        crossing,
        dips,
        coincident_spans: heights.flat_spans(profile.min(), profile.max()),
    }))
}

/// Isolated rulings from the scalar Bernstein contacts, on every construction.
fn rulings_from_contacts(
    k: &Kernel,
    spline: &BSplineSurface,
    domain: &Extent2d,
    plane: &Plane,
    plane_domain: &Extent2d,
    approx_tol_3d: Option<f64>,
) -> Result<Option<Rulings>> {
    let Some(net) = swept(spline) else {
        return Ok(None);
    };
    let Some(normal_shift) = exact::dot(net.by, plane.position().z_axis()) else {
        return Ok(None);
    };
    if !exact::is_zero(&normal_shift) {
        return Ok(None);
    }
    let (Some(&start), Some(&end)) = (net.profile_knots.first(), net.profile_knots.last()) else {
        return Ok(None);
    };
    let (profile, ruling) = if net.along_u {
        (domain.v_interval(), domain.u_interval())
    } else {
        (domain.u_interval(), domain.v_interval())
    };
    // the extrusion runs from 0 to 1 over the net's two rows
    let (low, high) = net.rows_at;
    let v0 = (ruling.min() - low) / (high - low);
    let v1 = (ruling.max() - low) / (high - low);
    if !(v0 >= 0.0 && v1 <= 1.0 && profile.min() >= start && profile.max() <= end) {
        return Ok(None);
    }
    let Some(heights) = HeightProfile::new(&net, plane)? else {
        return Ok(None);
    };
    let knots = net.profile_knots.to_vec();
    let generator = Curve::from(BSplineCurve::from_nurb(
        NurbCurve::new(net.profile, net.degree, knots)?,
        3,
        false,
    ));
    // Read the same scalar Bernstein roots used by curve/plane intersections.
    // A coincident strip is a range of profile parameters, not a reason to ask
    // the extrusion patch builder for isolated rulings. In particular its
    // departure certificate may decline at a high-order flat-strip endpoint.
    let CurveKind::BSpline(height) = heights.height.kind() else {
        return Ok(None);
    };
    let Some(nurb) = height.gw_nurb() else {
        return Ok(None);
    };
    let Some(places) = meetings(nurb, &profile, Point3::ZERO, Point3::X) else {
        return Ok(None);
    };
    let kinds = vec![TsectCurveType::Tangent; places.len()];
    let kept = separate_places(k, &heights, &places, &kinds)?;
    let mut contacts: Vec<f64> = kept
        .iter()
        .filter_map(|&i| places.get(i))
        .copied()
        .collect();
    let coincident_spans = heights.flat_spans(profile.min(), profile.max());
    for span in &coincident_spans {
        contacts.push(span.min());
        contacts.push(span.max());
    }
    contacts.sort_by(f64::total_cmp);
    contacts.dedup();
    let touched = heights.endpoint_touch(k, profile.min(), profile.max(), &contacts)?;
    let Some(crossed) =
        heights.crossings_after_touch(k, profile.min(), profile.max(), &contacts, touched)?
    else {
        return Ok(None);
    };
    let mut ends = vec![profile.min()];
    ends.extend(&contacts);
    ends.push(profile.max());
    let tolerance = approx_tol_3d.unwrap_or(EFF_ZERO_SQRT).max(EFF_ZERO_SQRT);
    let mut result = SurfaceIntersection::default();
    let mut crossing = Vec::new();
    let mut along = None;
    // With no coincident span these are ALL the contacts of the surfaces, not
    // merely the crossings missing from the march. Preserve the true tangent
    // and endpoint rulings too, so adjoining faces have the same fence.
    let places = if coincident_spans.is_empty() {
        &contacts
    } else {
        &crossed
    };
    for &place in places {
        let at = generator.evaluate_point(k, place)?;
        let (from, to) = (at + v0 * net.by, at + v1 * net.by);
        let line = Curve::from(BSplineCurve::from_nurb(
            NurbCurve::new(
                vec![
                    CPoint::new(from.x, from.y, from.z, NOW),
                    CPoint::new(to.x, to.y, to.z, NOW),
                ],
                1,
                vec![0.0, 0.0, 1.0, 1.0],
            )?,
            3,
            false,
        ));
        let clip = plane.clip_curve(k, plane_domain, &line, tolerance, ClipPurpose::Section)?;
        for curve in clip.curves {
            if curve.is_degenerate(k, EFF_ZERO, None)? {
                continue;
            }
            let Some(deviation) = plane.curve_deviation(&curve).filter(|&d| d <= tolerance) else {
                return Ok(None);
            };
            if along.is_none() {
                let middle = curve.evaluate_point(k, curve.natural_interval().mid())?;
                along = Some(middle - at);
            }
            result.curves_3d.push(curve);
            // A contact at a trimmed profile end has only one side in the
            // crossing walk. Its normals are nevertheless transverse when the
            // height derivative is nonzero (e.g. a plate ending on the plane).
            let at_end = place == profile.min() || place == profile.max();
            let crosses = crossed.contains(&place)
                || (at_end
                    && heights
                        .height
                        .evaluate(k, place, 1, false, false)?
                        .get(1)
                        .is_some_and(|d| d.x != 0.0));
            result.curve_types.push(if crosses {
                TsectCurveType::Crossing
            } else {
                TsectCurveType::Tangent
            });
            result.deviations.push(deviation);
            result.surface1_uv_curves.push(None);
            result.surface2_uv_curves.push(None);
            crossing.push(crosses);
        }
    }
    // Keep witnesses on the clipped stretch shared by the two surface domains,
    // as in the original section construction, not halfway along an uncut sweep.
    let Some(along) = along else {
        return Ok(None);
    };
    let dips = dips_between(k, &generator, (&heights, plane), &ends, along, tolerance)?;
    Ok(Some(Rulings {
        section: result,
        crossing,
        dips,
        coincident_spans,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::vector3d::Vec3;

    /// The quintic profile of plate 1072 has an exactly flat first span: its
    /// first six ordinates are zero. After that span, its negative and positive
    /// control groups give one transverse zero, in (6, 7). The section must
    /// include its ruling on the first construction, not just the flat strip's
    /// boundary. Reflection changes neither its existence nor its multiplicity.
    /// The wholly flat neighbour has no isolated crossing to append.
    #[test]
    fn first_section_keeps_the_crossing_after_a_flat_span() {
        let ordinates = [
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -0.018_703_230_173_583_843,
            0.0,
            -0.000_212_949_870_364_377_02,
            0.000_475_260_039_373_495_4,
            0.0,
            0.0,
        ];
        for sign in [-1.0, 1.0] {
            for ys in [ordinates, [0.0; 12]] {
                let rows = [0.0, 2.0]
                    .into_iter()
                    .map(|z| {
                        (0_u32..)
                            .zip(ys)
                            .map(|(i, y)| CPoint::new(sign * f64::from(i), y, z, NOW))
                            .collect()
                    })
                    .collect();
                let spline = BSplineSurface::from_nurb(
                    crate::nurbs::srf_basic::Surface::new(
                        rows,
                        1,
                        5,
                        vec![0.0, 0.0, 1.0, 1.0],
                        vec![
                            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0,
                            6.0, 7.0, 7.0, 7.0, 7.0, 7.0, 7.0,
                        ],
                    )
                    .unwrap(),
                    false,
                );
                let k = Kernel::default();
                let mut found = SurfaceIntersection::default();
                add_lost_crossings(
                    &k,
                    &spline,
                    &Extent2d::from_bounds(0.0, 0.0, 1.0, 7.0),
                    &Plane::from_normal(Point3::ZERO, Vec3::Y),
                    &Extent2d::from_bounds(-20.0, -20.0, 20.0, 20.0),
                    Some(1e-6),
                    &mut found,
                )
                .unwrap();
                if ys == [0.0; 12] {
                    assert!(found.curves_3d.is_empty());
                } else {
                    assert_eq!(found.curve_types, [TsectCurveType::Crossing]);
                    let curve = &found.curves_3d[0];
                    let p = curve
                        .evaluate_point(&k, curve.natural_interval().mid())
                        .unwrap();
                    assert!(p.x.abs() > 8.0 && p.x.abs() < 9.0);
                    assert!(p.y.abs() < 1e-12 && (p.z - 1.0).abs() < 1e-12);
                }
            }
        }
    }

    /// `h(t) = t^2 (t - 1/2)` meets y = 0 only at 0 and 1/2.
    /// Swept along z, its section is the two vertical rulings at those x
    /// coordinates. The tangent line at x = 1/4 supplied by a march is false:
    /// `h(1/4) = -1/64`. Adding only the missing crossing left that false
    /// tangent behind and omitted the true endpoint ruling. The same decision
    /// applies with either sign of h. A correct neighbouring section stays put.
    #[test]
    fn a_complete_scalar_section_replaces_false_marched_contacts() {
        for sign in [-1.0, 1.0] {
            let rows = [0.0, 2.0]
                .into_iter()
                .map(|z| {
                    (0_u32..)
                        .zip([0.0, 0.0, -1.0 / 6.0, 0.5])
                        .map(|(i, y)| CPoint::new(f64::from(i) / 3.0, sign * y, z, NOW))
                        .collect()
                })
                .collect();
            let spline = BSplineSurface::from_nurb(
                crate::nurbs::srf_basic::Surface::new(
                    rows,
                    1,
                    3,
                    vec![0.0, 0.0, 1.0, 1.0],
                    vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
                )
                .unwrap(),
                false,
            );
            let k = Kernel::default();
            let line = Curve::from(BSplineCurve::from_nurb(
                NurbCurve::new(
                    vec![
                        CPoint::new(0.25, 0.0, 0.0, NOW),
                        CPoint::new(0.25, 0.0, 2.0, NOW),
                    ],
                    1,
                    vec![0.0, 0.0, 1.0, 1.0],
                )
                .unwrap(),
                3,
                false,
            ));
            let mut found = SurfaceIntersection {
                curves_3d: vec![line],
                curve_types: vec![TsectCurveType::Tangent],
                deviations: vec![0.0],
                surface1_uv_curves: vec![None],
                surface2_uv_curves: vec![None],
            };
            let plane = Plane::from_normal(Point3::ZERO, Vec3::Y);
            let domain = Extent2d::from_bounds(0.0, 0.0, 1.0, 1.0);
            let plane_domain = Extent2d::from_bounds(-3.0, -3.0, 3.0, 3.0);
            // The second pass starts from the correct neighbour produced by the
            // first. Neither appends duplicates or loses the endpoint contact.
            for _ in 0..2 {
                add_lost_crossings(
                    &k,
                    &spline,
                    &domain,
                    &plane,
                    &plane_domain,
                    Some(1e-6),
                    &mut found,
                )
                .unwrap();
                assert_eq!(
                    found.curve_types,
                    [TsectCurveType::Tangent, TsectCurveType::Crossing]
                );
                assert_eq!(found.curves_3d.len(), 2);
                for (curve, x) in found.curves_3d.iter().zip([0.0, 0.5]) {
                    let interval = curve.natural_interval();
                    for t in [interval.min(), interval.max()] {
                        let p = curve.evaluate_point(&k, t).unwrap();
                        assert!((p.x - x).abs() < 1e-12 && p.y.abs() < 1e-12);
                    }
                }
            }
            // Trimming at 1/2 leaves the same ruling, with h'(1/2) = 1/4.
            // It is transverse, even though the walk has no following side.
            add_lost_crossings(
                &k,
                &spline,
                &Extent2d::from_bounds(0.0, 0.0, 1.0, 0.5),
                &plane,
                &plane_domain,
                Some(1e-6),
                &mut found,
            )
            .unwrap();
            assert_eq!(
                found.curve_types,
                [TsectCurveType::Tangent, TsectCurveType::Crossing]
            );
        }
    }

    /// `h(t) = t^2 (t - 1/2)` has Bernstein controls
    /// `[0, 0, -1/6, 1/2]`: a true endpoint touch at 0 and a crossing
    /// at 1/2. Reversing the controls moves the touch to 1; negating them
    /// exchanges the sides. None changes which interior contact crosses.
    /// Before the fix every variant returned `None` (no interior touch).
    #[test]
    fn endpoint_touches_do_not_hide_the_interior_crossing() {
        let side = [0.0, 0.0, -1.0 / 6.0, 0.5];
        for (heights, contacts) in [
            (side, [0.0, 0.5]),
            ([0.5, -1.0 / 6.0, 0.0, 0.0], [0.5, 1.0]),
        ] {
            for sign in [-1.0, 1.0] {
                let profile = over_the_plane(&heights.map(|h| sign * h));
                let k = Kernel::default();
                let touched = profile.endpoint_touch(&k, 0.0, 1.0, &contacts).unwrap();
                assert!(touched);
                assert_eq!(
                    profile
                        .crossings_after_touch(&k, 0.0, 1.0, &contacts, touched)
                        .unwrap(),
                    Some(vec![0.5])
                );
            }
        }
    }

    /// The degree-five profile of #40553/1072 is flat on [0, 1]. Its
    /// nonzero controls have one sign change; it is negative at 6 and
    /// positive immediately before 7, so exactly one isolated interior
    /// crossing lies in (6, 7). Sweeping along z gives one crossing ruling
    /// from z = 0 to 2, independently of the coincident strip's boundary.
    /// The old recovery returned `None` when the patch builder declined.
    #[test]
    fn a_flat_strip_keeps_the_isolated_ruling_after_it() {
        let heights = [
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -0.018_703_230_173_583_843,
            0.0,
            -0.000_212_949_870_364_377_02,
            0.000_475_260_039_373_495_4,
            0.0,
            0.0,
        ];
        let rows = [0.0, 2.0]
            .into_iter()
            .map(|z| {
                (0_u32..)
                    .zip(heights)
                    .map(|(i, y)| CPoint::new(f64::from(i), y, z, NOW))
                    .collect()
            })
            .collect();
        let surface = BSplineSurface::from_nurb(
            crate::nurbs::srf_basic::Surface::new(
                rows,
                1,
                5,
                vec![0.0, 0.0, 1.0, 1.0],
                vec![
                    0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 7.0, 7.0, 7.0,
                    7.0, 7.0,
                ],
            )
            .unwrap(),
            false,
        );
        let mut k = Kernel::default();
        k.set_contact_readings(crate::kernel::ContactReadings::default().with_crossings(
            &crate::kernel::AddedCrossings::with_touches(),
        ));
        let plane = Plane::from_normal(Point3::ZERO, Vec3::Y);
        let found = rulings(
            &k,
            &surface,
            &Extent2d::from_bounds(0.0, 0.0, 1.0, 7.0),
            &plane,
            &Extent2d::from_bounds(-20.0, -20.0, 20.0, 20.0),
            Some(1e-6),
        )
        .unwrap()
        .unwrap();
        assert_eq!(found.crossing, [true]);
        assert_eq!(found.section.curves_3d.len(), 1);
        let line = &found.section.curves_3d[0];
        let interval = line.natural_interval();
        let start = line.evaluate_point(&k, interval.min()).unwrap();
        let end = line.evaluate_point(&k, interval.max()).unwrap();
        assert!(start.y.abs() < 1e-12 && end.y.abs() < 1e-12);
        assert!((start.z.min(end.z)).abs() < 1e-12);
        assert!((start.z.max(end.z) - 2.0).abs() < 1e-12);
    }

    /// The piecewise linear height is zero on [0, 1], falls to -1 at 2 and
    /// rises to 1 at 3. Its only isolated crossing is therefore at 2.5.
    /// A flat neighbour has no isolated crossing; a small nonzero first height
    /// is not a flat strip, even when below a model tolerance.
    #[test]
    fn a_flat_strip_does_not_hide_the_crossing_after_it() {
        let k = Kernel::default();
        let profile = |offset: f64| HeightProfile {
            height: Curve::from(BSplineCurve::from_nurb(
                NurbCurve::new(
                    [offset, offset, -1.0, 1.0]
                        .map(|h| CPoint::new(h, 0.0, 0.0, NOW))
                        .to_vec(),
                    1,
                    vec![0.0, 0.0, 1.0, 2.0, 3.0, 3.0],
                )
                .unwrap(),
                3,
                false,
            )),
            degree: 1,
            knots: vec![0.0, 0.0, 1.0, 2.0, 3.0, 3.0],
            noise: 1e-14,
        };
        assert_eq!(
            profile(0.0)
                .crossings(&k, 0.0, 3.0, &[0.0, 1.0, 2.5])
                .unwrap(),
            Some(vec![2.5])
        );
        assert!(profile(-1e-16).flat_spans(0.0, 3.0).is_empty());
        assert_eq!(
            over_the_plane(&[0.0, 0.0])
                .crossings(&k, 0.0, 1.0, &[0.0, 1.0])
                .unwrap(),
            Some(Vec::new())
        );
    }

    /// The height profile over the plane z = 0 of one Bezier span with the control `heights`.
    fn over_the_plane(heights: &[f64]) -> HeightProfile {
        let degree = heights.len() - 1;
        let knots = [vec![0.0; degree + 1], vec![1.0; degree + 1]].concat();
        let net = Swept {
            along_u: false,
            degree,
            profile_knots: &knots,
            rows_at: (0.0, 1.0),
            profile: heights
                .iter()
                .enumerate()
                .map(|(i, &h)| CPoint::new(i as f64 / degree as f64, 0.0, h, NOW))
                .collect(),
            by: Point3::new(0.0, 1.0, 0.0),
        };
        let plane = Plane::from_normal(Point3::new(0.0, 0.0, 0.0), Vec3::Z);
        HeightProfile::new(&net, &plane).unwrap().unwrap()
    }

    /// The places kept of tangent solutions at `places`, for the profile of `heights`.
    fn kept(heights: &[f64], places: &[f64]) -> Vec<usize> {
        let profile = over_the_plane(heights);
        let types = vec![TsectCurveType::Tangent; places.len()];
        separate_places(&Kernel::default(), &profile, places, &types).unwrap()
    }

    /// The distance `|t - 1/2|^4` is convex, so between two solutions it is never above the
    /// larger of theirs: five solutions round 1/2 are one contact, and the one at 1/2 (height
    /// 0) stands for it. The same holds for `(t - 1/2)^5`, which crosses the plane there once.
    #[test]
    fn solutions_along_one_flat_contact_are_one_place() {
        let places = [0.48, 0.49, 0.5, 0.51, 0.52];
        let quartic = [1.0, -1.0, 1.0, -1.0, 1.0].map(|c| c / 16.0);
        assert_eq!(kept(&quartic, &places), [2]);
        let quintic = [-1.0, 1.0, -1.0, 1.0, -1.0, 1.0].map(|c| c / 32.0);
        assert_eq!(kept(&quintic, &places), [2]);
    }

    /// #38047's side. Its height's derivative is zero at t = 0.5162652 (height under 1e-16, the
    /// touch) and t = 0.5244860 (height 4.378e-7), and it falls through zero at t = 0.5286000,
    /// where the plate's side crosses the flat. All of that is within 1e-6 of the plane. The
    /// touch and the crossing stay two places, and a solution at the top between them is none.
    #[test]
    fn a_touch_and_the_crossing_past_it_stay_two_places() {
        let side = [
            0.222_057_139_112_311_42,
            -0.204_720_421_558_179_3,
            0.188_686_859_951_301_2,
            -0.173_861_061_390_861_08,
        ];
        let (touch, top, crossing) = (0.516_265_2, 0.524_486, 0.528_6);
        assert_eq!(kept(&side, &[touch, crossing]), [0, 1]);
        assert_eq!(kept(&side, &[touch, top, crossing]), [0, 2]);
        // both are all the contacts, and the touch alone is not: the crossing is missing
        assert!(holds(&side, &[touch, crossing]));
        assert!(!holds(&side, &[touch]));
        // and only the crossing is one
        let crossed = over_the_plane(&side)
            .crossings(&Kernel::default(), 0.0, 1.0, &[touch, crossing])
            .unwrap();
        assert_eq!(crossed, Some(vec![crossing]));
    }

    /// Whether `places` are all the contacts of the profile of `heights`, a true touch among them.
    fn holds(heights: &[f64], places: &[f64]) -> bool {
        let profile = over_the_plane(heights);
        profile
            .crossings(&Kernel::default(), 0.0, 1.0, places)
            .unwrap()
            .is_some()
    }

    /// `(t - 1/2)^2` touches the plane at 1/2, found from 0.4999 too. Raised or lowered by 4e-9 it
    /// misses the plane, or crosses it at `1/2 -+ sqrt(4e-9)`: neither is a touch, whether the
    /// solver gives one place for the two crossings or both.
    #[test]
    fn a_near_miss_is_no_touch() {
        let square = [0.25, -0.25, 0.25];
        assert!(holds(&square, &[0.5]));
        assert!(holds(&square, &[0.4999]));
        assert!(!holds(&square.map(|h| h + 4e-9), &[0.5]));
        let lowered = square.map(|h| h - 4e-9);
        let apart = 4e-9_f64.sqrt();
        assert!(!holds(&lowered, &[0.5]));
        assert!(!holds(&lowered, &[0.5 - apart, 0.5 + apart]));
    }

    /// A plate's side that dips through the plane twice close together, at 0.129579 and
    /// 0.130094, and again at 0.571944: between the first two it stands 1.09e-8 off the plane.
    /// One place for the first two, and the last, are not all the contacts.
    #[test]
    fn two_crossings_close_together_are_no_touch() {
        let side = [
            -0.003_574_078_158_874_046_4,
            0.016_860_693_794_891_597,
            -0.065_463_873_320_128_24,
            0.120_149_564_241_417_3,
        ];
        assert!(!holds(&side, &[0.129_84, 0.571_944]));
    }

    /// `t (t - 1/2) (t - 1)` meets the plane at 0, 1/2, and 1, and is farthest from it, by
    /// `sqrt(3) / 36`, at `1/2 -+ sqrt(3) / 6`. Read at 16 steps between two contacts, the farthest
    /// is within half a step of there, on the ruling's stretch the profile is moved to.
    #[test]
    fn the_dips_are_where_the_side_is_farthest_from_the_plane() {
        let heights = [0.0, 1.0 / 6.0, -1.0 / 6.0, 0.0];
        let profile = over_the_plane(&heights);
        let line = Curve::from(BSplineCurve::from_nurb(
            NurbCurve::new(
                vec![
                    CPoint::new(0.0, 0.0, 0.0, NOW),
                    CPoint::new(1.0, 0.0, 0.0, NOW),
                ],
                1,
                vec![0.0, 0.0, 1.0, 1.0],
            )
            .unwrap(),
            3,
            false,
        ));
        let along = Point3::new(0.0, 7.0, 0.0);
        // the line is 2 over this plane, so halfway to it is at -1
        let under = Plane::from_normal(Point3::new(0.0, 0.0, -2.0), Vec3::Z);
        let dips = dips_between(
            &Kernel::default(),
            &line,
            (&profile, &under),
            &[0.0, 0.5, 1.0],
            along,
            1e-6,
        )
        .unwrap();
        let far = 3.0_f64.sqrt();
        for (dip, at) in dips.iter().zip([0.5 - far / 6.0, 0.5 + far / 6.0]) {
            assert!((dip.at[0] - at).abs() <= 1.0 / 64.0, "{dip:?} against {at}");
            assert_eq!(dip.at[1], 7.0);
            assert_eq!(dip.middle, [dip.at[0], 7.0, -1.0]);
            assert!((dip.tolerances * 1e-6 - far / 36.0).abs() < 2e-3, "{dip:?}");
        }
        assert_eq!(dips.len(), 2);
    }
}
