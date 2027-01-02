//! Ellipses and circles (`SmEllipse`): the analytic curve `O + rx cos(s) X + ry sin(s)
//! Y` over an angular (STEP) domain in degrees, kept together with its rational
//! quadratic B-spline and the polar conversion table between the two
//! parameterisations (`SmPolarConversion`).
//!
//! Upstream: `source/SMLib/src/SmEllipse.cpp`, `source/SMLib/inc/SmEllipse.h`.
//! The file is split over several plan units (`curve.ellipse_p1`, `_p2`); each lives
//! in its own submodule (`p1` also ports `SmCircle`: `source/SMLib/src/SmCircle.cpp`,
//! `source/SMLib/inc/SmCircle.h`) and adds methods to [`Ellipse`] and [`PolarConversion`].

pub mod p1;
pub mod p2;

pub use p1::CIRCLE_CLASS_TYPE;
pub use p2::{
    Ellipse, EllipseCanonical, EllipseIntersection, EllipseOptions, EllipseStartPlanePoint,
    PolarConversion,
};

use crate::curve::curve::{Curve, CurveKind};
use crate::geom::tol::coincidence_reach_3d;
use crate::kernel::Kernel;
use crate::math::Point3;
use crate::nurbs::math::gamma;

/// The radial bounds about a point or an analytic ellipse's center.
#[derive(Clone, Copy)]
pub(crate) struct RadialSupport {
    center: Point3,
    lower: f64,
    upper: f64,
}

impl RadialSupport {
    /// A point has zero radial extent.
    pub(crate) fn point(center: Point3) -> Self {
        Self {
            center,
            lower: 0.0,
            upper: 0.0,
        }
    }

    /// A genuine 3D ellipse stays between its two semi-axis radii at every angle.
    pub(crate) fn curve(curve: &Curve) -> Option<Self> {
        let CurveKind::Ellipse(ellipse) = curve.kind() else {
            return None;
        };
        if curve.dim() != 3 {
            return None;
        }
        let (x, y) = (ellipse.position().x_axis(), ellipse.position().y_axis());
        // Three-product dot products read orthonormality to rounding. The shared
        // coincidence reach covers the resulting radial uncertainty at this scale.
        if ![x.dot(x) - 1.0, y.dot(y) - 1.0, x.dot(y)]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= gamma(4))
        {
            return None;
        }
        let (rx, ry) = (ellipse.x_radius().abs(), ellipse.y_radius().abs());
        if !rx.is_finite() || !ry.is_finite() {
            return None;
        }
        Some(Self {
            center: ellipse.position().origin(),
            lower: rx.min(ry),
            upper: rx.max(ry),
        })
    }

    /// Proves separation past coincidence. Triangle inequalities hold for every arc trim
    /// and orientation. Nonfinite inputs or intermediate values give no separation proof.
    pub(crate) fn disjoint(self, k: &Kernel, zone: f64, other: Self, other_zone: f64) -> bool {
        self.gap(other).is_some_and(|(gap, size)| {
            [zone, other_zone]
                .iter()
                .all(|z| z.is_finite() && *z >= 0.0)
                && gap > coincidence_reach_3d(k, zone, other_zone, size)
        })
    }

    /// Bounds radial separation at a shared centre. The frame check in [`Self::curve`]
    /// bounds the two unit-length errors and their dot product. Their combined effect on
    /// radius, including the dot products' rounding and the subtraction, fits within
    /// `gamma(32)` of the larger radius. This bound applies throughout both arc trims.
    pub(crate) fn concentric_separation(self, other: Self) -> Option<(f64, f64)> {
        let center = self.center;
        if center != other.center
            || ![center.x, center.y, center.z]
                .into_iter()
                .all(f64::is_finite)
        {
            return None;
        }
        let size = self.upper.max(other.upper);
        let separation =
            (self.lower - other.upper).max(other.lower - self.upper) - gamma(32) * size;
        (separation.is_normal() && separation > 0.0).then_some((separation, size))
    }

    fn gap(self, other: Self) -> Option<(f64, f64)> {
        let (a, b) = (self.center, other.center);
        if ![a.x, a.y, a.z, b.x, b.y, b.z].iter().all(|v| v.is_finite()) {
            return None;
        }
        let distance = a.distance(b);
        let gaps = [
            distance - self.upper - other.upper,
            self.lower - other.upper - distance,
            other.lower - self.upper - distance,
        ];
        let size = a.max_dimension().max(b.max_dimension()) + self.upper.max(other.upper);
        if !size.is_finite() || !gaps.iter().all(|v| v.is_finite()) {
            return None;
        }
        Some((gaps.into_iter().fold(f64::NEG_INFINITY, f64::max), size))
    }
}

/// A proposed circular support, checked against every rational segment. Recognition
/// supplies only the proposal; implicit Bernstein residuals bound its error.
struct CircularSupport {
    centre: Point3,
    radius: f64,
    x: Point3,
    y: Point3,
    error: f64,
}

/// A failed recognition is no evidence; it must not refuse an existing construction.
fn circular_support(k: &Kernel, curve: &Curve) -> crate::error::Result<Option<CircularSupport>> {
    use crate::surface::implicit::{Implicit, curve_distance_bound};

    let read = || -> crate::error::Result<Option<CircularSupport>> {
        if !matches!(curve.kind(), CurveKind::Ellipse(_) | CurveKind::BSpline(_))
            || curve.dim() != 3
            || curve.degree()? != 2
            || !curve.is_rational()?
        {
            return Ok(None);
        }
        let Some(circle) = Ellipse::is_nurb_curve_circle(k, curve, None)? else {
            return Ok(None);
        };
        let (centre, radius, x, y) = (
            circle.position().origin(),
            circle.x_radius(),
            circle.position().x_axis(),
            circle.position().y_axis(),
        );
        let framed = [x.dot(x) - 1.0, y.dot(y) - 1.0, x.dot(y)]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= gamma(4));
        if !(radius.is_finite() && radius > 0.0 && framed) {
            return Ok(None);
        }
        let plane = Implicit::Plane {
            origin: centre,
            normal: x.cross(y),
        };
        // Use the radial cylinder bound, which divides the implicit residual
        // by a positive radius floor. A square-root sphere bound would lose
        // half the significant digits needed to distinguish a thin lens.
        let cylinder = Implicit::Cone {
            origin: centre,
            axis: x.cross(y),
            radius,
            tan_angle: 0.0,
        };
        let (Some(height), Some(radial)) = (
            curve_distance_bound(circle.base(), &plane, [0.0; 2])?,
            curve_distance_bound(circle.base(), &cylinder, [0.0; 2])?,
        ) else {
            return Ok(None);
        };
        // Projecting into the plane moves a point by at most height; its radial
        // error there is at most radial + height. Include the frame's rounding
        // (the orthonormality residuals above) in the circular support's tube.
        let error = (radial + 2.0 * height + gamma(32) * radius) * (1.0 + gamma(4));
        Ok(error.is_finite().then_some(CircularSupport {
            centre,
            radius,
            x,
            y,
            error,
        }))
    };
    match read() {
        Err(e) if !e.is_cancelled() => Ok(None),
        result => result,
    }
}

/// Whether a circular support crosses a sphere, with two roots farther apart
/// than the caller's existing length tolerance. A curve trim may contain only one
/// root, or neither; the proof says its support is not a coincident circle.
///
/// On the nominal circle the sphere residual is `A + B cos(t-phi)`, where
/// `A = |C-O|^2 + r^2 - R^2` and `B^2 = 4 r^2 ((C-O).X)^2 + 4 r^2 ((C-O).Y)^2`.
/// Moving the circle by its certified error `e` changes that residual by at most
/// `E = e (2 (|C-O|+r) + e)`. Thus `B^2 > (|A|+E)^2` proves both signs despite
/// all support errors. The half-chord squared is at least
/// `r^2 (1-(|A|+E)^2/B^2)`; require it above `(tol+e)^2` so the
/// displacement of the actual roots counts too. All arithmetic is enclosed.
fn support_crosses_sphere(s: &CircularSupport, centre: Point3, radius: f64, tol: f64) -> bool {
    use crate::blend::fillet_section::interval::Ivl;

    let d = [
        Ivl::from(s.centre.x) - Ivl::from(centre.x),
        Ivl::from(s.centre.y) - Ivl::from(centre.y),
        Ivl::from(s.centre.z) - Ivl::from(centre.z),
    ];
    let dot = |v: Point3| {
        let [dx, dy, dz] = d;
        dx * Ivl::from(v.x) + dy * Ivl::from(v.y) + dz * Ivl::from(v.z)
    };
    let [dx, dy, dz] = d;
    let r = Ivl::from(s.radius);
    let big_r = Ivl::from(radius);
    let a = dx * dx + dy * dy + dz * dz + r * r - big_r * big_r;
    let x = dot(s.x);
    let y = dot(s.y);
    let b2 = Ivl::from(4.0) * r * r * (x * x + y * y);
    // The 1-norm encloses the centre distance without a square root.
    let reach = Ivl::from(dx.lo.abs().max(dx.hi.abs()))
        + Ivl::from(dy.lo.abs().max(dy.hi.abs()))
        + Ivl::from(dz.lo.abs().max(dz.hi.abs()))
        + r;
    let e = Ivl::from(s.error);
    let residual_error = e * (Ivl::from(2.0) * reach + e);
    let magnitude = Ivl::from(a.lo.abs().max(a.hi.abs())) + residual_error;
    let margin = b2 - magnitude * magnitude;
    // A root on the actual curve can move by e from its nominal support.
    let t = Ivl::from(tol) + e;
    radius.is_finite()
        && radius > 0.0
        && tol.is_finite()
        && tol >= 0.0
        && margin.lo > 0.0
        && (r * r * margin / b2 - t * t).lo > 0.0
}

/// A certified circular curve whose support crosses the sphere cannot be replaced
/// by a coincident range, even when the whole circle lies in the fitting band.
pub(crate) fn circle_crosses_sphere(
    k: &Kernel,
    curve: &Curve,
    centre: Point3,
    radius: f64,
    tol: f64,
) -> crate::error::Result<bool> {
    Ok(
        circular_support(k, curve)?
            .is_some_and(|s| support_crosses_sphere(&s, centre, radius, tol)),
    )
}

/// Two certified circular supports in one plane, crossing in two resolved places,
/// are distinct boundary branches. A Hausdorff distance below a fit tolerance
/// does not make their arcs one edge. Noncircular pairs keep the existing policy.
pub(crate) fn circle_supports_cross(
    k: &Kernel,
    first: &Curve,
    second: &Curve,
    tol: f64,
) -> crate::error::Result<bool> {
    use crate::surface::implicit::{Implicit, curve_lies_on};

    let (Some(a), Some(b)) = (circular_support(k, first)?, circular_support(k, second)?) else {
        return Ok(false);
    };
    let plane = Implicit::Plane {
        origin: a.centre,
        normal: a.x.cross(a.y),
    };
    let base = match second.kind() {
        CurveKind::Ellipse(e) => e.base(),
        CurveKind::BSpline(b) => b,
        _ => return Ok(false),
    };
    let coplanar = match curve_lies_on(base, &plane) {
        Ok(on) => on,
        Err(e) if e.is_cancelled() => return Err(e),
        Err(_) => false,
    };
    // Both supports' errors count. The second curve is within b.error of its
    // circle, so inflate the first support's error by the same amount.
    let combined = CircularSupport {
        error: (a.error + b.error) * (1.0 + gamma(2)),
        ..a
    };
    Ok(coplanar && support_crosses_sphere(&combined, b.centre, b.radius, tol))
}
