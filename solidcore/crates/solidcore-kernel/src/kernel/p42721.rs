//! Temporary print-only instrumentation for one logged run of the cone/ball probe.
//! No global state: the test owns this record and ContactReadings carries it to kernels.
use core::fmt;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::Kernel;
use crate::geom::extent2d::Extent2d;
use crate::math::{Point2, Point3};
use crate::nurbs::knots::Side;
use crate::surface::surface::Surface;

/// A bounded log for one case. Twelve cases emit fewer than 19,300 diagnostic lines, including cap markers.
pub struct Probe {
    case: &'static str,
    lines: AtomicU64,
    attempt: AtomicU64,
    first_loop: AtomicBool,
}

impl fmt::Debug for Probe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Probe").field("case", &self.case).finish_non_exhaustive()
    }
}

impl Probe {
    /// The caller supplies the case label and keeps the record alive for that case only.
    #[must_use]
    pub const fn new(case: &'static str) -> Self {
        Self {
            case,
            lines: AtomicU64::new(0),
            attempt: AtomicU64::new(0),
            first_loop: AtomicBool::new(false),
        }
    }

    /// Label a new pairwise boolean attempt, including retries within an API call.
    pub fn begin_attempt(&self) {
        self.attempt.fetch_add(1, Ordering::Relaxed);
        self.first_loop.store(false, Ordering::Relaxed);
    }

    /// First failing junction in this pairwise attempt (later failures are redundant).
    pub fn first_loop(&self) -> bool {
        !self.first_loop.swap(true, Ordering::Relaxed)
    }

    /// Print a bounded record. The last 500 lines are reserved for attempts and loop failures.
    #[allow(clippy::print_stderr)] // explicitly requested temporary diagnostic, never enabled by default
    pub fn emit(&self, important: bool, args: fmt::Arguments<'_>) {
        let limit = if important { 1600 } else { 1100 };
        if self.lines.load(Ordering::Relaxed) >= limit {
            return;
        }
        // Error descriptions may contain newlines: prefix and count each physical line.
        for text in args.to_string().lines() {
            let line = self.lines.fetch_add(1, Ordering::Relaxed);
            if line >= limit {
                break;
            }
            eprintln!("P42721 case={} attempt={} {}", self.case, self.attempt.load(Ordering::Relaxed), text);
            if line + 1 == limit {
                eprintln!("P42721 case={} attempt={} log-limit={} important={important}", self.case, self.attempt.load(Ordering::Relaxed), limit);
            }
        }
    }
}

/// Float lists always use seventeen digits after the decimal in scientific notation.
pub struct Floats<const N: usize>(pub [f64; N]);
impl<const N: usize> fmt::Display for Floats<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[")?;
        for (i, x) in self.0.iter().enumerate() {
            if i != 0 {
                write!(f, ",")?;
            }
            write!(f, "{x:.17e}")?;
        }
        write!(f, "]")
    }
}

/// A UV pair at full diagnostic precision.
pub fn uv(p: Point2) -> Floats<2> {
    Floats([p.x, p.y])
}
/// A model-space point at full diagnostic precision.
pub fn xyz(p: Point3) -> Floats<3> {
    Floats([p.x, p.y, p.z])
}
/// Domain bounds as u-min, v-min, u-max, v-max.
pub fn domain(d: &Extent2d) -> Floats<4> {
    Floats([d.u_min(), d.v_min(), d.u_max(), d.v_max()])
}

/// Extra evaluations are diagnostic only: their errors are printed, never propagated.
/// Raw simple derivatives use the same evaluator and flags as is_singularity_with_poles.
pub fn endpoint(k: &Kernel, surface: &Surface, label: &str, at: Point2, point: Point3) {
    let Some(log) = k.contact_readings().probe_42721() else {
        return;
    };
    match surface.evaluate_simple(k, at, 1, 1,
        crate::nurbs::b_spline_surface_n_lib::p2::EvaluateFlags {
            u_side: Side::Left, v_side: Side::Left, only_upper_half: true, non_zero_tangents: false }) {
        Ok(m) => {
            let su = m.get(1).and_then(|r| r.first());
            let sv = m.first().and_then(|r| r.get(1));
            if let (Some(su), Some(sv), Ok(d)) = (su, sv, surface.natural_uv_domain_with_nurb(k)) {
                log.emit(true, format_args!("endpoint={label} uv={} Su2={:.17e} Sv2={:.17e} scaled-speeds={} absolute-gate={:.17e}",
                    uv(at), su.length_squared(), sv.length_squared(),
                    Floats([su.length() * d.x_length(), sv.length() * d.y_length()]), crate::math::EFF_ZERO_SQRT));
            }
        }
        Err(e) => log.emit(true, format_args!("endpoint={label} derivative-error={e}")),
    }
    match surface.get_singularities(k, true, false) {
        Ok(s) => {
            log.emit(true, format_args!("endpoint={label} pole-sides={}", s.singular));
            if let Some(poles) = s.pole_points {
                for (side, pole) in [1_u32, 2, 4, 8].into_iter().zip(poles) {
                    if s.singular & side != 0 {
                        log.emit(true, format_args!("endpoint={label} pole-side={side} pole={} distance={:.17e}", xyz(pole), point.distance(pole)));
                    }
                }
            }
        }
        Err(e) => log.emit(true, format_args!("endpoint={label} poles-error={e}")),
    }
}

/// Record endpoints of a trim without assuming evaluation succeeds.
pub fn trim(k: &Kernel, curve: &crate::curve::curve::Curve, label: &str) {
    let Some(log) = k.contact_readings().probe_42721() else {
        return;
    };
    match curve.ends(k) {
        Ok(ends) => log.emit(false, format_args!("trim-ends source={label} start-uv={} end-uv={}", xyz(ends.start), xyz(ends.end))),
        Err(e) => log.emit(false, format_args!("trim-ends source={label} error={e}")),
    }
}
