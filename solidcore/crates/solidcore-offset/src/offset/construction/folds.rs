//! Single-face inward offset folds: seam arrangement, clearance and extraction (S3–S5).
//!
//! Upstream: none (solidcore-native).
//! Deviations: candidates are not a distance certificate or a trimmed shell. Both UV
//! preimages are retained and imprinted by the existing topology merger. Callers
//! classify the resulting cells with [`cells`] before [`extract`] retains and certifies
//! the patches for neighbour mating. Unproved arrangements are refused.

pub mod cells;
pub mod extract;

use crate::curve::curve::Curve;
use crate::error::{Result, SolidError};
use crate::geom::extent2d::Extent2d;
use crate::geom::object::ObjectRef;
use crate::kernel::Kernel;
use crate::surface::surface::p2::SurfaceIntersection;
use crate::surface::surface::Surface;
use crate::topology::brep::p7::{merge_self_intersection_curves, SelfIntersectionCurve};
use crate::topology::edge::NotifyEnv;
use crate::topology::{Brep, EdgeId, FaceId};

const OP: &str = "offset::construction::folds";

/// One candidate spatial seam with both preimages on the offset's parameter domain.
/// The intersector's deviation is retained as evidence, not treated as a certificate.
#[derive(Debug, Clone)]
pub struct FoldSeam {
    /// The spatial intersection curve shared by the two parameter branches.
    pub curve: Curve,
    /// Curves on the first and second copies of the same parameter domain.
    pub preimages: [Curve; 2],
    /// Maximum surface residual reported by SSI, in model units.
    pub deviation: f64,
}

/// Trace a sheet against itself, preserving pointer identity so SSI suppresses the
/// trivial diagonal solution. Partial SSI output is never accepted on failure.
///
/// # Errors
/// Returns the SSI error, or an input error if either preimage or deviation is absent
/// or the requested approximation tolerance was not met. Success supplies candidates
/// only: it does not authorise removal of the shell's fold refusal.
pub fn trace_fold_seams(
    kernel: &Kernel,
    offset: &Surface,
    domain: &Extent2d,
    tolerance: f64,
) -> Result<Vec<FoldSeam>> {
    if !tolerance.is_finite() || tolerance <= 0.0 {
        return Err(invalid("fold tracing needs a finite positive tolerance"));
    }
    let intersections = offset.global_surface_intersect(
        kernel,
        domain,
        offset,
        domain,
        [true, true],
        Some(tolerance),
        None,
    )?;
    paired_seams(intersections, tolerance)
}

/// Imprint both preimages into a scratch offset face using the kernel's existing
/// self-intersection merger. Each returned seam initially has four face uses; this
/// is an intermediate arrangement, never a completed shell. S4 must discard the
/// folded cells before S5 checks that exactly two retained uses share each seam.
///
/// # Errors
/// Rejects absent seams or inadequate residual evidence before editing. Propagates
/// topology errors; on failure the caller must discard the scratch B-rep, since the
/// merger may already have imprinted part of a curve.
pub fn imprint_fold_seams(
    kernel: &mut Kernel,
    scratch: &mut Brep,
    face: FaceId,
    seams: &[FoldSeam],
    tolerance: f64,
    env: &mut NotifyEnv<'_>,
    curve_ref: &dyn Fn(EdgeId, i64) -> ObjectRef,
) -> Result<Vec<EdgeId>> {
    if !tolerance.is_finite() || tolerance <= 0.0 || seams.is_empty() {
        return Err(invalid(
            "fold arrangement needs seams and a finite positive tolerance",
        ));
    }
    if !scratch.editing_enabled() {
        return Err(invalid(
            "fold imprinting needs a scratch body in editing state",
        ));
    }
    let mut curves = Vec::new();
    for seam in seams {
        if !seam.deviation.is_finite() || seam.deviation < 0.0 || seam.deviation > tolerance {
            return Err(invalid(
                "fold intersection exceeds its approximation tolerance",
            ));
        }
        let [first, second] = &seam.preimages;
        curves.push(SelfIntersectionCurve {
            curve_3d: seam.curve.clone(),
            uv_curve_1: first.clone(),
            uv_curve_2: second.clone(),
        });
    }
    let seams = merge_self_intersection_curves(
        kernel,
        scratch,
        Some(face),
        tolerance,
        &curves,
        env,
        curve_ref,
    )?;
    // Splitting a boundary can leave its new uses without pcurves. The fold
    // preimages above are explicit; fill only missing boundary curves before S4.
    scratch.refresh_cached_topology();
    crate::topology::brep::p2::create_missing_uv_trim_curves(kernel, scratch)?;
    Ok(seams)
}

fn invalid(reason: &'static str) -> SolidError {
    SolidError::invalid_input(OP, reason)
}

fn paired_seams(result: SurfaceIntersection, tolerance: f64) -> Result<Vec<FoldSeam>> {
    let count = result.curves_3d.len();
    if result.surface1_uv_curves.len() != count
        || result.surface2_uv_curves.len() != count
        || result.deviations.len() != count
    {
        return Err(invalid(
            "fold intersection has incomplete parameter preimages",
        ));
    }
    let mut seams = Vec::new();
    for (((curve, first), second), deviation) in result
        .curves_3d
        .into_iter()
        .zip(result.surface1_uv_curves)
        .zip(result.surface2_uv_curves)
        .zip(result.deviations)
    {
        let (Some(first), Some(second)) = (first, second) else {
            return Err(invalid("fold intersection is missing a parameter preimage"));
        };
        if !deviation.is_finite() || deviation < 0.0 || deviation > tolerance {
            return Err(invalid(
                "fold intersection exceeds its approximation tolerance",
            ));
        }
        seams.push(FoldSeam {
            curve,
            preimages: [first, second],
            deviation,
        });
    }
    Ok(seams)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::line::Line;
    use crate::geom::tol::USE_DEFAULT;
    use crate::geom::vector3d::Point3;
    use crate::nurbs::b_spline_surface::p1::BSplineSurface;
    use crate::nurbs::math::CPoint;
    use crate::topology::brep::p2::ArenaNotifyState;
    use crate::topology::brep::p3::new_brep;
    use crate::topology::brep::p8::{create_face_from_surface, FaceBuildEnv};
    use crate::topology::loopuse::notify_ref;
    use crate::topology::topology_traverser::Marks;
    use solidcore_kernel::EntityRef;

    fn seam_result() -> SurfaceIntersection {
        let line = |x| {
            Curve::from(Line::from_points(
                Point3::new(x, 0.0, 0.0),
                Point3::new(x, 1.0, 0.0),
                3,
            ))
        };
        SurfaceIntersection {
            curves_3d: vec![line(0.0)],
            surface1_uv_curves: vec![Some(line(0.25))],
            surface2_uv_curves: vec![Some(line(0.75))],
            deviations: vec![1e-8],
            ..SurfaceIntersection::default()
        }
    }

    pub(super) fn parabola_surface() -> Result<Surface> {
        let points: Vec<Vec<CPoint>> = [(-0.1, 0.0), (0.0, 0.1), (0.1, 0.0)]
            .into_iter()
            .map(|(x, y)| vec![CPoint::new(x, y, 0.0, 1.0), CPoint::new(x, y, 0.2, 1.0)])
            .collect();
        Ok(Surface::from(BSplineSurface::from_data(
            2,
            1,
            2,
            1,
            5,
            3,
            &points,
            &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            &[0.0, 0.0, 1.0, 1.0],
        )?))
    }

    fn sheet(kernel: &mut Kernel, surface: Surface) -> Result<Brep> {
        let domain = surface.natural_uv_domain_with_nurb(kernel)?;
        let mut body = new_brep(kernel, USE_DEFAULT, USE_DEFAULT)?;
        let mut state = ArenaNotifyState::new(&body);
        let mut env = state.env(None);
        let mut marks = Marks::default();
        let this_face = |face| notify_ref(EntityRef::Face(face));
        let mut build = FaceBuildEnv {
            env: &mut env,
            marks: &mut marks,
            this_face: &this_face,
        };
        create_face_from_surface(kernel, &mut body, Some(surface), &domain, &mut build)?;
        body.refresh_cached_topology();
        Ok(body)
    }

    pub(super) struct Arrangement {
        pub(super) kernel: Kernel,
        pub(super) original: Brep,
        pub(super) original_face: FaceId,
        pub(super) scratch: Brep,
        pub(super) seams: Vec<EdgeId>,
        pub(super) cells: Vec<FaceId>,
    }

    pub(super) fn arrangement() -> Result<Arrangement> {
        let mut kernel = Kernel::default();
        let source = parabola_surface()?;
        let offset = source
            .create_offset_surface(&kernel, 0.11, 1e-6)?
            .ok_or_else(|| invalid("missing offset"))?;
        let original = sheet(&mut kernel, source)?;
        let original_face = original
            .face_list()
            .first()
            .copied()
            .ok_or_else(|| invalid("missing source face"))?;
        let mut scratch = sheet(&mut kernel, offset)?;
        let face = scratch
            .face_list()
            .first()
            .copied()
            .ok_or_else(|| invalid("missing scratch face"))?;
        scratch.set_editing_enabled(true);
        // The parabola is y=.05-5x². Equal-distance feet at the seam satisfy
        // x=+/-sqrt(d²-r²); their offset points are (0,-.0605,z).
        let foot = crate::math::det::sqrt(0.11 * 0.11 - 0.1 * 0.1);
        let uv = |u| {
            Curve::from(Line::from_points(
                Point3::new(u, 0.0, 0.0),
                Point3::new(u, 1.0, 0.0),
                2,
            ))
        };
        let seam = FoldSeam {
            curve: Curve::from(Line::from_points(
                Point3::new(0.0, -0.0605, 0.0),
                Point3::new(0.0, -0.0605, 0.2),
                3,
            )),
            preimages: [uv((0.1 - foot) / 0.2), uv((0.1 + foot) / 0.2)],
            deviation: 1e-14,
        };
        let mut state = ArenaNotifyState::new(&scratch);
        let mut env = state.env(None);
        let curve_ref = |edge, _| notify_ref(EntityRef::Edge(edge));
        let seams = imprint_fold_seams(
            &mut kernel,
            &mut scratch,
            face,
            &[seam],
            1e-5,
            &mut env,
            &curve_ref,
        )?;
        scratch.refresh_cached_topology();
        let cells = scratch.face_list().to_vec();
        Ok(Arrangement {
            kernel,
            original,
            original_face,
            scratch,
            seams,
            cells,
        })
    }

    #[test]
    fn fold_invalid_preserves_the_reason() {
        assert!(invalid("fold certificate sentinel")
            .to_string()
            .contains("fold certificate sentinel"));
    }

    #[test]
    fn fold_trace_rejects_nonpositive_or_nonfinite_resolution() -> Result<()> {
        let kernel = Kernel::default();
        let surface = parabola_surface()?;
        let domain = surface.natural_uv_domain_with_nurb(&kernel)?;
        for tolerance in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(trace_fold_seams(&kernel, &surface, &domain, tolerance).is_err());
        }
        Ok(())
    }

    #[test]
    fn fold_trace_parabola_finds_both_seam_preimages() -> Result<()> {
        let kernel = Kernel::default();
        let source = parabola_surface()?;
        let domain = source.natural_uv_domain_with_nurb(&kernel)?;
        let offset = source
            .create_offset_surface(&kernel, 0.11, 1e-6)?
            .ok_or_else(|| invalid("missing folding sheet"))?;
        let seams = trace_fold_seams(&kernel, &offset, &domain, 1e-6)?;
        assert!(!seams.is_empty());
        for seam in seams {
            let parameter = seam.curve.natural_interval().mid();
            let point = seam.curve.evaluate_point(&kernel, parameter)?;
            // The seam normals have |nx|>.4 and |ny|>.9, so inversion of
            // the two normal residuals bounds either coordinate error by 3*tol.
            assert!(point.x.abs() <= 3e-6 && (point.y + 0.0605).abs() <= 3e-6);
            let [first, second] = &seam.preimages;
            let a = first.evaluate_point(&kernel, parameter)?;
            let b = second.evaluate_point(&kernel, parameter)?;
            assert!((a.x - b.x).abs() > 0.1);
            for uv in [a, b] {
                let lifted = offset
                    .evaluate_point(&kernel, crate::geom::vector2d::Point2::new(uv.x, uv.y))?;
                assert!(lifted.distance(point) <= 2e-6);
            }
        }
        Ok(())
    }

    #[test]
    fn fold_seams_reject_incomplete_parallel_outputs() -> Result<()> {
        let seams = paired_seams(seam_result(), 1e-6)?;
        assert_eq!(seams.len(), 1);
        let seam = seams
            .first()
            .ok_or_else(|| invalid("missing paired seam"))?;
        assert_eq!(seam.deviation, 1e-8);
        let kernel = Kernel::default();
        assert_eq!(seam.curve.evaluate_point(&kernel, 0.0)?.x, 0.0);
        let [first, second] = &seam.preimages;
        assert_eq!(first.evaluate_point(&kernel, 0.0)?.x, 0.25);
        assert_eq!(second.evaluate_point(&kernel, 0.0)?.x, 0.75);
        for deviation in [-1.0, f64::NAN, f64::INFINITY, 2e-6] {
            let mut result = seam_result();
            result.deviations = vec![deviation];
            assert!(paired_seams(result, 1e-6).is_err());
        }
        let mut result = seam_result();
        result.surface2_uv_curves = vec![None];
        assert!(paired_seams(result, 1e-6).is_err());
        let result = SurfaceIntersection {
            deviations: vec![0.0],
            ..SurfaceIntersection::default()
        };
        assert!(paired_seams(result, 1e-6).is_err());
        Ok(())
    }

    #[test]
    fn fold_imprint_retains_three_cells_and_both_uv_branches() -> Result<()> {
        let a = arrangement()?;
        assert_eq!(a.seams.len(), 1);
        assert_eq!(a.cells.len(), 3);
        for cell in a.cells {
            assert!(crate::topology::face::p1::certified_uv_trim_domain(
                &a.kernel, &a.scratch, cell
            )?
            .is_some());
        }
        Ok(())
    }

    #[test]
    fn fold_cells_certify_kept_boxes_and_find_a_swallowtail_witness() -> Result<()> {
        use cells::{classify_cell, CellDecision};
        let kernel = Kernel::default();
        let source = parabola_surface()?;
        let domain = source.natural_uv_domain_with_nurb(&kernel)?;
        let offset = source
            .create_offset_surface(&kernel, 0.01, 1e-6)?
            .ok_or_else(|| invalid("missing regular offset"))?;
        let tiny = Extent2d::from_bounds(0.0, 0.0, 1e-8, 1.0);
        assert!(matches!(
            classify_cell(&kernel, &source, &domain, &offset, &tiny, 0.01, 1e-5)?,
            CellDecision::Keep
        ));
        let folded = source
            .create_offset_surface(&kernel, 0.11, 1e-6)?
            .ok_or_else(|| invalid("missing folding offset"))?;
        assert!(matches!(
            classify_cell(&kernel, &source, &domain, &folded, &domain, 0.11, 1e-5)?,
            CellDecision::DiscardWitness { .. }
        ));
        assert!(classify_cell(&kernel, &source, &domain, &offset, &tiny, 0.01, f64::NAN).is_err());
        Ok(())
    }
}
