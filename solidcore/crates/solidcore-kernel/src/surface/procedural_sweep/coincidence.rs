//! Coincidence of screw definitions, independently of their nets' angular stations.
//!
//! A radial line at constant axial height sweeps a right helicoid. Its invariants are
//! the axis, pitch and `height - pitch * angle / TAU` modulo one pitch. Comparing
//! these invariants avoids intersecting the axial interpolation errors of two nets.
//! Only overlap is answered here; whole-domain equality remains the caller's job.
//! No subdivision, sampling or tolerance enlargement is involved.
//!
//! Not upstream. No recursion. A recognised profile has two poles; its mapped
//! domain is read at its four corners, with cancellation checked by the caller.

use crate::error::Result;
use crate::kernel::Kernel;
use crate::math::{det, Point2, Point3, Vec3};
use crate::surface::surface::Surface;
use std::f64::consts::TAU;

/// A radial generating segment and the angular interval its surface actually uses.
struct Helicoid {
    point: Point3,
    radial: Vec3,
    radii: [f64; 2],
    angles: [f64; 2],
    rounding: f64,
}

/// Read the right-helicoid class from a straight profile, including a reversed or
/// swapped surface's parameter map. Offset and radial-law walls are not this class.
fn helicoid(k: &Kernel, surface: &Surface, tol: f64) -> Result<Option<Helicoid>> {
    let Some(sweep) = surface.kept_sweep() else {
        return Ok(None);
    };
    let Some(motion) = sweep.screw() else {
        return Ok(None);
    };
    if !motion.has_zero_radial_displacement() || sweep.normal_offset_source().is_some() {
        return Ok(None);
    }
    let Some(source) = sweep.affine_screw_source()? else {
        return Ok(None);
    };
    // Reuse the construction's forward rounding certificate, not its net's
    // interpolation-error bound. No geometric tolerance is raised here.
    let rounding = sweep.floor()?;
    let within_tolerance = rounding.is_finite() && rounding <= tol.abs();
    if !within_tolerance {
        return Ok(None);
    }
    let [a, b] = source.points;
    let axis = motion.axis();
    if (b - a).dot(axis).abs() > rounding {
        return Ok(None);
    }
    let from = a - motion.origin();
    let radial = from - axis * from.dot(axis);
    let radius = radial.length();
    if !radius.is_finite() || radius <= rounding {
        return Ok(None);
    }
    let direction = radial * (1.0 / radius);
    let end = b - motion.origin();
    let end_radial = end - axis * end.dot(axis);
    let end_radius = end_radial.dot(direction);
    if end_radius <= rounding
        || (end_radial - direction * end_radius).length() > rounding
        || (end_radius - radius).abs() <= rounding
    {
        return Ok(None);
    }
    let domain = surface.natural_uv_domain_with_nurb(k)?;
    let mut low = Point2::new(f64::INFINITY, f64::INFINITY);
    let mut high = Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for u in [domain.u_interval().min(), domain.u_interval().max()] {
        for v in [domain.v_interval().min(), domain.v_interval().max()] {
            let p = sweep.definition_parameters(Point2::new(u, v));
            low.x = low.x.min(p.x);
            low.y = low.y.min(p.y);
            high.x = high.x.max(p.x);
            high.y = high.y.max(p.y);
        }
    }
    let [w0, w1] = source.parameters;
    let r0 = radius + (end_radius - radius) * (low.x - w0) / (w1 - w0);
    let r1 = radius + (end_radius - radius) * (high.x - w0) / (w1 - w0);
    Ok(Some(Helicoid {
        point: a,
        radial: direction,
        radii: [r0.min(r1), r0.max(r1)],
        angles: [sweep.turn_at(low.y).0, sweep.turn_at(high.y).0],
        rounding,
    }))
}

/// Compare overlapping right-helicoid definitions to construction rounding. The
/// caller's tolerance is only an upper bound on that rounding, never a new band
/// for accepting distinct screw surfaces. Unrecognised pairs keep the usual check.
///
/// # Errors
/// Those of reading the retained profile, its rounding floor and the surface domain.
pub(crate) fn same_helicoid(k: &Kernel, a: &Surface, b: &Surface, tol: f64) -> Result<bool> {
    let (Some(sa), Some(sb)) = (a.kept_sweep(), b.kept_sweep()) else {
        return Ok(false);
    };
    let (Some(ma), Some(mb)) = (sa.screw(), sb.screw()) else {
        return Ok(false);
    };
    // Identical unit directions and the same axis line: no angular tolerance.
    if ma.axis() != mb.axis()
        || ma.pitch() != mb.pitch()
        || (mb.origin() - ma.origin()).cross(ma.axis()) != Vec3::ZERO
    {
        return Ok(false);
    }
    let (Some(a), Some(b)) = (helicoid(k, a, tol)?, helicoid(k, b, tol)?) else {
        return Ok(false);
    };
    let rounding = a.rounding + b.rounding;
    let within_tolerance = rounding.is_finite() && rounding <= tol.abs();
    // A phase remainder must identify one pitch translate, not several.
    let pitch_resolved = ma.pitch().abs() > 2.0 * rounding;
    if !within_tolerance || !pitch_resolved {
        return Ok(false);
    }
    let height = (b.point - a.point).dot(ma.axis());
    let angle = det::atan2(
        ma.axis().dot(a.radial.cross(b.radial)),
        a.radial.dot(b.radial),
    );
    let phase = height - ma.pitch() * angle / TAU;
    let turns = (phase / ma.pitch()).round();
    eprintln!("DIAG screw phase={phase} turns={turns} rounding={rounding}");
    if (phase - ma.pitch() * turns).abs() > rounding {
        return Ok(false);
    }
    let shift = angle + TAU * turns;
    // Contact at a rim is not an open patch. Require the overlap to survive
    // both ends' rounding, expressed in radians for the angular interval.
    let radial_overlap = a.radii[1].min(b.radii[1]) - a.radii[0].max(b.radii[0]) > 2.0 * rounding;
    let angular_overlap = a.angles[1].min(b.angles[1] + shift)
        - a.angles[0].max(b.angles[0] + shift)
        > 2.0 * rounding * TAU / ma.pitch().abs();
    Ok(radial_overlap && angular_overlap)
}
