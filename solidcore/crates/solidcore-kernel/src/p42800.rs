//! Print-only instrumentation for the single elbow/rod diagnostic run.
//! No algorithm reads this state. Disabled unless the probe lends a trace to its kernel.
#![allow(clippy::disallowed_methods)]

use std::fmt::{Arguments, Display, Formatter};
use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

use crate::curve::curve::Curve;
use crate::kernel::Kernel;
use crate::math::Point3;
use crate::surface::implicit::AnalyticSupport;
use crate::surface::surface::Surface;

#[derive(Debug, Clone)]
struct State {
    active: bool,
    details: usize,
    firsts: std::collections::BTreeSet<&'static str>,
    case: String,
    pair: String,
    undo: Point3,
    major: f64,
    minor: f64,
    h: f64,
}

/// Shared print budget for all 21 operations, including any kernel metadata views.
#[derive(Debug)]
pub struct Trace(Mutex<State>, Arc<Mutex<usize>>);

impl Default for Trace {
    fn default() -> Self {
        Self(Mutex::new(State {
            active: true,
            details: 0,
            firsts: std::collections::BTreeSet::new(),
            case: String::new(),
            pair: String::new(),
            undo: Point3::ZERO,
            major: 0.0,
            minor: 0.0,
            h: 0.0,
        }), Arc::new(Mutex::new(0)))
    }
}

impl Trace {
    /// A worker keeps its own face-pair/translation context while all kernels
    /// debit the same whole-run print budget.
    pub(crate) fn view(&self) -> Self {
        Self(Mutex::new(self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()), Arc::clone(&self.1))
    }

    /// Labels the next operation; this changes only diagnostic state.
    pub fn case(&self, name: &str, major: f64, minor: f64, h: f64) {
        let mut s = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        s.active = true;
        s.case = name.to_owned();
        s.pair.clear();
        s.undo = Point3::ZERO;
        s.major = major;
        s.minor = minor;
        s.h = h;
        s.details = 0;
        s.firsts.clear();
    }
}

/// Every attempted print goes through here; no I/O failure can refuse a boolean.
pub(crate) fn event(k: &Kernel, detail: bool, args: Arguments<'_>) {
    let Some(trace) = &k.p42800 else { return };
    let mut s = trace.0.lock().unwrap_or_else(PoisonError::into_inner);
    if !s.active { return; }
    let mut lines = trace.1.lock().unwrap_or_else(PoisonError::into_inner);
    // At most 18,001 diagnostic lines plus the probe's own case markers.
    if detail {
        s.details += 1;
        if s.details > 120 {
            if s.details == 121 && *lines < 18000 {
                *lines += 1;
                let _ = writeln!(std::io::stderr().lock(),
                    "P42800 case={} pair={} phase=detail-budget limit=120", s.case, s.pair);
            }
            return;
        }
    }
    for line in args.to_string().lines() {
        if *lines >= 18000 { return; }
        *lines += 1;
        let _ = writeln!(std::io::stderr().lock(), "P42800 case={} pair={} {}", s.case, s.pair, line);
        if *lines == 18000 {
            let _ = writeln!(std::io::stderr().lock(), "P42800 phase=trace-budget limit=18000");
        }
    }
}

/// Coordinates are printed as fields, never via a type's Debug implementation.
pub(crate) struct Xyz(Point3);
impl Display for Xyz {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "({:.17e},{:.17e},{:.17e})", self.0.x, self.0.y, self.0.z)
    }
}

pub(crate) fn raw(p: Point3) -> Xyz { Xyz(p) }
pub(crate) fn xyz(k: &Kernel, p: Point3) -> Xyz {
    let undo = k.p42800.as_ref().map_or(Point3::ZERO, |t| {
        t.0.lock().unwrap_or_else(PoisonError::into_inner).undo
    });
    Xyz(p + undo)
}

/// The issue's torus centre is zero. Its current centre therefore records exactly the
/// boolean's translation, without relying on the sizes used to choose that translation.
pub(crate) fn pair(k: &Kernel, name: String, a: &Surface, b: &Surface) {
    let Some(trace) = &k.p42800 else { return };
    {
        let mut s = trace.0.lock().unwrap_or_else(PoisonError::into_inner);
        s.pair = name;
        s.details = 0;
        s.firsts.clear();
        s.active = matches!(AnalyticSupport::of(a), Some(AnalyticSupport::Torus { .. }))
            || matches!(AnalyticSupport::of(b), Some(AnalyticSupport::Torus { .. }));
        for support in [AnalyticSupport::of(a), AnalyticSupport::of(b)] {
            if let Some(AnalyticSupport::Torus { placement, .. }) = support {
                s.undo = -placement.origin();
            }
        }
    }
    for (side, surface) in [(0, a), (1, b)] {
        match AnalyticSupport::of(surface) {
            Some(AnalyticSupport::Torus { placement, major_radius, minor_radius }) => {
                crate::p42800!(k, "phase=pair side={} support=torus centre={} axis={} R={:.17e} r={:.17e} undo={}",
                    side, raw(placement.origin()), raw(placement.z_axis()), major_radius, minor_radius,
                    xyz(k, Point3::ZERO));
            }
            Some(AnalyticSupport::Cylinder { placement, radius }) => {
                crate::p42800!(k, "phase=pair side={} support=cylinder origin={} axis={} r={:.17e}",
                    side, xyz(k, placement.origin()), raw(placement.z_axis()), radius);
            }
            Some(AnalyticSupport::Plane { placement, .. }) => {
                crate::p42800!(k, "phase=pair side={} support=plane origin={} normal={}",
                    side, xyz(k, placement.origin()), raw(placement.z_axis()));
            }
            _ => { crate::p42800!(k, "phase=pair side={} support=other", side); }
        }
    }
}

/// Each knot and each endpoint is evaluated, with 32 subintervals PER knot span.
/// Maxima are measured witnesses, not a certified enclosure or a new SSI predicate.
/// `arch_distance` compares at the same axial coordinate; `rim_distance` is the
/// exact distance to the common circle. Both are printed so the label cannot hide
/// a tail that switched factor. Cap distances compare both exact plane branches.
pub(crate) fn curve(k: &Kernel, phase: &str, id: usize, label: &str, curve: &Curve) {
    let Some(trace) = &k.p42800 else { return };
    if !active(k) { return; }
    let (undo, major, minor, h) = {
        let s = trace.0.lock().unwrap_or_else(PoisonError::into_inner);
        (s.undo, s.major, s.minor, s.h)
    };
    // Extra evaluations must not spend the call's fuel, warm its memos or add to
    // its work counters. Use a fresh observer with the same numeric settings.
    let mut observer = Kernel::new(&crate::kernel::KernelOptions {
        tolerances: k.tolerances,
        seed: k.seed,
    });
    observer.fixes = k.fixes;
    observer.certify_geometry = k.certify_geometry;
    observer.p42800 = k.p42800.clone();
    let k = &observer;
    let ivl = curve.natural_interval();
    let mut knots = vec![ivl.min(), ivl.max()];
    match curve.knots(k, Some(&ivl)) {
        Ok((found, _)) => knots.extend(found.into_iter().filter(|t| *t >= ivl.min() && *t <= ivl.max())),
        Err(e) => { crate::p42800!(k, "phase={} curve={} knots-error={}", phase, id, e); }
    }
    knots.sort_by(f64::total_cmp);
    knots.dedup();
    let mut rim = 0.0_f64;
    let mut arch = 0.0_f64;
    let mut cap_outer = 0.0_f64;
    let mut cap_inner = 0.0_f64;
    let mut factor = 0.0_f64;
    let mut wall = 0.0_f64;
    let mut ylo = f64::INFINITY;
    let mut yhi = f64::NEG_INFINITY;
    let mut worst = Point3::ZERO;
    let mut errors = 0usize;
    for span in knots.windows(2) {
        let [lo, hi] = span else { continue };
        let (lo, hi) = (*lo, *hi);
        for i in 0..=32 {
            let t = lo + (hi - lo) * f64::from(i) / 32.0;
            match curve.evaluate_point(k, t) {
                Ok(p) => {
                    let p = p + undo;
                    let a = p.y * p.y / (4.0 * major);
                    let z = ((minor - a) * (minor + a)).max(0.0).sqrt().copysign(p.z);
                    let d = p.distance(Point3::new(major - a, p.y, z));
                    if d > arch { arch = d; worst = p; }
                    rim = rim.max(p.y.hypot((p.x - major).hypot(p.z) - minor));
                    factor = factor.max((p.x - major + a).abs());
                    wall = wall.max(((p.x-major).hypot(p.z)-minor).abs());
                    let w = ((minor-p.z)*(minor+p.z)).max(0.0).sqrt();
                    let outer = ((major+w)*(major+w)-h*h).max(0.0).sqrt();
                    let inner = ((major-w)*(major-w)-h*h).max(0.0).sqrt();
                    cap_outer = cap_outer.max((p.x-outer).hypot(p.y-h));
                    cap_inner = cap_inner.max((p.x-inner).hypot(p.y-h));
                    ylo = ylo.min(p.y); yhi = yhi.max(p.y);
                }
                Err(_) => errors += 1,
            }
        }
    }
    crate::p42800!(k, "phase={} curve={} type={} geometry={} interval=({:.17e},{:.17e}) knots={} samples-per-span=33 arch_distance_max_sampled={:.17e} arch_worst={} rim_distance_max_sampled={:.17e} cap_outer_distance_max_sampled={:.17e} cap_inner_distance_max_sampled={:.17e} arch_factor_max={:.17e} wall_gap_max={:.17e} y_range=({:.17e},{:.17e}) eval_errors={}",
        phase, id, label, curve.kind().name(), ivl.min(), ivl.max(), knots.len(), arch, raw(worst), rim,
        cap_outer, cap_inner, factor, wall, ylo, yhi, errors);
    // A single line per curve contains ALL knot/end witnesses; avoid a per-step log.
    let mut witnesses = String::new();
    use std::fmt::Write as _;
    for t in knots {
        match curve.evaluate_point(k, t) {
            Ok(p) => { let _ = write!(witnesses, " t={:.17e}:{}", t, raw(p + undo)); }
            Err(e) => { let _ = write!(witnesses, " t={:.17e}:error={}", t, e); }
        }
    }
    crate::p42800!(k, "phase={} curve={} endpoints-and-knots{}", phase, id, witnesses);
}

/// Formatting is lazy when tracing is disabled; print state is never a decision input.
#[macro_export]
macro_rules! p42800 {
    (detail $k:expr, $($arg:tt)*) => {
        if $crate::p42800::active($k) { $crate::p42800::event($k, true, format_args!($($arg)*)); }
    };
    ($k:expr, $($arg:tt)*) => {
        if $crate::p42800::active($k) { $crate::p42800::event($k, false, format_args!($($arg)*)); }
    };
}

pub(crate) fn classes(
    k: &Kernel,
    phase: &str,
    curve: usize,
    cc: &crate::intersect::curve_class::CurveClassification<crate::topology::face::p3::IntersectObject>,
) {
    if k.p42800.is_none() { return; }
    for (i, part) in cc.intervals().iter().enumerate() {
        crate::p42800!(k, "phase={} curve={} interval={} range=({:.17e},{:.17e}) start={:?} mid={:?} end={:?}",
            phase, curve, i, part.interval.min(), part.interval.max(),
            part.start.point_class(), part.mid.point_class(), part.end.point_class());
        for (which, p) in [("start", &part.start), ("end", &part.end)] {
            crate::p42800!(k, "phase={} curve={} interval={} end={} object={:?} pre_snap={:.17e} t={:.17e} src_tol={:.17e} sss={} sss_point={}",
                phase, curve, i, which, p.object(), p.pre_snap_param(), p.t_param(), p.src_zone_tol_3d(),
                p.sss_point_flag(), xyz(k, p.sss_point()));
        }
    }
}

pub(crate) fn uv_curve(k: &Kernel, phase: &str, id: usize, curve: &Curve) {
    if k.p42800.is_none() { return; }
    let mut observer = Kernel::new(&crate::kernel::KernelOptions { tolerances: k.tolerances, seed: k.seed });
    observer.fixes = k.fixes;
    observer.certify_geometry = k.certify_geometry;
    let ivl = curve.natural_interval();
    for (which, t) in [("start", ivl.min()), ("end", ivl.max())] {
        match curve.evaluate_point(&observer, t) {
            Ok(p) => { crate::p42800!(k, "phase={} curve={} end={} t={:.17e} uv=({:.17e},{:.17e})", phase, id, which, t, p.x, p.y); }
            Err(e) => { crate::p42800!(k, "phase={} curve={} end={} error={}", phase, id, which, e); }
        }
    }
}

pub(crate) fn topology_phase(k: &Kernel, phase: &str) {
    if let Some(t) = &k.p42800 {
        let mut s = t.0.lock().unwrap_or_else(PoisonError::into_inner);
        s.pair = phase.to_owned();
        s.active = true;
    }
}

pub(crate) fn support(k: &Kernel, surface: &Surface) {
    match AnalyticSupport::of(surface) {
        Some(AnalyticSupport::Torus { placement, major_radius, minor_radius }) => {
            crate::p42800!(k, "phase=support type=torus origin={} axis={} R={:.17e} r={:.17e}", xyz(k, placement.origin()), raw(placement.z_axis()), major_radius, minor_radius);
        }
        Some(AnalyticSupport::Cylinder { placement, radius }) => {
            crate::p42800!(k, "phase=support type=cylinder origin={} axis={} r={:.17e}", xyz(k, placement.origin()), raw(placement.z_axis()), radius);
        }
        Some(AnalyticSupport::Plane { placement, .. }) => {
            crate::p42800!(k, "phase=support type=plane origin={} normal={}", xyz(k, placement.origin()), raw(placement.z_axis()));
        }
        _ => { crate::p42800!(k, "phase=support type=other"); }
    }
}

pub(crate) fn proto<O: crate::intersect::point_class::ClassObject>(
    k: &Kernel,
    phase: &str,
    mgr: &crate::topology::proto_topology::p1::ProtoTopologyManager<O>,
    geometry: &impl crate::intersect::point_class::ClassGeometry<O>,
) {
    if k.p42800.is_none() { return; }
    let entity = |o: Option<O>| o.and_then(|o| geometry.topology_entity(o).map(|(_, e)| e));
    for &id in mgr.proto_vertices() {
        if let Some(v) = mgr.proto_vertex(id) {
            if !near_event(k, v.position()) { continue; }
            crate::p42800!(k, "phase={} pv={:?} point={} tol={:.17e} incident={:?}", phase, id, xyz(k, v.position()), v.tolerance(k), v.proto_edges());
            for &vd in v.vertex_definitions() {
                if let Some(d) = mgr.vertex_def(vd) {
                    let a = d.brep_point_classif(1); let b = d.brep_point_classif(2);
                    crate::p42800!(k, "phase={} pv={:?} vd={:?} point={} gap={:.17e} class1={:?} class2={:?} object1={:?} object2={:?} final1={:?} final2={:?}", phase, id, vd, xyz(k, d.position()), d.gap(), a.point_class(), b.point_class(), entity(a.object()), entity(b.object()), entity(d.final_vertex(1)), entity(d.final_vertex(2)));
                }
            }
        }
    }
    for &id in mgr.proto_edges() {
        if let Some(e) = mgr.proto_edge(id) {
            let incident = [e.start_proto_vertex(), e.end_proto_vertex()].into_iter().flatten()
                .filter_map(|v| mgr.proto_vertex(v)).any(|v| near_event(k, v.position()));
            if !incident { continue; }
            let ivl = e.xsect_interval();
            crate::p42800!(k, "phase={} pe={:?} start={:?} end={:?} interval=({:.17e},{:.17e}) tol={:.17e} definitions={:?}", phase, id, e.start_proto_vertex(), e.end_proto_vertex(), ivl.min(), ivl.max(), e.tolerance(k), e.edge_definitions());
            for &ed in e.edge_definitions() {
                if let Some(d) = mgr.edge_def(ed) {
                    let ivl = d.xsect_interval();
                    crate::p42800!(k, "phase={} pe={:?} ed={:?} source1={:?} source2={:?} interval=({:.17e},{:.17e}) tol={:.17e}", phase, id, ed, entity(d.src_topo(1)), entity(d.src_topo(2)), ivl.min(), ivl.max(), d.tolerance(k));
                }
            }
        }
    }
}

pub(crate) fn active(k: &Kernel) -> bool {
    k.p42800.as_ref().is_some_and(|t| t.0.lock().unwrap_or_else(PoisonError::into_inner).active)
}

pub(crate) fn first(k: &Kernel, key: &'static str) -> bool {
    k.p42800.as_ref().is_some_and(|t| {
        t.0.lock().unwrap_or_else(PoisonError::into_inner).firsts.insert(key)
    })
}

pub(crate) fn edge(k: &Kernel, phase: &str, b: &crate::Brep, e: crate::EdgeId) {
    if k.p42800.is_none() { return; }
    use crate::topology::{edge, vertex};
    if let Ok(ivl) = edge::interval(b, e) {
        crate::p42800!(k, "phase={} edge={:?} interval=({:.17e},{:.17e}) tol={:.17e}", phase, e, ivl.min(), ivl.max(), edge::tolerance(b, e).unwrap_or(-1.0));
    }
    for (which, v) in [("start", edge::start_vertex(b, e)), ("end", edge::end_vertex(b, e))] {
        if let Ok(Some(v)) = v {
            if let Ok(p) = vertex::point(b, v) {
                crate::p42800!(k, "phase={} edge={:?} end={} vertex={:?} point={} tol={:.17e}", phase, e, which, v, xyz(k, p), vertex::tolerance(b, v).unwrap_or(-1.0));
            }
        }
    }
    if let Ok(Some(c)) = edge::curve(b, e) { curve(k, phase, 0, "edge-support", c); }
}

/// Only topology incident on the four analytic junctions is needed. This is a
/// logging selection, never a geometry predicate used by the boolean.
fn near_event(k: &Kernel, p: Point3) -> bool {
    let Some(t) = &k.p42800 else { return false };
    let s = t.0.lock().unwrap_or_else(PoisonError::into_inner);
    let p = p + s.undo;
    let a = s.h * s.h / (4.0 * s.major);
    let qz = ((s.minor-a)*(s.minor+a)).max(0.0).sqrt();
    [Point3::new(s.major, 0.0, s.minor), Point3::new(s.major, 0.0, -s.minor),
        Point3::new(s.major-a, s.h, qz), Point3::new(s.major-a, s.h, -qz)]
        .into_iter().any(|q| p.distance(q) < 0.25)
}

pub(crate) fn radial_phase(k: &Kernel, b: &crate::Brep, e: crate::EdgeId) {
    let Some(trace) = &k.p42800 else { return };
    use crate::topology::{edge, vertex};
    let ends = [edge::start_vertex(b, e), edge::end_vertex(b, e)];
    let mut relevant = ends.into_iter().any(|v| {
        v.ok().flatten().and_then(|v| vertex::point(b, v).ok()).is_some_and(|p| near_event(k, p))
    });
    if !relevant {
        let mut observer = Kernel::new(&crate::kernel::KernelOptions { tolerances: k.tolerances, seed: k.seed });
        observer.fixes = k.fixes;
        observer.certify_geometry = k.certify_geometry;
        if let (Ok(Some(c)), Ok(ivl)) = (edge::curve(b, e), edge::interval(b, e)) {
            relevant = (0..=4).any(|i| c.evaluate_point(&observer, ivl.min()+(ivl.max()-ivl.min())*f64::from(i)/4.0)
                .ok().is_some_and(|p| near_event(k, p)));
        }
    }
    let mut s = trace.0.lock().unwrap_or_else(PoisonError::into_inner);
    s.active = relevant;
    s.pair = "radial".to_owned();
}
