//! Display navigator geometry: shading, framing, packing and camera orientation.
//! These helpers operate on display objects and never determine model topology.
use crate::det::DetMath;
use crate::prelude::*;
use cad_mesh::Mesh;
use cad_values::Vec3;
use std::collections::HashMap;

/// Stored units per half longest side of a navigator.
pub const UNIT: f64 = 10_000.0;

/// Number of display triangles, for export metadata and drawing limits.
pub fn triangle_count(mesh: &Mesh) -> usize {
    mesh.triangles.len()
}
/// Camera-facing normal of a navigator triangle; smooth only within a planar display face.
pub fn face_normal(m: &Mesh, tri: usize) -> Option<Vec3> {
    let normal = |t: &[u32; 3]| {
        m.tri(t).and_then(|p| {
            (*p.get(1)? - *p.first()?)
                .cross(*p.get(2)? - *p.first()?)
                .normalized()
        })
    };
    let seen = normal(m.triangles.get(tri)?)?;
    let face = *m.tri_face.get(tri)?;
    let mut sum = Vec3::ZERO;
    let mut planar = true;
    for (t, f) in m.triangles.iter().zip(&m.tri_face) {
        if *f != face {
            continue;
        }
        let Some(p) = m.tri(t) else { continue };
        let area = (*p.get(1)? - *p.first()?).cross(*p.get(2)? - *p.first()?);
        planar &= area.normalized().is_none_or(|n| n.dot(seen) > 1.0 - 1e-6);
        sum += area;
    }
    Some(if planar {
        sum.normalized().unwrap_or(seen)
    } else {
        seen
    })
}

/// Shading buffers, sharp between display faces.
pub fn shaded_mesh(corners: &[([Vec3; 3], u32)]) -> Mesh {
    // Normals smooth across a face's shared corners, sharp between faces.
    let mut sums: HashMap<(u32, [u64; 3]), Vec3> = HashMap::new();
    let key = |p: Vec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    for (p, face) in corners {
        let [a, b, c] = *p;
        let n = (b - a).cross(c - a);
        for v in p {
            let e = sums.entry((*face, key(*v))).or_insert(Vec3::ZERO);
            *e += n;
        }
    }
    let mut mesh = Mesh::default();
    for (p, face) in corners {
        let [a, b, c] = *p;
        let flat = (b - a).cross(c - a).normalized().unwrap_or(Vec3::Z);
        let base = u32::try_from(mesh.positions.len()).unwrap_or(u32::MAX);
        for v in p {
            mesh.positions.push(*v);
            mesh.normals.push(
                sums.get(&(*face, key(*v)))
                    .and_then(|n| n.normalized())
                    .unwrap_or(flat),
            );
        }
        mesh.triangles
            .push([base, base.saturating_add(1), base.saturating_add(2)]);
        mesh.tri_face.push(*face);
    }
    mesh
}

/// Widths along axes and face/body diagonals, used to keep the display object legible.
pub fn widths(points: &[Vec3]) -> (f64, f64) {
    let mut directions = vec![Vec3::X, Vec3::Y, Vec3::Z];
    for (a, b) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] {
        directions.extend([a + b, a - b]);
    }
    directions.extend([
        Vec3::new(1.0, 1.0, 1.0),
        Vec3::new(1.0, 1.0, -1.0),
        Vec3::new(1.0, -1.0, 1.0),
        Vec3::new(-1.0, 1.0, 1.0),
    ]);
    let (mut thinnest, mut widest) = (f64::INFINITY, 0.0_f64);
    for d in directions.into_iter().filter_map(|d| d.normalized()) {
        let (lo, hi) = points
            .iter()
            .map(|p| p.dot(d))
            .filter(|x| x.is_finite())
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            });
        let width = if hi >= lo { hi - lo } else { 0.0 };
        thinnest = thinnest.min(width);
        widest = widest.max(width);
    }
    (thinnest, widest)
}

/// Packed display buffers, in quantized coordinates.
pub struct Packed {
    pub v: Vec<i16>,
    pub t: Vec<u16>,
    pub f: Vec<u16>,
    pub e: Vec<i16>,
    pub en: Vec<usize>,
    pub ef: Vec<u16>,
}
/// Centre, scale and quantize a display mesh, preserving its display face labels.
#[allow(clippy::too_many_arguments)]
pub fn pack(
    mesh: &Mesh,
    min: Vec3,
    max: Vec3,
    empty: bool,
    max_triangles: usize,
    max_edges: usize,
    max_edge_points: usize,
    no_face: u16,
) -> Option<Packed> {
    if empty {
        return None;
    }
    let size = max - min;
    let half = size.x.max(size.y).max(size.z) * 0.5;
    if !half.is_finite() || half <= 0.0 {
        return None;
    }
    let centre = (min + max) * 0.5;
    let quantize = |x: f64| (x.round().clamp(-UNIT, UNIT)) as i16;
    let q = |p: Vec3| {
        let d = (p - centre) / half * UNIT;
        [quantize(d.x), quantize(d.y), quantize(d.z)]
    };
    let mut index: HashMap<[i16; 3], u16> = HashMap::new();
    let (mut v, mut t, mut f) = (Vec::new(), Vec::new(), Vec::new());
    for (i, tri) in mesh.triangles.iter().enumerate().take(max_triangles) {
        let Some(p) = mesh.tri(tri) else { continue };
        for p in p {
            let k = q(p);
            let id = match index.get(&k) {
                Some(id) => *id,
                None => {
                    let id = u16::try_from(index.len()).ok()?;
                    index.insert(k, id);
                    v.extend(k);
                    id
                }
            };
            t.push(id);
        }
        f.push(
            u16::try_from(mesh.tri_face.get(i).copied().unwrap_or(0))
                .ok()
                .filter(|f| *f != no_face)?,
        );
    }
    let (mut e, mut en, mut ef) = (Vec::new(), Vec::new(), Vec::new());
    for (i, line) in mesh.edges.iter().enumerate().take(max_edges) {
        if mesh.seams.get(i) == Some(&true)
            || mesh.smooth_edges.get(i) == Some(&true)
            || e.len() / 3 + line.len() > max_edge_points
        {
            continue;
        }
        e.extend(line.iter().flat_map(|p| q(*p)));
        en.push(line.len());
        let bounds = mesh
            .edge_faces
            .get(i)
            .map(Vec::as_slice)
            .unwrap_or_default();
        ef.extend((0..2).map(|j| {
            bounds
                .get(j)
                .and_then(|f| u16::try_from(*f).ok())
                .unwrap_or(no_face)
        }));
    }
    Some(Packed { v, t, f, e, en, ef })
}
/// Normalize a declared viewing direction.
pub fn direction(v: [f64; 3]) -> Option<Vec3> {
    let [x, y, z] = v;
    Vec3::new(x, y, z).normalized()
}
/// Roll placing the projected up direction vertically in an upright camera basis.
pub fn roll(up: Vec3, right: Vec3, screen_up: Vec3, back: Vec3) -> Option<f64> {
    let flat = (up - back * up.dot(back)).normalized()?;
    Some((-flat.dot(right)).det_atan2(flat.dot(screen_up)))
}

/// Decode a point stored in units of one ten-thousandth of the display half-size.
pub fn unpack_point(p: &[i16; 3]) -> Vec3 {
    let [x, y, z] = *p;
    Vec3::new(
        f64::from(x) / UNIT,
        f64::from(y) / UNIT,
        f64::from(z) / UNIT,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normals_are_sharp_between_faces_and_degenerate_defaults_to_z() {
        let mesh = shaded_mesh(&[
            ([Vec3::ZERO, Vec3::X, Vec3::Y], 7),
            ([Vec3::ZERO, Vec3::Z, Vec3::X], 8),
            ([Vec3::ZERO; 3], 9),
        ]);
        assert_eq!(face_normal(&mesh, 0), Some(Vec3::Z));
        assert_eq!(face_normal(&mesh, 1), Some(Vec3::Y));
        assert_eq!(face_normal(&mesh, 2), None);
        assert_eq!(face_normal(&mesh, 3), None);
        assert_eq!(mesh.normals[0], Vec3::Z);
        assert_eq!(mesh.normals[3], Vec3::Y);
        assert_eq!(mesh.normals[6], Vec3::Z);
    }

    #[test]
    fn widths_of_cube_and_empty_points() {
        let points: Vec<_> = [-1.0, 1.0]
            .into_iter()
            .flat_map(|x| {
                [-1.0, 1.0]
                    .into_iter()
                    .flat_map(move |y| [-1.0, 1.0].into_iter().map(move |z| Vec3::new(x, y, z)))
            })
            .collect();
        let (thin, wide) = widths(&points);
        assert_eq!(thin, 2.0);
        assert!((wide - 2.0 * 3.0_f64.sqrt()).abs() < 1e-12);
        assert_eq!(widths(&[]), (0.0, 0.0));
    }

    #[test]
    fn roll_projects_up_and_rejects_parallel_up() {
        assert_eq!(direction([0.0; 3]), None);
        assert_eq!(direction([0.0, 0.0, 2.0]), Some(Vec3::Z));
        assert_eq!(roll(Vec3::Z, Vec3::X, Vec3::Y, Vec3::Z), None);
        assert!(roll(Vec3::Y, Vec3::X, Vec3::Y, Vec3::Z).unwrap().abs() < 1e-12);
        assert!(
            (roll(Vec3::X, Vec3::X, Vec3::Y, Vec3::Z).unwrap() + std::f64::consts::FRAC_PI_2).abs()
                < 1e-12
        );
    }

    #[test]
    fn packing_centres_scales_and_retains_faces() {
        let mesh = shaded_mesh(&[([Vec3::ZERO, Vec3::X * 2.0, Vec3::Y * 2.0], 7)]);
        let packed = pack(
            &mesh,
            Vec3::ZERO,
            Vec3::new(2.0, 2.0, 0.0),
            false,
            10,
            10,
            30,
            u16::MAX,
        )
        .unwrap();
        assert_eq!(
            packed.v,
            vec![-10000, -10000, 0, 10000, -10000, 0, -10000, 10000, 0]
        );
        assert_eq!(packed.t, vec![0, 1, 2]);
        assert_eq!(packed.f, vec![7]);
        assert_eq!(unpack_point(&[10000, -10000, 0]), Vec3::new(1.0, -1.0, 0.0));
    }
}
