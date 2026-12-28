//! The arcs a domain side cuts a thin crossing loop into (solidcraft#38841).
//!
//! Not upstream. Two surfaces a hair from touching along a whole curve cross in a loop round a
//! long thin sliver: a ring in a ball that touches it all round, but for the ball's centre a
//! hair off the ring's axis. The ring's seam is its outer equator, the curve they nearly touch
//! along, so it runs the length of the sliver and cuts the loop into an arc on each side of it.
//!
//! `FindInteriorCurves` traced such an arc and dropped it: it starts where the normals are
//! nearly parallel and does not close, which is how a trace looks that wanders in the band of a
//! contact. Nor is the trace a good arc. At the sliver's two tips the gap between the surfaces
//! is below the tolerance over a stretch many times longer than the sliver is wide, and the
//! trace runs on along the seam through it, so the two arcs do not end at the same points.
//!
//! Here a trace on probation is first proved to be a crossing: going out from a point of it
//! across the curve, the two sides come to lie clear of the other surface on opposite sides of
//! it ([`prove`]; along a contact both come to lie on one side). The arc is then found without
//! stepping along it, each point of it a root in one unknown between two points of opposite
//! sides. Its tips are the roots of the height of the side itself over the other surface, so the
//! arcs on the two sides of a seam end at the same points. Between two tips the root is sought on
//! rays from the middle between them, at even angles once the arc is scaled to a half circle. So
//! it is followed round a tip that bulges past the root on the side, as it does where the loop
//! lies a little more on one side of the seam than on the other (the ball's centre a hair along
//! the ring's axis too). An arc that leaves a domain is sought straight across from the side.
//!
//! Only for surfaces that are exact: fitted ones cross each other all along a contact, by what
//! their fits are off. A loop whose tips turn in less than twenty tolerances is left out, as before:
//! the B-spline check takes an edge that turns in under nine for a kink, and a span within the
//! tolerance of the tip can turn about half as wide as the tip does.
//!
//! A crossing can also end at a node at a domain corner, where both normals are parallel.
//! That is not a turning tip: two branches cross there. The branch entering both domains
//! comes from the null lines of the second fundamental forms' difference, not their zero
//! normal cross product. Its direction is oriented by the derivative of that cross product.

use core::cell::Cell;

use crate::curve::curve::p6::DropPointCaches;
use crate::curve::curve::Curve;
use crate::error::Result;
use crate::geom::extent2d::Extent2d;
use crate::geom::global_solver::SolverOperation;
use crate::geom::vector2d::Point2;
use crate::geom::vector3d::{Point3, Vec3};
use crate::intersect::surface_intersector::p1::{
    surface_evaluate_normal, surface_local_point_solve, IntersectionPointType, SrfIndex,
    SurfaceIntersector, TsectId, TsectPnt,
};
use crate::intersect::surface_intersector::p2::drop_crv_deriv;
use crate::intersect::surface_intersector::singular_splits::branch_lines;
use crate::intersect::surface_intersector::tangent_tracer::TangentTracer;
use crate::kernel::Kernel;
use crate::math::{det, min2, EFF_ZERO, PI};
use crate::surface::surface::p2::SurfaceKind;
use crate::surface::surface::Surface;

/// Steps along the side in search of the arc's ends.
const SIDE_STEPS: u32 = 64;
/// Spans the arc starts with.
const SPANS: u32 = 32;
/// Points at which a span that keeps failing its accuracy test gives the arc up.
const MOST_POINTS: usize = 4000;
/// Tolerances the two sides of a crossing part by at least. Two cones two tolerances apart cross
/// too, but at their rims no order of the faces round an edge can be told, and as one cone they join.
const CLEAR_TOLERANCES: f64 = 20.0;
/// Tolerances the tips of a loop turn in at least.
const TIP_TOLERANCES: f64 = 20.0;

/// A side of one surface's domain with a crossing beside it.
pub(super) struct Side<'a, 's> {
    si: &'a SurfaceIntersector<'s>,
    /// The surface whose domain it is a side of.
    on: SrfIndex,
    /// Whether the side runs along `u` (at a fixed `v`).
    along_u: bool,
    /// The parameter fixed along it.
    value: f64,
    /// The parameters of the crossing point found: along the side, and across from it.
    point: (f64, f64),
    /// The other surface's parameters under the point last asked for.
    foot: Cell<Point2>,
}

/// A point of the arc: its parameter along the side, and the point on both surfaces.
type ArcPoint = (f64, TsectPnt);

const fn other(s: SrfIndex) -> SrfIndex {
    match s {
        SrfIndex::First => SrfIndex::Second,
        SrfIndex::Second => SrfIndex::First,
    }
}

fn exact(s: &Surface) -> bool {
    matches!(
        s.kind(),
        SurfaceKind::Plane(_)
            | SurfaceKind::Cone(_)
            | SurfaceKind::Sphere(_)
            | SurfaceKind::Torus(_)
    )
}

/// The side with the deepest crossing beside it that a point of the curve just traced proves:
/// going out from the point on one surface, straight across towards the side and as far the
/// other way, the two points come to lie more than [`CLEAR_TOLERANCES`] off the other surface on
/// opposite sides of it, and stay on them all the way to the domain side. `None` where no point
/// tried shows it.
///
/// # Errors
///
/// Those of the evaluations and of the drops onto the other surface.
pub(super) fn prove<'a, 's>(
    k: &Kernel,
    si: &'a SurfaceIntersector<'s>,
) -> Result<Option<Side<'a, 's>>> {
    if si.doing_self_intersection
        || !exact(si.surface(SrfIndex::First))
        || !exact(si.surface(SrfIndex::Second))
    {
        return Ok(None);
    }
    let pnts = si.curve_points();
    let clear = CLEAR_TOLERANCES * si.this_approx_tol_3d;
    let (mut most, mut found) = (clear, None);
    for eighths in 1..8 {
        let Some(&id) = pnts.get(pnts.len() * eighths / 8) else {
            continue;
        };
        let point = si.point(id)?;
        for on in [SrfIndex::First, SrfIndex::Second] {
            let dom = si.domain(on);
            let uv = point.uv_pos(on);
            for (along_u, value) in [
                (false, dom.min().x),
                (false, dom.max().x),
                (true, dom.min().y),
                (true, dom.max().y),
            ] {
                let side = Side {
                    si,
                    on,
                    along_u,
                    value,
                    point: if along_u { (uv.x, uv.y) } else { (uv.y, uv.x) },
                    foot: Cell::new(point.uv_pos(other(on))),
                };
                if let Some(depth) = side.crossing_depth(k, clear)? {
                    if depth > most {
                        most = depth;
                        found = Some(side);
                    }
                }
            }
        }
    }
    Ok(found)
}

impl Side<'_, '_> {
    fn domain(&self) -> Extent2d {
        *self.si.domain(self.on)
    }

    /// The domain's interval along the side.
    fn along(&self) -> (f64, f64) {
        let (lo, hi) = (self.domain().min(), self.domain().max());
        if self.along_u {
            (lo.x, hi.x)
        } else {
            (lo.y, hi.y)
        }
    }

    fn uv(&self, w: f64, a: f64) -> Point2 {
        self.domain().clamp_point(if self.along_u {
            Point2::new(w, a)
        } else {
            Point2::new(a, w)
        })
    }

    fn position(&self, k: &Kernel, w: f64, a: f64) -> Result<Point3> {
        self.si.surface(self.on).evaluate_point(k, self.uv(w, a))
    }

    /// The point the crossing was found at.
    pub(super) fn found_at(&self, k: &Kernel) -> Result<Point3> {
        self.position(k, self.point.0, self.point.1)
    }

    /// How far the point at `w` along the side and `a` across lies along the other surface's
    /// normal, `None` where it has no foot inside the other surface's domain.
    fn height(&self, k: &Kernel, w: f64, a: f64) -> Result<Option<f64>> {
        let p = self.position(k, w, a)?;
        let (surface, dom) = (
            self.si.surface(other(self.on)),
            self.si.domain(other(self.on)),
        );
        let (found, [u, v]) = surface_local_point_solve(k, surface, dom, p, self.foot.get())?;
        if !found {
            return Ok(None);
        }
        let foot = Point2::new(u, v);
        let normal = surface_evaluate_normal(k, surface, foot)?;
        let off = p - surface.evaluate_point(k, foot)?;
        // a foot held at the domain's side is not under the point
        let aside = off.cross(normal).length();
        if aside > 1e-3 * off.length() + 1e-2 * self.si.this_approx_tol_3d {
            return Ok(None);
        }
        self.foot.set(foot);
        Ok(Some(off.dot(normal)))
    }

    /// The lesser of the heights at the side and as far across the curve from it, when they are
    /// more than `clear` and on opposite sides, and the crossing at the point is what parts them.
    fn crossing_depth(&self, k: &Kernel, clear: f64) -> Result<Option<f64>> {
        let (w, at) = self.point;
        let start = self.foot.get();
        let mut depth = None;
        for halvings in (0..=8).rev() {
            let step = (self.value - at) * det::powi(0.5, halvings);
            self.foot.set(start);
            let near = self.height(k, w, at + step)?;
            self.foot.set(start);
            let far = self.height(k, w, at - step)?;
            let (Some(near), Some(far)) = (near, far) else {
                return Ok(None);
            };
            let least = min2(near.abs(), far.abs());
            if least > clear {
                if near * far > 0.0 {
                    return Ok(None);
                }
                depth = Some(least);
            }
        }
        self.foot.set(start);
        Ok(depth)
    }

    /// Where across from the side at `w` the surfaces cross: the root between the side, on the
    /// sliver's own side `sign` of the other surface, and a point beyond it. `near` is about how
    /// far across it lies.
    fn across(&self, k: &Kernel, w: f64, sign: f64, near: f64) -> Result<Option<f64>> {
        let near = if near == 0.0 {
            self.point.1 - self.value
        } else {
            near
        };
        let a = self.root(k, |r| (w, self.value + r), sign, near, 2.0)?;
        Ok(a.map(|r| self.value + r))
    }

    /// Where on `path` from `0` outward the surfaces cross, as [`first_root`] finds it.
    fn root(
        &self,
        k: &Kernel,
        path: impl Fn(f64) -> (f64, f64),
        sign: f64,
        reach: f64,
        growth: f64,
    ) -> Result<Option<f64>> {
        let height = |r: f64| {
            let (w, a) = path(r);
            self.height(k, w, a)
        };
        let narrow = 1e-15 * self.value.abs().max(1.0);
        first_root(height, sign, reach, growth, narrow)
    }

    /// The arc's end along the side from the point found towards `limit`: a tip, where the side
    /// itself crosses the other surface, or where the arc leaves either surface's domain.
    fn end(&self, k: &Kernel, limit: f64, sign: f64, near: f64) -> Result<(f64, bool)> {
        let start = self.point.0;
        let foot = self.foot.get();
        let (mut good, mut bad, mut tip) = (start, None, false);
        for i in 1..=SIDE_STEPS {
            let w = start + (limit - start) * (f64::from(i) / f64::from(SIDE_STEPS));
            match self.height(k, w, self.value)? {
                Some(h) if h * sign > 0.0 => good = w,
                h => {
                    bad = Some(w);
                    tip = h.is_some();
                    break;
                }
            }
        }
        // A node at the corner is this arc's end only when the side reaches it without
        // crossing the other surface first. The walk also brings the foot up to that corner.
        if bad.is_none_or(|w| w == limit) {
            let held = self.foot.get();
            let node = self.corner_node(k, limit);
            self.foot.set(held);
            if node?.is_some() {
                self.foot.set(foot);
                return Ok((limit, false));
            }
        }
        if let (Some(mut bad), true) = (bad, tip) {
            loop {
                let mid = 0.5 * (good + bad);
                if mid == good || mid == bad {
                    break;
                }
                match self.height(k, mid, self.value)? {
                    Some(h) if h * sign > 0.0 => good = mid,
                    Some(_) => bad = mid,
                    None => {
                        tip = false;
                        break;
                    }
                }
            }
            if tip {
                self.foot.set(foot);
                return Ok((good, true));
            }
        }
        // the last place the arc itself has a point on both
        self.foot.set(foot);
        let (mut good, mut bad) = (start, limit);
        let mut held = foot;
        if self.across_from(k, limit, sign, near, held)?.is_some() {
            return Ok((limit, false));
        }
        for _ in 0..60 {
            let mid = 0.5 * (good + bad);
            if mid == good || mid == bad {
                break;
            }
            if self.across_from(k, mid, sign, near, held)?.is_some() {
                good = mid;
                held = self.foot.get();
            } else {
                bad = mid;
            }
        }
        self.foot.set(foot);
        Ok((good, false))
    }

    fn across_from(
        &self,
        k: &Kernel,
        w: f64,
        sign: f64,
        near: f64,
        foot: Point2,
    ) -> Result<Option<f64>> {
        self.foot.set(foot);
        self.across(k, w, sign, near)
    }

    /// The unique branch entering both domains at a corner on this side, if the surfaces
    /// meet there to rounding with parallel normals and an indefinite curvature difference.
    /// A touch, a gap, or two branches entering the domains leaves the ordinary end search.
    fn corner_node(&self, k: &Kernel, w: f64) -> Result<Option<TsectPnt>> {
        let (lo, hi) = self.along();
        if (w != lo && w != hi) || self.height(k, w, self.value)?.is_none() {
            return Ok(None);
        }
        let own = self.uv(w, self.value);
        let foot = snapped_to_side(self.foot.get(), self.si.domain(other(self.on)));
        let uvs = match self.on {
            SrfIndex::First => [own, foot],
            SrfIndex::Second => [foot, own],
        };
        let surfaces = [
            self.si.surface(SrfIndex::First),
            self.si.surface(SrfIndex::Second),
        ];
        let [s1, s2] = surfaces;
        let [a, b] = uvs;
        let (p1, p2) = (s1.evaluate_point(k, a)?, s2.evaluate_point(k, b)?);
        let size = 1.0 + p1.max_dimension().max(p2.max_dimension());
        let meet = p1.distance(p2) <= EFF_ZERO * size;
        if !meet {
            return Ok(None);
        }
        let tracer = TangentTracer::new(
            surfaces,
            self.si.uv_domains,
            self.si.this_approx_tol_3d,
            size,
        );
        let Some(e1) = tracer.eval(k, 0, a.x, a.y)? else {
            return Ok(None);
        };
        let Some(e2) = tracer.eval(k, 1, b.x, b.y)? else {
            return Ok(None);
        };
        // The same zero-cross-product boundary as point_at, not the marcher's much wider
        // near-parallel band. A crossing merely close to a corner must keep its own end.
        let parallel = e1.n.cross(e2.n).length() <= 1e-13;
        if !parallel {
            return Ok(None);
        }
        let x = [a.x, a.y, b.x, b.y];
        let Some(lines) = branch_lines(k, &tracer, &x)? else {
            return Ok(None);
        };
        let mut entering = None;
        for line in lines {
            for direction in [line, -line] {
                let Some([du1, dv1, du2, dv2]) = tracer.drop_dir(k, &x, direction)? else {
                    continue;
                };
                let derivatives = [Point2::new(du1, dv1), Point2::new(du2, dv2)];
                let Some(entered) = self.entering_parameters(uvs, derivatives) else {
                    continue;
                };
                if entering.is_some() {
                    return Ok(None);
                }
                // Just inside the corner, n1 x n2 = step * change + O(step^2).
                // Orient the exact line as that cross product, as point_at does elsewhere.
                let change =
                    (e1.nu * du1 + e1.nv * dv1).cross(e2.n) + e1.n.cross(e2.nu * du2 + e2.nv * dv2);
                let along = change.dot(direction);
                if !(along.is_finite() && along != 0.0) {
                    return Ok(None);
                }
                let direction = if along > 0.0 { direction } else { -direction };
                entering = Some((direction, entered));
            }
        }
        let Some((direction, uvs)) = entering else {
            return Ok(None);
        };
        Ok(Some(self.point_with_direction(k, uvs, direction)?))
    }

    /// Populate a solved point without asking the marcher to guess its already known tangent.
    /// This also keeps the surface derivatives used by the UV tangents out of the Dupin solve.
    fn point_with_direction(
        &self,
        k: &Kernel,
        uvs: [Point2; 2],
        direction: Vec3,
    ) -> Result<TsectPnt> {
        let mut p = TsectPnt::zeroed();
        p.point_type = IntersectionPointType::Singularity;
        p.curve_pv[1] = direction;
        self.si.compute_point_values(k, uvs, &mut p, None, None)?;
        Ok(p)
    }

    /// Parameters on the sides a branch enters. This side's own corner must be entered;
    /// the other surface's periodic seam may need its equivalent parameter on the far side.
    fn entering_parameters(
        &self,
        uvs: [Point2; 2],
        derivatives: [Point2; 2],
    ) -> Option<[Point2; 2]> {
        let mut entered = uvs;
        for (((((s, uv), d), out), closed_u), closed_v) in [SrfIndex::First, SrfIndex::Second]
            .into_iter()
            .zip(uvs)
            .zip(derivatives)
            .zip(&mut entered)
            .zip(self.si.closed_u)
            .zip(self.si.closed_v)
        {
            let dom = self.si.domain(s);
            let into = |at: f64, rate: f64, lo: f64, hi: f64, closed: bool| {
                if at == lo && rate < 0.0 {
                    (closed && s != self.on).then_some(hi)
                } else if at == hi && rate > 0.0 {
                    (closed && s != self.on).then_some(lo)
                } else {
                    Some(at)
                }
            };
            *out = Point2::new(
                into(uv.x, d.x, dom.min().x, dom.max().x, closed_u)?,
                into(uv.y, d.y, dom.min().y, dom.max().y, closed_v)?,
            );
        }
        Some(entered)
    }

    /// The point on both surfaces at `w` along the side and `a` across.
    fn point_at(&self, k: &Kernel, w: f64, a: f64, cut: bool) -> Result<Option<TsectPnt>> {
        if self.height(k, w, a)?.is_none() {
            return Ok(None);
        }
        let mut foot = self.foot.get();
        if cut {
            foot = snapped_to_side(foot, self.si.domain(other(self.on)));
        }
        let own = self.uv(w, a);
        let uvs = match self.on {
            SrfIndex::First => [own, foot],
            SrfIndex::Second => [foot, own],
        };
        let [a, b] = uvs;
        let n1 = surface_evaluate_normal(k, self.si.surface(SrfIndex::First), a)?;
        let n2 = surface_evaluate_normal(k, self.si.surface(SrfIndex::Second), b)?;
        let across = n1.cross(n2);
        let length = across.length();
        let crosses = length > 1e-13;
        if !crosses {
            return Ok(None);
        }
        // The bracket has already located a crossing. At a shallow regular point the
        // marcher's singularity classifier can equate distinct curvatures and give it a
        // contact tangent instead. Populate with the actual crossing tangent, including
        // its pullback into both surfaces, just as at a corner with a known branch.
        let mut p = match self.point_with_direction(k, uvs, across / length) {
            Err(e) if e.is_unported_or_cancelled() => return Err(e),
            Err(_) => return Ok(None),
            Ok(p) => p,
        };
        p.point_type = IntersectionPointType::Crossing;
        Ok(Some(p))
    }

    /// The arc, from tip to tip or to where it leaves a domain; `None` where it can't be
    /// followed or its tips turn too tightly.
    ///
    /// # Errors
    ///
    /// Those of the evaluations and of the drops onto the other surface.
    pub(super) fn arc(&self, k: &Kernel) -> Result<Option<Vec<TsectPnt>>> {
        let (w, at) = self.point;
        let near = at - self.value;
        let Some(sign) = self.height(k, w, self.value)?.map(f64::signum) else {
            return Ok(None);
        };
        let (lo, hi) = self.along();
        let (w0, tip0) = self.end(k, lo, sign, near)?;
        let (w1, tip1) = self.end(k, hi, sign, near)?;
        let run = w1 - w0;
        // a smooth parameter at each tip, over 0..1
        let w_of = |t: f64| {
            if t <= 0.0 {
                return w0;
            }
            if t >= 1.0 {
                return w1;
            }
            w0 + run
                * match (tip0, tip1) {
                    (true, true) => 0.5 * (1.0 - det::cos(PI * t)),
                    (true, false) => t * t,
                    (false, true) => 1.0 - (1.0 - t) * (1.0 - t),
                    (false, false) => t,
                }
        };
        // between two tips: rays from the middle, scaled by how far across the arc lies there
        let foot = self.foot.get();
        let (middle, half) = (0.5 * (w0 + w1), 0.5 * run);
        let rays = if tip0 && tip1 {
            let Some(a) = self.across(k, middle, sign, near)? else {
                return Ok(None);
            };
            Some(a - self.value)
        } else {
            None
        };
        self.foot.set(foot);
        let last_across = Cell::new(near);
        let at_t = |t: f64| -> Result<Option<ArcPoint>> {
            if let Some(height) = rays {
                if t > 0.0 && t < 1.0 {
                    let (sin, cos) = (det::sin(PI * t), det::cos(PI * t));
                    let ray = |s: f64| (middle - half * cos * s, self.value + height * sin * s);
                    let Some(s) = self.root(k, ray, sign, 1.0, 1.2)? else {
                        return Ok(None);
                    };
                    let (w, a) = ray(s);
                    // past the end of the side, all points would be held at that end
                    if w < lo || w > hi {
                        return Ok(None);
                    }
                    return Ok(self.point_at(k, w, a, false)?.map(|p| (t, p)));
                }
            }
            let w = w_of(t);
            let end = t <= 0.0 || t >= 1.0;
            if end {
                let held = self.foot.get();
                let node = self.corner_node(k, w);
                self.foot.set(held);
                if let Some(p) = node? {
                    return Ok(Some((t, p)));
                }
            }
            let tip = (t <= 0.0 && tip0) || (t >= 1.0 && tip1);
            let a = if tip {
                self.value
            } else {
                match self.across(k, w, sign, last_across.get())? {
                    Some(a) => {
                        last_across.set(0.5 * (a - self.value));
                        a
                    }
                    None => return Ok(None),
                }
            };
            Ok(self.point_at(k, w, a, end && !tip)?.map(|p| (t, p)))
        };

        // out from the point found both ways, so that each foot starts from the one beside it
        let start = {
            let mut i = 1;
            while i < SPANS - 1 && w_of(f64::from(i) / f64::from(SPANS)) < w {
                i += 1;
            }
            i
        };
        let mut down = Vec::new();
        for i in (0..start).rev() {
            let Some(p) = at_t(f64::from(i) / f64::from(SPANS))? else {
                return Ok(None);
            };
            down.push(p);
        }
        self.foot.set(foot);
        last_across.set(near);
        let mut points: Vec<ArcPoint> = down.into_iter().rev().collect();
        for i in start..=SPANS {
            let Some(p) = at_t(f64::from(i) / f64::from(SPANS))? else {
                return Ok(None);
            };
            points.push(p);
        }
        for (tip, ends) in [(tip0, [0, 1, 3]), (tip1, [SPANS, SPANS - 1, SPANS - 3])] {
            let ends = ends.map(|i| points.get(i as usize).map(|(_, p)| p));
            if tip && !self.tip_turns_wide_enough(k, ends)? {
                return Ok(None);
            }
        }

        // every tangent along the arc: the normals' cross product points one way all along a
        // crossing, and in the middle the points beside it tell which
        let half_way = points.len() / 2;
        let (Some((_, before)), Some((_, middle)), Some((_, after))) = (
            points.get(half_way.saturating_sub(1)),
            points.get(half_way),
            points.get(half_way + 1),
        ) else {
            return Ok(None);
        };
        let back = middle.curve_pv[1].dot(after.crv_pos() - before.crv_pos()) < 0.0;
        for (_, p) in &mut points {
            set_direction(p, back)?;
        }

        // halve the spans whose cubics stray
        let mut rest = points.into_iter();
        let Some(first) = rest.next() else {
            return Ok(None);
        };
        let mut done = vec![first];
        let mut waiting: Vec<ArcPoint> = rest.rev().collect();
        while let Some((t, mut p)) = waiting.pop() {
            let Some((t_last, last)) = done.last() else {
                return Ok(None);
            };
            p.curve_parameter = last.curve_parameter + p.crv_pos().distance(last.crv_pos());
            if self.si.span_keeps_accuracy(k, last, &p)? {
                done.push((t, p));
                continue;
            }
            if done.len() + waiting.len() > MOST_POINTS {
                return Ok(None);
            }
            self.foot.set(last.uv_pos(other(self.on)));
            let Some((t_mid, mut mid)) = at_t(0.5 * (t_last + t))? else {
                return Ok(None);
            };
            set_direction(&mut mid, back)?;
            waiting.push((t, p));
            waiting.push((t_mid, mid));
        }
        Ok(Some(done.into_iter().map(|(_, p)| p).collect()))
    }

    /// Whether the loop turns at a tip in at least [`TIP_TOLERANCES`] tolerances: `ends` are the tip
    /// and two points near it. There the loop is a parabola about a line parallel to the side, at
    /// `x` along the side `b` across it with `b^2 - 2 c b = 2 r x`: `c` is how far off the side that
    /// line lies, and `r` the radius it turns in. Both arcs beside a side find the same `r`, however
    /// the loop lies on it and wherever another side cuts the arcs, so both are kept or neither.
    fn tip_turns_wide_enough(&self, k: &Kernel, ends: [Option<&TsectPnt>; 3]) -> Result<bool> {
        let [Some(tip), Some(p1), Some(p2)] = ends else {
            return Ok(false);
        };
        let (w_tip, _) = self.place(tip);
        let off = |p: &TsectPnt| -> Result<(f64, f64)> {
            let (w, across) = self.across_at(k, p)?;
            let x = self.position(k, w, self.value)?.distance(tip.crv_pos());
            let outward = (w - w_tip) * (self.point.0 - w_tip) < 0.0;
            Ok((if outward { -x } else { x }, across))
        };
        let ((x1, b1), (x2, b2)) = (off(p1)?, off(p2)?);
        let radius = 0.5 * b1 * b2 * (b1 - b2) / (x1 * b2 - x2 * b1);
        Ok(radius >= TIP_TOLERANCES * self.si.this_approx_tol_3d)
    }

    /// The parameters of `p` on this surface along the side and across from it.
    fn place(&self, p: &TsectPnt) -> (f64, f64) {
        let uv = p.uv_pos(self.on);
        if self.along_u {
            (uv.x, uv.y)
        } else {
            (uv.y, uv.x)
        }
    }

    /// Where along the side `p` is, and how far off the side.
    fn across_at(&self, k: &Kernel, p: &TsectPnt) -> Result<(f64, f64)> {
        let (w, _) = self.place(p);
        let side = self.position(k, w, self.value)?;
        Ok((w, side.distance(p.crv_pos())))
    }

    /// Whether one of `curves` is this `arc`, traced from a domain side: it passes the arc's widest
    /// point by less than half as far as the side does. Such a trace keeps within the tolerance of
    /// both surfaces, which where they cross this flat can be hundreds of tolerances aside of the
    /// arc, so a test within a few tolerances does not know it.
    pub(super) fn is_among(
        &self,
        k: &Kernel,
        arc: &[TsectPnt],
        curves: &[Curve],
        caches: &mut DropPointCaches,
    ) -> Result<bool> {
        let mut widest: Option<(Point3, f64)> = None;
        for p in arc {
            let (_, across) = self.across_at(k, p)?;
            if widest.is_none_or(|(_, most)| across > most) {
                widest = Some((p.crv_pos(), across));
            }
        }
        let Some((at, across)) = widest else {
            return Ok(false);
        };
        for (i, curve) in curves.iter().enumerate() {
            let drop = curve.drop_point_in(
                k,
                &curve.natural_interval(),
                at,
                None,
                0.5 * across,
                None,
                SolverOperation::Intersect,
                caches,
                i,
            )?;
            if drop.success && drop.distance < 0.5 * across {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The root of `height` from `0` outward, between `0`, where it has to have the sign `sign`, and a
/// point where it does not. `reach` is about where the root lies, and `growth` how much farther each
/// try for the point beyond goes; a bracket as `narrow` as that is the root. `None` where `height`
/// has no value or no point beyond is found.
fn first_root(
    height: impl Fn(f64) -> Result<Option<f64>>,
    sign: f64,
    mut reach: f64,
    growth: f64,
    narrow: f64,
) -> Result<Option<f64>> {
    let (mut inside, mut h_in) = match height(0.0)? {
        Some(h) if h * sign > 0.0 => (0.0, h),
        _ => return Ok(None),
    };
    let mut outside = None;
    for _ in 0..40 {
        match height(reach)? {
            Some(h) if h * sign > 0.0 => (inside, h_in) = (reach, h),
            Some(h) => {
                outside = Some((reach, h));
                break;
            }
            None => return Ok(None),
        }
        reach *= growth;
    }
    let Some((mut out, mut h_out)) = outside else {
        return Ok(None);
    };
    // regula falsi, the end that stays weighed half (Illinois)
    let mut stayed = 0;
    for _ in 0..80 {
        if h_out == 0.0 {
            return Ok(Some(out));
        }
        if (out - inside).abs() <= narrow {
            break;
        }
        let mut mid = inside + (out - inside) * (h_in / (h_in - h_out));
        let between = (mid - inside) * (mid - out) < 0.0;
        if !between {
            mid = 0.5 * (inside + out);
        }
        let Some(h) = height(mid)? else {
            return Ok(None);
        };
        if h * sign > 0.0 {
            (inside, h_in) = (mid, h);
            if stayed == 1 {
                h_out *= 0.5;
            }
            stayed = 1;
        } else {
            if h == 0.0 {
                return Ok(Some(mid));
            }
            (out, h_out) = (mid, h);
            if stayed == -1 {
                h_in *= 0.5;
            }
            stayed = -1;
        }
    }
    Ok(Some(0.5 * (inside + out)))
}

/// `uv` moved onto the side of `dom` it is at.
fn snapped_to_side(uv: Point2, dom: &Extent2d) -> Point2 {
    let snap = |x: f64, lo: f64, hi: f64| {
        let near = 1e-6 * (hi - lo);
        if (x - lo).abs() < near {
            lo
        } else if (hi - x).abs() < near {
            hi
        } else {
            x
        }
    };
    let (lo, hi) = (dom.min(), dom.max());
    Point2::new(snap(uv.x, lo.x, hi.x), snap(uv.y, lo.y, hi.y))
}

/// Turns the curve's direction at `p` round where `back`, and gives it on the surfaces too.
fn set_direction(p: &mut TsectPnt, back: bool) -> Result<()> {
    if back {
        p.curve_pv[1] = -p.curve_pv[1];
    }
    drop_crv_deriv(p)
}

/// Makes `points` the curve points of `si`, as a trace leaves them.
pub(super) fn take_as_trace(si: &mut SurfaceIntersector<'_>, points: Vec<TsectPnt>) {
    let ids: Vec<TsectId> = points.into_iter().map(|p| si.alloc_point(p)).collect();
    si.curve_points = ids;
    si.curve_is_closed = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::{Frame, Surface as Definition};
    use crate::intersect::adv_surface_intersector::AdvSurfaceIntersector;
    use crate::surface::from_parameters::from_parameters;
    use crate::surface::surface::p4::NoObject;

    fn ring_and_ball(
        k: &Kernel,
        radius: f64,
        y_axis: [f64; 3],
    ) -> (Surface, Extent2d, Surface, Extent2d) {
        let frame = |x| Frame {
            origin: [x, 0.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis,
        };
        let turn = core::f64::consts::TAU;
        let (torus, td) = from_parameters(
            k,
            &Definition::Torus {
                frame: frame(0.0),
                major_radius: 150.0,
                minor_radius: 50.0,
                tube_start: 0.0,
            },
            [[0.0, turn], [0.0, turn]],
        )
        .unwrap();
        let (sphere, sd) = from_parameters(
            k,
            &Definition::Sphere {
                frame: frame(0.001),
                radius,
            },
            [[0.0, turn], [-0.5 * PI, 0.5 * PI]],
        )
        .unwrap();
        (torus, td, sphere, sd)
    }

    /// At (200, 0, 0), the normal sections of the torus have curvatures 1/200 and
    /// 1/50, while the sphere has 1/s in both directions, s=199.999. Thus
    /// (z/y)^2 = (1/s - 1/200)/(1/50 - 1/s) = (200-s)/(4(s-50))
    /// = 0.001/599.996. The denominator is not 3s: that substitutes s for 200
    /// in the torus's curvature. One ray enters each corner. A quarter turn and
    /// either surface order keep these lines, with the normal cross product's orientation.
    #[test]
    fn a_crossing_at_a_seam_corner_keeps_its_branch_direction() {
        let k = Kernel::default();
        for y_axis in [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            for radius in [199.999, 199.998] {
                let (torus, td, sphere, sd) = ring_and_ball(&k, radius, y_axis);
                for on in [SrfIndex::First, SrfIndex::Second] {
                    let ((s1, d1), (s2, d2)) = match on {
                        SrfIndex::First => ((&torus, &td), (&sphere, &sd)),
                        SrfIndex::Second => ((&sphere, &sd), (&torus, &td)),
                    };
                    let si: AdvSurfaceIntersector<'_, '_, NoObject> =
                        AdvSurfaceIntersector::new(&k, s1, d1, s2, d2, false).unwrap();
                    for value in [td.min().y, td.max().y] {
                        let side = Side {
                            si: &si.base,
                            on,
                            along_u: true,
                            value,
                            point: (0.5 * (td.min().x + td.max().x), value + 0.1),
                            foot: Cell::new(Point2::new(
                                0.5 * (sd.min().x + sd.max().x),
                                0.5 * (sd.min().y + sd.max().y),
                            )),
                        };
                        for w in [td.min().x, td.max().x] {
                            let found = side.corner_node(&k, w).unwrap();
                            if radius == 199.998 {
                                assert!(
                                    found.is_none(),
                                    "an ordinary crossing is not a corner node"
                                );
                                continue;
                            }
                            let p = found.expect("the branch entering the corner");
                            assert!(p.crv_pos().distance(Point3::new(200.0, 0.0, 0.0)) < 1e-9);
                            let d = p.crv_deriv();
                            let slope = (0.001_f64 / 599.996).sqrt();
                            let (along, across) = if y_axis[1] == 1.0 {
                                (d.y, d.z)
                            } else {
                                (d.z, -d.y)
                            };
                            assert!(d.x.abs() < 1e-10);
                            assert!((across.abs() / along.abs() - slope).abs() < 1e-10);
                        }
                    }
                }
            }
        }
    }

    /// A regular root beside the same node has a small but nonzero normal angle.
    /// For theta=0.0002 the squared gap is solved by
    /// q=1-cos(phi)=0.8 sin(theta/2)^2/(15000-0.1 cos(theta)). Use
    /// phi=2 asin(sqrt(q/2)) to keep its significant digits. Its angle is about
    /// 7.75e-7, below the marcher's singularity threshold, while the curvatures
    /// 1/200 and 1/199.999 differ by only 1.25e-8. That classifier chooses the
    /// equatorial contact tangent. A solved root must instead retain n1 x n2
    /// and its pullback into both surfaces. Mirroring the branch and swapping
    /// surfaces must preserve that identity. At s=199.998 add the exact corner
    /// residual (199.999-s)(199.999+s) to the numerator: an ordinary neighbour.
    #[test]
    fn a_shallow_crossing_beside_a_seam_node_keeps_its_uv_direction() {
        let k = Kernel::default();
        for radius in [199.999, 199.998] {
            let (torus, td, sphere, sd) = ring_and_ball(&k, radius, [0.0, 1.0, 0.0]);
            for theta in [0.0002_f64, core::f64::consts::TAU - 0.0002] {
                let sin_half = det::sin(0.5 * theta);
                let q = ((199.999 - radius) * (199.999 + radius) + 0.8 * sin_half * sin_half)
                    / (15000.0 - 0.1 * det::cos(theta));
                let phi = 2.0 * det::asin((0.5_f64 * q).sqrt());
                let rho = 200.0 - 50.0 * q;
                let point = Point3::new(
                    rho * det::cos(theta),
                    rho * det::sin(theta),
                    50.0 * det::sin(phi),
                );
                let uv = torus
                    .convert_uv_from_step_to_nurbs(
                        &k,
                        Point2::new(theta.to_degrees(), phi.to_degrees()),
                    )
                    .unwrap();
                let alpha = det::atan2(point.y, point.x - 0.001);
                let alpha = if alpha < 0.0 {
                    alpha + core::f64::consts::TAU
                } else {
                    alpha
                };
                let latitude = det::asin(point.z / radius);
                let foot = sphere
                    .convert_uv_from_step_to_nurbs(
                        &k,
                        Point2::new(alpha.to_degrees(), latitude.to_degrees()),
                    )
                    .unwrap();
                for on in [SrfIndex::First, SrfIndex::Second] {
                    let ((s1, d1), (s2, d2)) = match on {
                        SrfIndex::First => ((&torus, &td), (&sphere, &sd)),
                        SrfIndex::Second => ((&sphere, &sd), (&torus, &td)),
                    };
                    let si: AdvSurfaceIntersector<'_, '_, NoObject> =
                        AdvSurfaceIntersector::new(&k, s1, d1, s2, d2, false).unwrap();
                    let side = Side {
                        si: &si.base,
                        on,
                        along_u: true,
                        value: td.min().y,
                        point: (uv.x, uv.y),
                        foot: Cell::new(foot),
                    };
                    let p = side.point_at(&k, uv.x, uv.y, false).unwrap().unwrap();
                    assert!(p.crv_pos().distance(point) < 1e-9);
                    assert_eq!(p.point_type, IntersectionPointType::Crossing);
                    if radius == 199.999 {
                        assert!(p.tangent_plane_angle_rad < si.base.start_parallel_tol_radians);
                    }
                    for s in [SrfIndex::First, SrfIndex::Second] {
                        let uv_d = p.uv_deriv(s);
                        let lifted = p.srf_du(s) * uv_d.x + p.srf_dv(s) * uv_d.y;
                        assert!(lifted.distance(p.crv_deriv()) < 1e-10, "{on:?}: {s:?}");
                    }
                }
            }
        }
    }

    /// The try outward that lands on the root itself, or a step between that does, is the root.
    #[test]
    fn a_root_landed_on_is_the_root() {
        for (reach, growth) in [(1.0, 2.0), (0.5, 2.0), (3.0, 2.0), (-1.0, 2.0), (0.7, 1.2)] {
            let root = if reach < 0.0 { -1.0 } else { 1.0 };
            let height = |x: f64| Ok(Some(0.01 * (1.0 - x * root)));
            let found = first_root(height, 1.0, reach, growth, 1e-15)
                .unwrap()
                .unwrap();
            assert!(
                (found - root).abs() < 1e-14,
                "{found} for {root} from {reach}"
            );
        }
    }
}
