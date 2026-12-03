//! Symmetric equal-radius ogee after a straight riser is consumed.
//!
//! The two axes stay on the offsets of the horizontal supports. Their distance
//! is 2r, and their midpoint stays on the original riser. This is an event of the
//! section construction, not an attempt to stitch two disjoint original rounds.

use super::{FilletObject, FilletSession, SolverObject};
use crate::blend::fillet_solver::p1::FilletSurfaceGenerator;
use crate::curve::curve::{Curve, CurveKind};
use crate::curve::ellipse::Ellipse;
use crate::error::{EntityRef, Result};
use crate::geom::axis2_placement::Axis2Placement;
use crate::intersect::api_intersectors::curve_crossings;
use crate::kernel::Kernel;
use crate::math::{det, Extent1d, Point3};
use crate::primitive::api_curves::create_line_segment;
use crate::surface::surface::SurfaceKind;
use crate::sweep::api_brep::create_linear_sweep;
use crate::topology::{edge, edgeuse::p1 as eu, face, vertex};
use std::collections::BTreeMap;

impl FilletSession<'_> {
    /// Certify a polygonal straight prism before changing its consumed section.
    /// Other overlaps remain the ordinary executive's sized refusal.
    pub(super) fn finish_riser_blend(&mut self, k: &mut Kernel) -> Result<bool> {
        let exec = &self.executive;
        if !exec.initialized
            || exec.solvers.len() != 2
            || self.objects.second_base.is_some()
            || exec.classify_only
            || exec.cliff_overflow
            || exec.overflow_first
            || !exec.options.topology_insertion
            || !exec.options.trimming
            || !exec.options.classification
            || exec.mark_corner_patches
            || exec.roll_over_pass
            || !self.objects.set_back_vertices.is_empty()
            || !self.objects.set_back_fills.is_empty()
        {
            return Ok(false);
        }
        let mut selected = Vec::new();
        let mut radius = None;
        for &object in &exec.solvers {
            let FilletObject::Solver(id) = object else {
                return Ok(false);
            };
            let SolverObject::ConstantRadius(solver) = self.solver(id)? else {
                return Ok(false);
            };
            let base = &solver.solver;
            match base.fsg {
                Some(FilletSurfaceGenerator::Circular(circle))
                    if !circle.approximate_arcs && !circle.mirror && !circle.complement => {}
                _ => return Ok(false),
            }
            let r = solver.fillet_radius(0)?;
            if !r.is_finite()
                || r <= 0.0
                || r != solver.fillet_radius(1)?
                || radius.is_some_and(|old| old != r)
            {
                return Ok(false);
            }
            radius = Some(r);
            let Some(edgeuse) = base.edgeuses.first().copied().flatten() else {
                return Ok(false);
            };
            let Some(e) = eu::edge(self.objects.target, edgeuse)? else {
                return Ok(false);
            };
            selected.push(e);
        }
        let (Some(&a), Some(&b), Some(r)) = (selected.first(), selected.get(1), radius) else {
            return Ok(false);
        };
        if a == b {
            return Ok(false);
        }
        let target = &*self.objects.target;
        if !crate::topology::brep::p2::is_manifold_solid(target)? {
            return Ok(false);
        }
        let tol = target.tolerance();
        let ends = |k: &Kernel, e| -> Result<Option<[Point3; 2]>> {
            let Some(c) = edge::evaluation_curve(target, e)? else {
                return Ok(None);
            };
            if !matches!(c.kind(), CurveKind::Line(_)) {
                return Ok(None);
            }
            let ivl = edge::interval(target, e)?;
            Ok(Some([
                c.evaluate_point(k, ivl.min())?,
                c.evaluate_point(k, ivl.max())?,
            ]))
        };
        let (Some([a0, a1]), Some([mut b0, mut b1])) = (ends(k, a)?, ends(k, b)?) else {
            return Ok(false);
        };
        let extrusion = a1 - a0;
        let length = extrusion.length();
        if length <= tol {
            return Ok(false);
        }
        if (b1 - b0).dot(extrusion) < 0.0 {
            core::mem::swap(&mut b0, &mut b1);
        }
        if ((b1 - b0) - extrusion).length() > tol {
            return Ok(false);
        }
        let axis = extrusion / length;
        let height = a0.distance(b0);
        if height <= tol || height >= 2.0 * r || (b0 - a0).dot(axis).abs() > tol {
            return Ok(false);
        }
        let fa = edge::faces(target, a, None)?;
        let fb = edge::faces(target, b, None)?;
        let shared: Vec<_> = fa.iter().filter(|f| fb.contains(f)).copied().collect();
        let [riser] = shared.as_slice() else {
            return Ok(false);
        };
        if face::edges(target, *riser, None, false, None)?.len() != 4 {
            return Ok(false);
        }
        // All faces and edges must certify one unpierced polygonal prism. Merely
        // finding two parallel picks is insufficient (a hole or a remote step
        // must never disappear when the section is replaced).
        for e in target.edges().ids() {
            if ends(k, e)?.is_none() {
                return Ok(false);
            }
        }
        let mut cap = None;
        for f in target.faces().ids() {
            let Some(surface) = face::surface(target, f)? else {
                return Ok(false);
            };
            if !matches!(surface.kind(), SurfaceKind::Plane(_)) {
                return Ok(false);
            }
            if face::loops(target, f, false, None)?.len() != 1 {
                return Ok(false);
            }
            let vs = face::p4::vertices(target, f, None, false, None)?;
            let ps: Vec<_> = vs
                .iter()
                .map(|&v| vertex::point(target, v))
                .collect::<Result<_>>()?;
            if ps.iter().all(|p| (*p - a0).dot(axis).abs() <= tol) {
                cap = Some(ps);
            }
        }
        let Some(mut polygon) = cap else {
            return Ok(false);
        };
        let n = polygon.len();
        if n < 4
            || target.vertices().ids().count() != 2 * n
            || target.edges().ids().count() != 3 * n
            || target.faces().ids().count() != n + 2
        {
            return Ok(false);
        }
        for v in target.vertices().ids() {
            let p = vertex::point(target, v)?;
            if !polygon
                .iter()
                .any(|q| p.distance(*q) <= tol || p.distance(*q + extrusion) <= tol)
            {
                return Ok(false);
            }
        }
        let Some(i) = polygon.iter().position(|p| p.distance(a0) <= tol) else {
            return Ok(false);
        };
        polygon.rotate_left(i);
        if polygon.get(1).is_none_or(|p| p.distance(b0) > tol) {
            polygon.reverse();
            let Some(i) = polygon.iter().position(|p| p.distance(a0) <= tol) else {
                return Ok(false);
            };
            polygon.rotate_left(i);
        }
        let (Some(&p), Some(&q), Some(&next), Some(&prev)) = (
            polygon.first(),
            polygon.get(1),
            polygon.get(2),
            polygon.last(),
        ) else {
            return Ok(false);
        };
        if q.distance(b0) > tol {
            return Ok(false);
        }
        let up = (q - p) / height;
        let before = (prev - p).unitize()?;
        let after = (next - q).unitize()?;
        if before.dot(up).abs() > tol || (before + after).length() > tol {
            return Ok(false);
        }
        // The adjacent supports must be perpendicular to the riser and the
        // extrusion; their opposite rays distinguish an ogee from a convex band.
        if before.dot(axis).abs() > tol {
            return Ok(false);
        }
        // h(4r-h) equals (2r)^2-(2r-h)^2 without cancellation for h << r.
        let dx = (height * (4.0 * r - height)).sqrt();
        let shift = dx / 2.0;
        if prev.distance(p) <= shift + tol || next.distance(q) <= shift + tol {
            return Ok(false);
        }
        let t0 = p + before * shift;
        let t1 = q + after * shift;
        let c0 = t0 + up * r;
        let c1 = t1 - up * r;
        // The common point is the midpoint of axes separated by exactly 2r.
        let middle = p + (q - p) * 0.5;
        let arc = |centre: Point3, start: Point3, end: Point3| -> Result<Curve> {
            let x = (start - centre) / r;
            let normal = x.cross(end - centre).unitize()?;
            let y = normal.cross(x);
            let v = (end - centre) / r;
            let angle = det::atan2(v.dot(y), v.dot(x)) * 180.0 / std::f64::consts::PI;
            let frame = Axis2Placement::new(centre, x, y);
            Ok(Curve::from(Ellipse::create_canonical_circle(
                k,
                &frame,
                r,
                Some(&Extent1d::from_min_max(0.0, angle)),
                None,
            )?))
        };
        let mut curves = vec![
            arc(c0, t0, middle)?,
            arc(c1, middle, t1)?,
            Curve::from(create_line_segment(t1, next)?),
        ];
        for pair in polygon.get(2..).unwrap_or_default().windows(2) {
            if let [u, v] = pair {
                curves.push(Curve::from(create_line_segment(*u, *v)?));
            }
        }
        curves.push(Curve::from(create_line_segment(prev, t0)?));
        // A remote boundary in the consumed corridor is not a two-edge riser
        // event. Check exact curves before constructing or publishing topology.
        for (i, first) in curves.iter().enumerate() {
            for (j, second) in curves.iter().enumerate().skip(i + 1) {
                if j == i + 1 || (i == 0 && j + 1 == curves.len()) {
                    continue;
                }
                if !curve_crossings(
                    k,
                    first,
                    &first.natural_interval(),
                    second,
                    &second.natural_interval(),
                    None,
                    tol,
                )?
                .is_empty()
                {
                    return Ok(false);
                }
            }
        }
        let refs: Vec<_> = curves.iter().map(Some).collect();
        let mut replacement = create_linear_sweep(k, &refs, axis, length, true)?;
        replacement.set_key(target.key());
        // Fresh sweep arenas reuse indices. Never let an old face's attributes
        // accidentally attach to a different new face with the same index.
        let mut identities = BTreeMap::new();
        for old in target.vertices().ids() {
            let p = vertex::point(target, old)?;
            for new in replacement.vertices().ids() {
                if p.distance(vertex::point(&replacement, new)?) <= tol {
                    identities.insert(EntityRef::Vertex(old), EntityRef::Vertex(new));
                }
            }
        }
        for old in target.edges().ids() {
            let Some([p, q]) = ends(k, old)? else {
                continue;
            };
            let direction = (q - p).unitize()?;
            let old_length = p.distance(q);
            for new in replacement.edges().ids() {
                let Some(c) = edge::evaluation_curve(&replacement, new)? else {
                    continue;
                };
                if !matches!(c.kind(), CurveKind::Line(_)) {
                    continue;
                }
                let interval = edge::interval(&replacement, new)?;
                let pts = [
                    c.evaluate_point(k, interval.min())?,
                    c.evaluate_point(k, interval.max())?,
                ];
                if pts.iter().all(|s| {
                    let v = *s - p;
                    v.cross(direction).length() <= tol
                        && v.dot(direction) >= -tol
                        && v.dot(direction) <= old_length + tol
                }) {
                    identities.insert(EntityRef::Edge(old), EntityRef::Edge(new));
                }
            }
        }
        for old in target.faces().ids() {
            let Some(surface) = face::surface(target, old)? else {
                continue;
            };
            let SurfaceKind::Plane(plane) = surface.kind() else {
                continue;
            };
            let normal = plane.evaluate_normal();
            let vertices = face::p4::vertices(target, old, None, false, None)?;
            let Some(&v) = vertices.first() else { continue };
            let origin = vertex::point(target, v)?;
            for new in replacement.faces().ids() {
                let Some(surface) = face::surface(&replacement, new)? else {
                    continue;
                };
                if !matches!(surface.kind(), SurfaceKind::Plane(_)) {
                    continue;
                }
                let vertices = face::p4::vertices(&replacement, new, None, false, None)?;
                let points = vertices
                    .iter()
                    .map(|&v| vertex::point(&replacement, v))
                    .collect::<Result<Vec<_>>>()?;
                if !points.is_empty()
                    && points
                        .iter()
                        .all(|p| (*p - origin).dot(normal).abs() <= tol)
                {
                    identities.insert(EntityRef::Face(old), EntityRef::Face(new));
                }
            }
        }
        let serial = self.objects.target_serial;
        let mut attributes = self.objects.attributes.clone();
        attributes.retain_rekeyed(&|key| match crate::topology::brep::p3::topology_entity(
            serial, key,
        ) {
            None | Some(EntityRef::Brep(_)) => Some(key),
            Some(entity) => identities
                .get(&entity)
                .map(|&new| crate::topology::brep::p3::topology_ref(serial, new).key),
        })?;
        k.check_cancelled("blend::riser_blend")?;
        self.objects.attributes = attributes;
        *self.objects.target = replacement;
        let made: Vec<_> = self
            .objects
            .target
            .faces()
            .ids()
            .filter(|&f| {
                self.objects
                    .target
                    .face(f)
                    .ok()
                    .and_then(|face| face.surface.as_ref())
                    .is_some_and(|s| !matches!(s.kind(), SurfaceKind::Plane(_)))
            })
            .collect();
        for f in made {
            self.mark_target_blend_face(
                k,
                f,
                crate::blend::definition_check::BlendFaceKind::ExactRound,
            )?;
        }
        self.take_blend_faces(k, true)?;
        Ok(true)
    }
}
