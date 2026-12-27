//! The certified seam below a tight corner's cylindrical-wall runout.
//!
//! Upstream: none. The seam is the common branch of the two exact flanking rounds,
//! from the tip torus's pole K to their floor contact P. Its 3D and UV curves share
//! one parameter. Interpolation only seeds them: both complete lifted images must
//! be enclosed within the requested tolerance before any curve is returned.
//!
//! Deviations: no recursion. At most 256 interpolation intervals and the existing
//! bounded trim refinement are used; a missing certificate is a refusal.

use crate::blend::blend_corner::proved_trim::lifted_trim;
use crate::blend::blend_corner::tight_spec::CylindricalCornerOffsets;
use crate::curve::curve::Curve;
use crate::error::Result;
use crate::eval::sphere::curve_on_sphere;
use crate::eval::Curve as RecordCurve;
use crate::kernel::Kernel;
use crate::math::{Point3, Vec3};
use crate::nurbs::b_spline_curve::BSplineCurve;
use crate::nurbs::crv_fit::p1::ParamMethod;
use crate::nurbs::math::gamma;
use crate::surface::surface::Surface;
use crate::topology::{edge, Brep, EdgeId};

const OP: &str = "blend::blend_corner::tight_runout::runout_seam";
const MOST: usize = 256;

fn finite(point: Point3) -> bool {
    point.x.is_finite() && point.y.is_finite() && point.z.is_finite()
}

/// The subtraction and dot products in a scalar coordinate, enclosed with their
/// rounding. This is arithmetic uncertainty, not an additional modelling budget.
fn coordinate_roundoff(point: Point3, origin: Point3) -> f64 {
    gamma(64) * (1.0 + point.max_dimension() + origin.max_dimension())
}

/// Bernstein proof that the polynomial fit stays in the runout's height interval,
/// on the selected cylindrical branch and tube side, and advances strictly in q.
/// A B-spline is a convex combination of its controls; its derivative is a
/// positive combination of successive control differences. Thus the fit cannot
/// turn back, reach a second branch, or add a loop between its fixed endpoints.
fn same_branch(
    fit: &BSplineCurve,
    offsets: &CylindricalCornerOffsets,
    start: Point3,
    end: Point3,
) -> Result<bool> {
    let (points, weights) = fit.control_polygon()?;
    if !weights.is_empty() || points.len() < 4 {
        return Ok(false);
    }
    if points.first() != Some(&start) || points.last() != Some(&end) {
        return Ok(false);
    }
    let frame = offsets.frame();
    let top = offsets.runout_height();
    let r = frame.corner_radius;
    let big_r = frame.round_radius;
    let normal = offsets.plane_normal();
    let (axis_origin, radius, side) = offsets.cylindrical_wall();
    let major = radius + side * big_r;
    if !(major.is_finite() && major > 0.0) {
        return Ok(false);
    }
    let end_radial =
        end - axis_origin - frame.base_normal * (end - axis_origin).dot(frame.base_normal);
    let end_direction = end_radial.unitize()?;
    let last = points.len().saturating_sub(1);
    let mut previous: Option<(f64, f64)> = None;
    for (index, &point) in points.iter().enumerate() {
        if !finite(point) {
            return Ok(false);
        }
        let rounding = coordinate_roundoff(point, frame.axis_origin)
            + coordinate_roundoff(point, axis_origin)
            + gamma(64) * (radius + big_r);
        if !rounding.is_finite()
            || offsets.branch_coordinate(point) <= offsets.branch_roundoff(point)
        {
            return Ok(false);
        }
        let height = (point - frame.axis_origin).dot(frame.base_normal);
        let progress = if index == 0 {
            r
        } else if index == last {
            big_r
        } else {
            (point - frame.axis_origin).dot(normal) + r
        };
        // K and P are the construction's known boundary points. Every other
        // control must be provably inside the open bounds, including rounding.
        if index != 0
            && index != last
            && !(height > rounding
                && height < top - rounding
                && progress > r + rounding
                && progress < big_r - rounding)
        {
            return Ok(false);
        }
        // A hollow wall uses the inside half of its round's torus tube: rho<=B+R.
        // The disk is convex, so an interior control hull proves this on every span.
        // When the ball rolls inside a cylindrical wall, the other tube half has
        // rho>=B-R. Its supporting half-space at P is a sufficient convex proof;
        // a branch not contained in that half-space remains refused.
        if index != last {
            let radial = point
                - axis_origin
                - frame.base_normal * (point - axis_origin).dot(frame.base_normal);
            let on_tube_side = if side > 0.0 {
                radial.length() < major - rounding
            } else {
                radial.dot(end_direction) > major + rounding
            };
            if !on_tube_side {
                return Ok(false);
            }
        }
        if let Some((before, before_rounding)) = previous {
            if progress - before <= rounding + before_rounding {
                return Ok(false);
            }
        }
        previous = Some((progress, rounding));
    }
    Ok(true)
}

/// Builds the seam K -> P and its certified pcurves on both exact flank surfaces,
/// in the supplied surface order. The returned curves all run over [0,1].
///
/// The wall offsets define one regular square-root branch. Its fitted edge must
/// retain that branch, both exact endpoints and strict forward progress, proved
/// from its polynomial control polygon. `lifted_trim` then encloses the distance
/// from every point of the edge to each exact surface at the same parameter. A
/// sampled residual, or a fit on only one flank, never authorizes the seam.
///
/// # Errors
/// Cancellation or failure of a kernel curve/trim operation. `Ok(None)` where the
/// runout is not strict, its branch/range cannot be proved, or either lift cannot
/// be certified within `tol` after the bounded refinement.
pub fn runout_seam(
    k: &Kernel,
    offsets: &CylindricalCornerOffsets,
    surfaces: [&Surface; 2],
    tol: f64,
) -> Result<Option<(Curve, [Curve; 2])>> {
    let frame = offsets.frame();
    let r = frame.corner_radius;
    let big_r = frame.round_radius;
    let top = offsets.runout_height();
    if !(tol.is_finite() && tol > 0.0 && big_r > r && top.is_finite() && top > 0.0) {
        return Ok(None);
    }
    let start = offsets.runout_point()?;
    let end = offsets.runout_join(0.0)?;
    let [surface0, surface1] = surfaces;
    let mut count = 8_usize;
    loop {
        k.check_cancelled(OP)?;
        let mut params = Vec::new();
        let mut points = Vec::new();
        for index in 0..=count {
            let t = index as f64 / count as f64;
            // q is a regular parameter even at P: using height directly would
            // put the square-root singularity of q(h) at the interpolation end.
            let q = r + (big_r - r) * t;
            let fraction = q / big_r;
            let difference = big_r - q;
            let height =
                (difference / big_r) * difference / (1.0 + (fraction * (2.0 - fraction)).sqrt());
            let point = if index == 0 {
                start
            } else if index == count {
                end
            } else {
                offsets.runout_join(height)?
            };
            params.push(t);
            points.push(point);
        }
        let mut fitted = BSplineCurve::create_interpolating_curve_with_params(
            ParamMethod::ChordLength,
            3,
            3,
            &points,
            &[],
            None,
            false,
            Some(&params),
        )?;
        // The interpolation endpoints are anchors shared by the topology. Keep
        // their coordinates exactly, rather than letting a fit's solve round them.
        fitted.edit_end_point(start, true, None)?;
        fitted.edit_end_point(end, false, None)?;
        if same_branch(&fitted, offsets, start, end)? {
            let curve = Curve::from(fitted);
            if let Some(uv0) = lifted_trim(k, surface0, &curve, tol)? {
                if let Some(uv1) = lifted_trim(k, surface1, &curve, tol)? {
                    return Ok(Some((curve, [uv0, uv1])));
                }
            }
        }
        if count >= MOST {
            return Ok(None);
        }
        count *= 2;
    }
}

/// Length of a bottom flank proved to be the minor arc of the supplied wall circle.
/// The complete trimmed curve must satisfy the circle's sphere identity and plane
/// identity to arithmetic rounding, with positive weights. Its control polygon
/// stays in the endpoints' open hemisphere and advances strictly along their
/// chord. Positive rational B-spline bases are variation diminishing, so that
/// ordered polygon excludes any retracing or extra turn. The angle and length
/// then follow from the two endpoints, rather than sampled curve lengths.
///
/// # Errors
/// Those of topology lookup, trimming, conversion and evaluation. `Ok(None)` when
/// any circle, hemisphere or monotonicity certificate is absent.
#[allow(clippy::too_many_arguments)]
pub fn circular_flank_length(
    k: &Kernel,
    target: &Brep,
    edge_id: EdgeId,
    center: Point3,
    radius: f64,
    normal: Vec3,
    tol: f64,
) -> Result<Option<f64>> {
    if !(finite(center)
        && finite(normal)
        && radius.is_finite()
        && radius > 0.0
        && tol.is_finite()
        && tol > 0.0)
    {
        return Ok(None);
    }
    let normal = normal.unitize()?;
    let Some(curve) = edge::curve(target, edge_id)? else {
        return Ok(None);
    };
    let interval = edge::interval(target, edge_id)?;
    let start = curve.evaluate_point(k, interval.min())?;
    let end = curve.evaluate_point(k, interval.max())?;
    let a = start - center;
    let b = end - center;
    let angle = crate::math::det::atan2(a.cross(b).length(), a.dot(b));
    if !(angle.is_finite() && angle > 0.0 && angle < core::f64::consts::PI) {
        return Ok(None);
    }
    let hemisphere = (a.unitize()? + b.unitize()?).unitize()?;
    let chord = (end - start).unitize()?;
    let Some(trimmed) = edge::create_trimmed_nurbs_curve(k, target, edge_id)? else {
        return Ok(None);
    };
    let Some(form) = trimmed.bspline_part(k)? else {
        return Ok(None);
    };
    if form.dim() != 3 {
        return Ok(None);
    }
    let Some(nurb) = form.nurb.as_ref() else {
        return Ok(None);
    };
    let (points, weights) = form.control_polygon()?;
    if points.len() < 2 || (!weights.is_empty() && weights.len() != points.len()) {
        return Ok(None);
    }
    if weights
        .iter()
        .any(|weight| !weight.is_finite() || *weight <= 0.0)
    {
        return Ok(None);
    }
    let mut previous: Option<(f64, f64)> = None;
    for &point in &points {
        if !finite(point) {
            return Ok(None);
        }
        let rounding = coordinate_roundoff(point, center);
        let relative = point - center;
        let progress = (point - start).dot(chord);
        if !rounding.is_finite()
            || relative.dot(normal).abs() > rounding
            || relative.dot(hemisphere) <= rounding
        {
            return Ok(None);
        }
        if let Some((before, before_rounding)) = previous {
            if progress - before <= rounding + before_rounding {
                return Ok(None);
            }
        }
        previous = Some((progress, rounding));
    }
    let homogeneous: Vec<[f64; 4]> = nurb
        .cpts()
        .iter()
        .map(|point| {
            [
                point.x,
                point.y,
                point.z,
                if weights.is_empty() { 1.0 } else { point.w },
            ]
        })
        .collect();
    let record = RecordCurve::RationalSpline {
        knots: nurb.knots().to_vec(),
        homogeneous,
    };
    // Zero geometric allowance: this is an identity check with only the sphere
    // certificate's own arithmetic rounding, not a wider circle-fitting tolerance.
    if curve_on_sphere(&record, center.to_array(), radius, 0.0).is_err() {
        return Ok(None);
    }
    let length = radius * angle;
    Ok((length.is_finite() && length > 0.0).then_some(length))
}
