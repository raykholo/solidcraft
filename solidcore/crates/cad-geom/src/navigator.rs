//! Geometry for display navigators.
use crate::vec_geom::Vec3Geom;
use cad_mesh::Mesh;
use cad_values::Vec3;
use std::collections::HashMap;

/// Oriented double area of a display triangle.
pub fn triangle_normal(p: [Vec3; 3]) -> Vec3 {
    (p[1] - p[0]).cross(p[2] - p[0])
}
/// Scalar projection used by navigator lighting and visibility.
pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a.dot(b)
}
/// Unit direction, if nonzero.
pub fn unit(v: Vec3) -> Option<Vec3> {
    v.normalized()
}
/// Viewport key and fill lighting, with its specular highlight.
pub fn model_light(n: Vec3, back: Vec3) -> (f32, f32) {
    let v = back.normalized().unwrap_or(Vec3::Z);
    let key = (v * 0.8 + Vec3::new(-0.3, 0.2, 0.6))
        .normalized()
        .unwrap_or(v);
    let diff = n.dot(key).max(0.0);
    let fill = n.dot(v).max(0.0);
    let half = (key + v).normalized().unwrap_or(v);
    // (n.h)^40 by squaring: x^5, then three squarings (no platform libm).
    let x = n.dot(half).max(0.0);
    let x5 = x * x * x * x * x;
    let x10 = x5 * x5;
    let x20 = x10 * x10;
    let spec = x20 * x20 * 0.25;
    ((0.42 + 0.38 * diff + 0.25 * fill) as f32, spec as f32)
}
struct Acc {
    seen: Vec3,
    sum: Vec3,
    planar: bool,
    area: f64,
}

/// Flat display faces, their nearest navigator direction, and area.
pub fn face_directions(mesh: &Mesh) -> HashMap<u32, (Vec3, f64)> {
    let m = mesh;
    let mut faces: HashMap<u32, Acc> = HashMap::new();
    for (t, f) in m.triangles.iter().zip(&m.tri_face) {
        let Some(p) = m.tri(t) else { continue };
        let area = (p[1] - p[0]).cross(p[2] - p[0]);
        let Some(n) = area.normalized() else { continue };
        let e = faces.entry(*f).or_insert(Acc {
            seen: n,
            sum: Vec3::ZERO,
            planar: true,
            area: 0.0,
        });
        // Flat to within a degree or two: the stored points are rounded to 1/10000.
        e.planar &= n.dot(e.seen) > 1.0 - 1e-3;
        e.sum += area;
        e.area += area.len() * 0.5;
    }
    // Only flat faces are handles: a curved one (a letter's wall) faces every way.
    let table: HashMap<u32, (Vec3, f64)> = faces
        .into_iter()
        .filter(|(_, a)| a.planar)
        .map(|(face, a)| (face, (snap(a.sum.normalized().unwrap_or(a.seen)), a.area)))
        .collect();
    table
}
/// The 26 axis, edge, and corner directions.
pub fn directions() -> Vec<Vec3> {
    let mut out = Vec::with_capacity(26);
    for x in [-1.0, 0.0, 1.0] {
        for y in [-1.0, 0.0, 1.0] {
            for z in [-1.0, 0.0, 1.0] {
                if let Some(d) = Vec3::new(x, y, z).normalized() {
                    out.push(d);
                }
            }
        }
    }
    out
}
/// Nearest navigator direction, preserving tie order.
pub fn snap(normal: Vec3) -> Vec3 {
    let n = normal.normalized().unwrap_or(normal);
    directions()
        .into_iter()
        .max_by(|a, b| a.dot(n).total_cmp(&b.dot(n)))
        .unwrap_or(n)
}

/// Reconstruct display normals with smoothing within each face.
pub fn smooth_corners(corners: &[([Vec3; 3], u32)]) -> Mesh {
    // Normals smooth across a face's shared corners, sharp between faces.
    let mut sums: HashMap<(u32, [u64; 3]), Vec3> = HashMap::new();
    let key = |p: Vec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    for (p, face) in corners {
        let n = triangle_normal(*p);
        for v in p {
            let e = sums.entry((*face, key(*v))).or_insert(Vec3::ZERO);
            *e += n;
        }
    }
    let mut mesh = Mesh::default();
    for (p, face) in corners {
        let flat = triangle_normal(*p).normalized().unwrap_or(Vec3::Z);
        let base = u32::try_from(mesh.positions.len()).unwrap_or(u32::MAX);
        for v in p {
            mesh.positions.push(*v);
            mesh.normals.push(
                sums.get(&(*face, key(*v)))
                    .and_then(|n| unit(*n))
                    .unwrap_or(flat),
            );
        }
        mesh.triangles
            .push([base, base.saturating_add(1), base.saturating_add(2)]);
        mesh.tri_face.push(*face);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    fn old_light(n: Vec3, back: Vec3) -> (f32, f32) {
        let v = back.normalized().unwrap_or(Vec3::Z);
        let key = (v * 0.8 + Vec3::new(-0.3, 0.2, 0.6))
            .normalized()
            .unwrap_or(v);
        let diff = n.dot(key).max(0.0);
        let fill = n.dot(v).max(0.0);
        let half = (key + v).normalized().unwrap_or(v);
        // (n.h)^40 by squaring: x^5, then three squarings (no platform libm).
        let x = n.dot(half).max(0.0);
        let x5 = x * x * x * x * x;
        let x10 = x5 * x5;
        let x20 = x10 * x10;
        let spec = x20 * x20 * 0.25;
        ((0.42 + 0.38 * diff + 0.25 * fill) as f32, spec as f32)
    }
    fn old_directions() -> Vec<Vec3> {
        let mut out = Vec::with_capacity(26);
        for x in [-1.0, 0.0, 1.0] {
            for y in [-1.0, 0.0, 1.0] {
                for z in [-1.0, 0.0, 1.0] {
                    if let Some(d) = Vec3::new(x, y, z).normalized() {
                        out.push(d);
                    }
                }
            }
        }
        out
    }
    fn old_snap(normal: Vec3) -> Vec3 {
        let n = normal.normalized().unwrap_or(normal);
        old_directions()
            .into_iter()
            .max_by(|a, b| a.dot(n).total_cmp(&b.dot(n)))
            .unwrap_or(n)
    }
    #[test]
    fn navigator_directions_match_previous_order_and_ties() {
        assert_eq!(directions(), old_directions());
        for n in [
            Vec3::ZERO,
            Vec3::X,
            Vec3::new(0.5, -3.0, 2.0),
            Vec3::new(-1.0, 1.0, 1.0),
        ] {
            assert_eq!(snap(n), old_snap(n));
        }
    }
    #[test]
    fn navigator_lighting_matches_previous_arithmetic() {
        for n in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z] {
            for back in [Vec3::ZERO, Vec3::Z, Vec3::new(-1.0, 2.0, 3.0)] {
                assert_eq!(model_light(n, back), old_light(n, back));
                assert_eq!(dot(n, back), n.dot(back));
            }
        }
    }
    #[test]
    fn navigator_triangle_normals_and_smoothing_preserve_orientation() {
        for offset in [Vec3::ZERO, Vec3::new(3.0, -4.0, 10.0)] {
            let p = [offset, offset + Vec3::X, offset + Vec3::Y];
            assert_eq!(triangle_normal(p), (p[1] - p[0]).cross(p[2] - p[0]));
            let mesh = smooth_corners(&[(p, 7)]);
            assert_eq!(mesh.positions, p);
            assert_eq!(mesh.normals, vec![Vec3::Z; 3]);
            let table = face_directions(&mesh);
            assert_eq!(table.get(&7), Some(&(Vec3::Z, 0.5)));
        }
        assert!(face_directions(&Mesh::default()).is_empty());
        assert_eq!(unit(Vec3::ZERO), None);
    }
}

#[cfg(test)]
mod smoothing_regression {
    use super::*;
    fn old(corners: &[([Vec3; 3], u32)]) -> Mesh {
        // Normals smooth across a face's shared corners, sharp between faces.
        let mut sums: HashMap<(u32, [u64; 3]), Vec3> = HashMap::new();
        let key = |p: Vec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        for (p, face) in corners {
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            for v in p {
                let e = sums.entry((*face, key(*v))).or_insert(Vec3::ZERO);
                *e += n;
            }
        }
        let mut mesh = Mesh::default();
        for (p, face) in corners {
            let flat = (p[1] - p[0])
                .cross(p[2] - p[0])
                .normalized()
                .unwrap_or(Vec3::Z);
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

    #[test]
    fn normals_match_previous_shared_and_sharp_corner_sums() {
        for offset in [Vec3::ZERO, Vec3::new(-2.0, 3.0, 10.0)] {
            let a = [offset, offset + Vec3::X, offset + Vec3::Y];
            let b = [offset, offset + Vec3::Y, offset + Vec3::Z];
            for faces in [[1, 1], [1, 2]] {
                let corners = [(a, faces[0]), (b, faces[1])];
                let expected = old(&corners);
                let actual = smooth_corners(&corners);
                assert_eq!(actual.positions, expected.positions);
                assert_eq!(actual.normals, expected.normals);
                assert_eq!(actual.triangles, expected.triangles);
                assert_eq!(actual.tri_face, expected.tri_face);
            }
        }
    }
}
