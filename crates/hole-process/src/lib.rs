//! Hole process feature geometry; nominal bodies are never modified.
//!
//! Exact cylinder/rim and point queries go through the kernel interface. Recipe-specific
//! entry selection, bore profiles, wall checks and display annotations belong here.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
use solidcraft_geom::prelude::*;
use solidcraft_kernel::PointClass;
use solidcraft_kernel::api::{Loop2, Plane, Region2, Vec2, Vec3};
use std::f64::consts::TAU;
#[derive(Clone, Debug)]
pub struct HoleData {
    /// The centre of the entry rim (mm).
    pub entry: Vec3,
    /// The unit direction from the entry into the hole.
    pub inward: Vec3,
    /// The hole's radius (mm).
    pub radius: f64,
    /// The hole's length along its axis (mm).
    pub length: f64,
}
#[derive(Clone, Debug)]
pub struct Cnc {
    /// Thread callout text.
    pub designation: String,
    /// Major diameter in mm, used for the display rings.
    pub major_diameter: f64,
    pub depth: f64,
}
#[derive(Clone, Debug)]
pub struct Fdm {
    pub label: String,
    pub bore_diameter: f64,
    pub bore_depth: f64,
    pub chamfer: f64,
}
pub fn arr(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
pub fn holes(b: &solidcraft_kernel::Body, up: Vec3) -> Vec<(usize, HoleData)> {
    let mut out = Vec::new();
    if b.is_mesh() {
        return out;
    }
    for face in 0..b.face_count() {
        if out.len() >= 4096 {
            break;
        }
        let Some(h) = round_hole(b, face, up) else { continue };
        out.push((face, h));
    }
    out
}
pub fn across(inward: Vec3) -> (Vec3, Vec3) {
    let u = inward.any_perp();
    (u, inward.cross(u).normalized().unwrap_or(Vec3::Y))
}
pub fn round_hole(body: &solidcraft_kernel::Body, face: usize, up: Vec3) -> Option<HoleData> {
    let c = solidcraft_kernel::cylinder_between_rims(body, face)?;
    if !c.internal {
        return None;
    }
    let open = |p: [f64; 3]| matches!(body.classify_point(Vec3::new(p[0], p[1], p[2])), Ok(PointClass::Outside));
    if !(c.radius.is_finite() && c.radius > 1e-6 && c.end - c.start > 1e-6) {
        return None;
    }
    let axis = Vec3::from(c.axis);
    let low = c.axis_point + axis * c.start;
    let high = c.axis_point + axis * c.end;
    let from_low = match (open(arr(low)), open(arr(high))) {
        (false, false) => return None,
        (true, false) => true,
        (false, true) => false,
        (true, true) => low.dot(up) >= high.dot(up),
    };
    Some(HoleData {
        entry: if from_low { low } else { high },
        inward: if from_low { axis } else { -axis },
        radius: c.radius,
        length: c.end - c.start,
    })
}
pub fn thread_shapes(hole: &HoleData, cnc: &Cnc) -> Vec<Shape> {
    const RINGS: usize = 6;
    const DASHES: usize = 12;
    let (u, v) = across(hole.inward);
    let r = cnc.major_diameter / 2.0;
    let at = |s: f64, a: f64| hole.entry + hole.inward * s + (u * a.cos() + v * a.sin()) * r;
    let mut out = Vec::new();
    for k in 0..RINGS {
        let s = cnc.depth * (k as f64 + 0.5) / RINGS as f64;
        let phase = k as f64 * 0.35;
        for d in 0..DASHES {
            let a0 = phase + TAU * d as f64 / DASHES as f64;
            let points = (0..4).map(|i| arr(at(s, a0 + 0.55 * TAU / DASHES as f64 * f64::from(i) / 3.0))).collect();
            out.push(Shape::Polyline { points, closed: false });
        }
    }
    out.push(Shape::Label { at: arr(hole.entry + u * (r * 1.6 + 1.0)), text: cnc.designation.clone() });
    out
}
pub fn bore_tool(hole: &HoleData, fdm: &Fdm, ext: f64) -> Result<solidcraft_kernel::Body, String> {
    let r = fdm.bore_diameter / 2.0;
    let depth = fdm.bore_depth.min(hole.length);
    let c = fdm.chamfer.clamp(0.0, depth * 0.5);
    let up = -hole.inward;
    let plane = Plane::new(hole.entry, up.any_perp(), up).ok_or("the hole's axis has no direction")?;
    let pts: Vec<Vec2> = if c > 1e-9 {
        vec![Vec2::new(0.0, ext), Vec2::new(r + c + ext, ext), Vec2::new(r, -c), Vec2::new(r, -depth), Vec2::new(0.0, -depth)]
    } else {
        vec![Vec2::new(0.0, ext), Vec2::new(r, ext), Vec2::new(r, -depth), Vec2::new(0.0, -depth)]
    };
    let region = Region2 { outer: Loop2::polygon(&pts), holes: Vec::new() };
    solidcraft_kernel::revolve(&plane, &[region], Vec2::ZERO, Vec2::Y, TAU)
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .ok_or_else(|| "the insert's bore could not be built".to_string())
}
pub fn bore_shapes(hole: &HoleData, fdm: &Fdm) -> Vec<Shape> {
    let (u, _) = across(hole.inward);
    let r = fdm.bore_diameter / 2.0;
    let mut shapes = Vec::new();
    if let Ok(tool) = bore_tool(hole, fdm, 0.0) {
        shapes.push(Shape::Solid(tool));
    }
    shapes.push(Shape::Label { at: arr(hole.entry + u * (r * 1.4 + 1.0)), text: fdm.label.clone() });
    shapes
}
pub fn keeps_wall(old: &solidcraft_kernel::Body, hole: &HoleData, fdm: &Fdm, min_wall: f64) -> bool {
    if min_wall <= 0.0 {
        return true;
    }
    let (u, v) = across(hole.inward);
    let reach = fdm.bore_diameter / 2.0 + min_wall * 0.999;
    let depth = fdm.bore_depth.min(hole.length);
    for s in [0.25, 0.5, 0.75] {
        for i in 0..16 {
            let a = TAU * f64::from(i) / 16.0;
            let p = hole.entry + hole.inward * (depth * s) + (u * a.cos() + v * a.sin()) * reach;
            if matches!(old.classify_point(p), Ok(PointClass::Outside)) {
                return false;
            }
        }
    }
    true
}

/// Exact tool or display annotation.
pub enum Shape {
    /// Tool body.
    Solid(solidcraft_kernel::Body),
    /// Display line.
    Polyline { points: Vec<[f64; 3]>, closed: bool },
    /// Callout.
    Label { at: [f64; 3], text: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_is_orthonormal() {
        let axis = Vec3::new(1.0, 2.0, 3.0).normalized().expect("axis");
        let (u, v) = across(axis);
        assert!(u.dot(axis).abs() < 1e-12);
        assert!(v.dot(axis).abs() < 1e-12);
        assert!(u.dot(v).abs() < 1e-12);
        assert!((u.dot(u) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn bore_with_chamfer_has_analytic_volume() {
        let hole = HoleData { entry: Vec3::ZERO, inward: -Vec3::Z, radius: 1.25, length: 10.0 };
        let fdm = Fdm { label: "M3".into(), bore_diameter: 4.0, bore_depth: 5.7, chamfer: 0.4 };
        let tool = bore_tool(&hole, &fdm, 0.0).expect("tool");
        // Cylinder plus the annular excess of the 45 degree conical entry.
        let expected = std::f64::consts::PI * (4.0 * 5.7 + 2.0 * 0.4_f64.powi(2) + 0.4_f64.powi(3) / 3.0);
        let mass = solidcraft_kernel::measure_mass(&tool).expect("mass");
        assert!((mass.volume - expected).abs() < 1e-5, "{} versus {expected}", mass.volume);
    }
}
