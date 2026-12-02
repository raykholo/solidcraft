//! Process-neutral mating face fits and export-copy compensation.
use solidcraft_kernel::{Body, FaceSurface, api::Vec3};

/// A fit is stored once, as text, independently of the setup process.
#[derive(Clone, Debug)]
pub struct Fit {
    pub label: String,
    allowance: f64,
}
impl Fit {
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > 128 {
            return Err("a face fit is at most 128 bytes".into());
        }
        let label = text.trim().to_ascii_lowercase();
        let allowance = match label.as_str() {
            "transition" => 0.0,
            "press" => -super::FDM_ALLOWANCE_MM.iter().find(|(k, _)| *k == "press").map_or(0.05, |(_, a)| *a),
            "clearance close" | "clearance normal" | "clearance loose" => {
                super::FDM_ALLOWANCE_MM.iter().find(|(k, _)| *k == label).map_or(0.0, |(_, a)| *a)
            }
            _ => label
                .strip_prefix("allowance ")
                .and_then(|s| s.trim_end_matches("mm").trim().parse::<f64>().ok())
                .filter(|a| a.is_finite() && a.abs() <= 20.0)
                .ok_or_else(|| "a face fit is clearance close|normal|loose, transition, press or allowance <mm> (from -20 to 20 mm)".to_string())?,
        };
        Ok(Self { label, allowance })
    }
    /// Positive allowance removes material; the setup's correction uses the same table as holes.
    pub fn allowance(&self, correction: f64) -> f64 {
        self.allowance + correction
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub index: usize,
    pub point: Vec3,
}
pub fn face_at(body: &Body, index: usize) -> Option<Face> {
    if body.is_mesh() || index >= body.face_count() {
        return None;
    }
    match solidcraft_kernel::face_surface(body, index)? {
        FaceSurface::Plane { .. } | FaceSurface::Cylinder { .. } => {}
        _ => return None,
    }
    let point = solidcraft_kernel::face_interior_point(body, index).ok()?;
    Some(Face { index, point })
}

pub fn compensate(body: &Body, face: &Face, allowance: f64, min_wall: f64) -> Result<Body, String> {
    if !allowance.is_finite() || allowance.abs() > 20.0 || !(0.0..=100.0).contains(&min_wall) {
        return Err("invalid face allowance or minimum wall".into());
    }
    if allowance == 0.0 {
        return Ok(body.clone());
    }
    let edges = solidcraft_kernel::face_edge_indices(body, face.index);
    if allowance > 0.0 && min_wall > 0.0 {
        for other in 0..body.face_count() {
            if other == face.index || solidcraft_kernel::face_edge_indices(body, other).iter().any(|e| edges.contains(e)) {
                continue;
            }
            let distance = solidcraft_kernel::faces_closest(body, &[face.index], body, &[other])
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "wall thickness could not be measured".to_string())?
                .distance;
            if distance > 1e-6 && distance - allowance < min_wall {
                return Err("face compensation would leave less than the minimum wall".into());
            }
        }
    }
    let before = body.volume_at(1e-6).ok_or_else(|| "the nominal volume could not be measured".to_string())?;
    for sign in [-1.0, 1.0] {
        if let Ok(made) = solidcraft_kernel::offset_faces(body, &[face.point], sign * allowance) {
            let after = made.volume_at(1e-6).ok_or_else(|| "the compensated volume could not be measured".to_string())?;
            if (before - after) * allowance > 0.0 && made.validity().is_empty() {
                return Ok(made);
            }
        }
    }
    Err("the kernel could not offset the mating face".into())
}
