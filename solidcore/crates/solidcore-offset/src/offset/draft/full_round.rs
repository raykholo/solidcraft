//! Full-round ends following drafted planar walls. Not upstream.
//!
//! A half cylinder between opposite planes has no sharp edge to unblend. Its new
//! centre and radius instead satisfy the two signed plane-distance equations and
//! the unchanged extreme along the pull. This is a linear solve in a normal
//! section, not an intersection with the old cylinder. Split pieces of one
//! cylinder move together. No recursion; walks are bounded by the input topology.

use crate::blend::past_opening::same_implicit;
use crate::geom::axis2_placement::Axis2Placement;
use crate::kernel::Kernel;
use crate::math::Vec3;
use crate::nurbs::b_spline_surface_n_lib::p2::OrientType;
use crate::nurbs::math::gamma;
use crate::offset::draft::Draft;
use crate::offset::offset_faces::outward_normal;
use crate::surface::implicit::AnalyticSupport;
use crate::surface::surface::{Surface, SurfaceKind};
use crate::topology::face::p2::{outer_faceuse, surface};
use crate::topology::{edge, Brep, FaceId};
use crate::Result;

const OP: &str = "offset::draft::full_round";

struct Support {
    normal: Vec3,
    new_point: Vec3,
    new_normal: Vec3,
}

fn plane(b: &Brep, face: FaceId, s: &Surface) -> Result<Option<(Vec3, Vec3)>> {
    let SurfaceKind::Plane(p) = s.kind() else {
        return Ok(None);
    };
    let Some(fu) = outer_faceuse(b, face)? else {
        return Ok(None);
    };
    let n = p.position().z_axis().unitize()?;
    let n = if b.faceuse(fu)?.orientation == OrientType::Same {
        n
    } else {
        -n
    };
    Ok(Some((p.position().origin(), n)))
}

/// Add the full-round skins carried by two drafted walls to the replacement list.
/// Other blends keep the usual unblend/move/reblend construction.
///
/// # Errors
///
/// Those of the topology queries, surface evaluation, cylinder offset and transform.
#[allow(clippy::too_many_lines)] // topology collection followed by one normal-section solve
pub(crate) fn following(
    k: &Kernel,
    b: &Brep,
    faces: &mut Vec<FaceId>,
    surfaces: &mut Vec<Surface>,
    draft: &Draft,
) -> Result<()> {
    let picked = faces.clone();
    let mut seen = Vec::new();
    for &face in b.face_list() {
        k.check_cancelled(OP)?;
        if picked.contains(&face) || seen.contains(&face) {
            continue;
        }
        let Some(s) = surface(b, face)? else {
            continue;
        };
        let SurfaceKind::Cone(c) = s.kind_with_nurb(k)? else {
            continue;
        };
        if !c.is_cylinder() {
            continue;
        }
        let frame = c.rev().position();
        let (centre, axis, radius) = (frame.origin(), frame.z_axis().unitize()?, c.base_radius());
        let Some(implicit) = AnalyticSupport::of(s).map(|a| a.implicit()) else {
            continue;
        };
        // This is an arithmetic rounding bound, not the body's modelling tolerance.
        let scale = centre.length() + radius;
        let rounding = gamma(64) * scale;
        let mut pieces = vec![face];
        let mut supports = Vec::new();
        let mut support_faces = Vec::new();
        for i in 0..b.face_list().len() {
            let Some(&piece) = pieces.get(i) else {
                break;
            };
            k.check_cancelled(OP)?;
            for e in crate::topology::face::p4::edges(b, piece, None, false, None)? {
                for neighbour in edge::faces(b, e, None)? {
                    if pieces.contains(&neighbour) {
                        continue;
                    }
                    let Some(other) = surface(b, neighbour)? else {
                        continue;
                    };
                    if AnalyticSupport::of(other).is_some_and(|a| {
                        same_implicit(&implicit, &a.implicit(), rounding, scale)
                    }) {
                        pieces.push(neighbour);
                        continue;
                    }
                    if support_faces.contains(&neighbour) {
                        continue;
                    }
                    let Some(j) = picked.iter().position(|&f| f == neighbour) else {
                        continue;
                    };
                    let Some(new) = surfaces.get(j) else {
                        continue;
                    };
                    let (Some((point, normal)), Some((new_point, new_normal))) =
                        (plane(b, neighbour, other)?, plane(b, neighbour, new)?)
                    else {
                        continue;
                    };
                    // Both old planes must touch this cylinder, on its outside.
                    let contact_rounding = gamma(64) * (point.length() + centre.length() + radius);
                    if normal.dot(axis).abs() > gamma(64)
                        || ((point - centre).dot(normal) - radius).abs() > contact_rounding
                    {
                        continue;
                    }
                    support_faces.push(neighbour);
                    supports.push(Support {
                        normal,
                        new_point,
                        new_normal,
                    });
                }
            }
        }
        seen.extend(&pieces);
        if pieces.iter().any(|piece| picked.contains(piece)) {
            continue;
        }
        eprintln!("DIAG full-round face={face:?} pieces={pieces:?} supports={support_faces:?}");
        let [a, z] = supports.as_slice() else {
            continue;
        };
        let n = a.normal;
        if (n + z.normal).length() > gamma(64) {
            continue;
        }
        let pull = draft.pull();
        if axis.dot(pull).abs() > gamma(64) || n.dot(pull).abs() > gamma(64) {
            continue;
        }
        let Some((at, out)) = outward_normal(k, b, face)? else {
            continue;
        };
        let radial = at - centre - axis * (at - centre).dot(axis);
        if radial.dot(out) <= 0.0 {
            continue;
        }
        let d = if radial.dot(pull) > 0.0 { pull } else { -pull };
        // C' = C + x n + y d, R = r - y (the tip C.d + r is kept).
        // n_i.C' + R = n_i.P_i gives two linear equations in x,y.
        let row = |s: &Support| {
            (
                s.new_normal.dot(n),
                s.new_normal.dot(d) - 1.0,
                (s.new_point - centre).dot(s.new_normal) - radius,
            )
        };
        let (a0, a1, a2) = row(a);
        let (b0, b1, b2) = row(z);
        let determinant = a0 * b1 - b0 * a1;
        if determinant.abs() <= gamma(64) * (a0.abs() * b1.abs() + b0.abs() * a1.abs()) {
            continue;
        }
        let x = (a2 * b1 - b2 * a1) / determinant;
        let y = (a0 * b2 - b0 * a2) / determinant;
        let r = radius - y;
        eprintln!("DIAG full-round solve face={face:?} x={x:.17e} rise={y:.17e} radius={r:.17e}");
        if !r.is_finite() || r <= b.tolerance() {
            continue;
        }
        let shift = n * x + d * y;
        // Each new wall must still run along the cylinder's axis.
        if [a, z].iter().any(|s| s.new_normal.dot(axis).abs() > gamma(64)) {
            continue;
        }
        for piece in pieces {
            let Some(s) = surface(b, piece)? else {
                continue;
            };
            let SurfaceKind::Cone(c) = s.kind_with_nurb(k)? else {
                continue;
            };
            let sign = if c.rev().swap_uv() == c.inside_out() {
                1.0
            } else {
                -1.0
            };
            let Some(mut cylinder) = c.create_offset_surface(k, sign * (r - radius), b.tolerance())?
            else {
                continue;
            };
            let mut translation = Axis2Placement::IDENTITY;
            translation.translate(shift);
            cylinder.transform(k, &translation, None)?;
            faces.push(piece);
            surfaces.push(Surface::from(cylinder));
        }
    }
    Ok(())
}
