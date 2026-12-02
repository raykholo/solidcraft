//! Hole fit tables and exact export-copy compensation.
pub mod face_fits;

use solidcraft_geom::Vec3Geom;
use solidcraft_kernel::{FaceSurface, PointClass};
/// Most characters of a fit's text.
const MAX_TEXT_CHARS: usize = 128;
/// The largest nominal size an ISO class may name, in mm (the end of ISO 286-1's table).
const MAX_NOMINAL_MM: f64 = 500.0;

/// How much larger an FDM print makes a hole than the model has it, by purpose, in mm of
/// diameter. These are generic starting points for a well-tuned printer and a 0.4 mm nozzle:
/// printed holes come out small, by a few tenths. Each printer, material and orientation wants
/// its own numbers, so a design that needs better ones gives the hole its own FDM value.
/// Keyed by [`Purpose::key`]; the one table the allowances come from.
pub const FDM_ALLOWANCE_MM: &[(&str, f64)] = &[
    ("clearance close", 0.10),
    ("clearance normal", 0.20),
    ("clearance loose", 0.30),
    ("tap", 0.10),
    ("press", 0.05),
    ("slip", 0.15),
    ("iso h6-h7", 0.05),
    ("iso h8-h9", 0.10),
    ("iso h10-h11", 0.20),
];

/// ISO 286-1's standard tolerance grades, in micrometres, for each range of nominal sizes (over
/// the previous row's end, up to and including this row's): the row's end in mm, then IT6, IT7,
/// IT8, IT9, IT10 and IT11.
static IT_UM: &[(f64, u16, u16, u16, u16, u16, u16)] = &[
    (3.0, 6, 10, 14, 25, 40, 60),
    (6.0, 8, 12, 18, 30, 48, 75),
    (10.0, 9, 15, 22, 36, 58, 90),
    (18.0, 11, 18, 27, 43, 70, 110),
    (30.0, 13, 21, 33, 52, 84, 130),
    (50.0, 16, 25, 39, 62, 100, 160),
    (80.0, 19, 30, 46, 74, 120, 190),
    (120.0, 22, 35, 54, 87, 140, 220),
    (180.0, 25, 40, 63, 100, 160, 250),
    (250.0, 29, 46, 72, 115, 185, 290),
    (315.0, 32, 52, 81, 130, 210, 320),
    (400.0, 36, 57, 89, 140, 230, 360),
    (500.0, 40, 63, 97, 155, 250, 400),
];

/// The standard tolerance IT`grade` (6 to 11) for a nominal size, in mm.
fn it_mm(grade: u8, nominal: f64) -> Option<f64> {
    let row = IT_UM.iter().find(|r| nominal <= r.0)?;
    let um = match grade {
        6 => row.1,
        7 => row.2,
        8 => row.3,
        9 => row.4,
        10 => row.5,
        11 => row.6,
        _ => return None,
    };
    Some(f64::from(um) / 1000.0)
}

/// How loosely a bolt sits in an ISO 273 clearance hole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// ISO 273's fine series.
    Close,
    /// ISO 273's medium series.
    Normal,
    /// ISO 273's coarse series.
    Loose,
}

impl Class {
    fn name(self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::Normal => "normal",
            Self::Loose => "loose",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "close" | "fine" => Some(Self::Close),
            "normal" | "medium" => Some(Self::Normal),
            "loose" | "coarse" => Some(Self::Loose),
            _ => None,
        }
    }
}

/// What a hole is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    /// A bolt passes through: ISO 273's hole of `diameter` for the bolt `size`.
    Clearance { class: Class, size: String, diameter: f64 },
    /// A part is pressed in: hole H7 at the model's diameter.
    Press,
    /// A tapped thread, with its nominal drill diameter.
    Tap { thread: String, drill: f64 },
    /// A part slides in: hole H7 at the model's diameter.
    Slip,
    /// An ISO 286 hole class H`grade` at a nominal size.
    Iso { grade: u8, nominal: f64 },
}

/// Why a text is no fit, in the words a refusal gives.
const GRAMMAR: &str =
    "a hole fit is `clearance close|normal|loose M3`, `press`, `slip` or `iso H7 6` (an ISO 286 hole class H6 to H11 and its nominal size in mm)";

impl Purpose {
    /// The fit a text stands for.
    pub fn parse(text: &str) -> Result<Self, String> {
        let t = text.trim();
        if t.is_empty() || t.chars().count() > MAX_TEXT_CHARS {
            return Err(format!("{GRAMMAR}, up to {MAX_TEXT_CHARS} characters"));
        }
        let words: Vec<&str> = t.split_whitespace().collect();
        let head = words.first().map(|w| w.to_ascii_lowercase()).unwrap_or_default();
        match (head.as_str(), words.len()) {
            ("clearance", 3) => {
                let class = Class::parse(words.get(1).copied().unwrap_or_default())
                    .ok_or_else(|| format!("the clearance is close, normal or loose; {GRAMMAR}"))?;
                let size = words.get(2).copied().unwrap_or_default();
                let diameter = clearance_diameter(size, class.name())
                    .ok_or_else(|| format!("ISO 273 has no clearance hole for `{size}`: sizes are M1.6 to M64"))?;
                Ok(Self::Clearance { class, size: size.to_ascii_uppercase(), diameter })
            }
            ("tap", n) if n >= 2 => {
                let wanted = words.get(1..).unwrap_or_default().join(" ");
                let thread = solidcraft_kernel::threads::find(&wanted).map_err(|_| format!("no tapped thread `{wanted}` in the thread catalogue"))?;
                if thread.class.is_some()
                    || (!thread.classes.is_empty() && !thread.classes.iter().any(|c| c.side == solidcraft_kernel::threads::ThreadSide::Internal))
                {
                    return Err("a tap fit needs a thread size for an internal thread, without a tolerance suffix".into());
                }
                let drill = solidcraft_kernel::threads::default_tap_drill(&wanted).map_err(|_| format!("the thread `{wanted}` has no tap drill"))?;
                if !drill.is_finite() || drill <= 0.0 {
                    return Err("the thread has no tap drill".into());
                }
                Ok(Self::Tap { thread: thread.designation, drill })
            }
            ("press", 1) => Ok(Self::Press),
            ("slip", 1) => Ok(Self::Slip),
            _ => Self::iso(&words).ok_or_else(|| GRAMMAR.to_string()),
        }
    }

    /// `iso H7 6`, `H7 6` or `H7 6mm`.
    fn iso(words: &[&str]) -> Option<Self> {
        let words = match words.split_first() {
            Some((first, rest)) if first.eq_ignore_ascii_case("iso") => rest,
            _ => words,
        };
        let [class, size] = words else { return None };
        let grade: u8 = class.strip_prefix(['H', 'h'])?.parse().ok().filter(|g| (6..=11).contains(g))?;
        let nominal: f64 = size.trim_end_matches("mm").trim().parse().ok()?;
        (nominal.is_finite() && (f64::MIN_POSITIVE..=MAX_NOMINAL_MM).contains(&nominal)).then_some(Self::Iso { grade, nominal })
    }

    /// The key of this purpose in [`FDM_ALLOWANCE_MM`].
    fn key(&self) -> String {
        match self {
            Self::Clearance { class, .. } => format!("clearance {}", class.name()),
            Self::Tap { .. } => "tap".to_string(),
            Self::Press => "press".to_string(),
            Self::Slip => "slip".to_string(),
            Self::Iso { grade, .. } if *grade <= 7 => "iso h6-h7".to_string(),
            Self::Iso { grade, .. } if *grade <= 9 => "iso h8-h9".to_string(),
            Self::Iso { .. } => "iso h10-h11".to_string(),
        }
    }

    /// How much larger FDM prints this hole's diameter than the model has it, in mm.
    pub fn fdm_allowance(&self) -> f64 {
        let key = self.key();
        FDM_ALLOWANCE_MM.iter().find(|(k, _)| *k == key).map_or(0.0, |(_, a)| *a)
    }

    /// The diameter the purpose calls for, given the model's own, in mm.
    pub fn diameter(&self, model: f64) -> f64 {
        match self {
            Self::Clearance { diameter, .. } => *diameter,
            Self::Tap { drill, .. } => *drill,
            Self::Press | Self::Slip => model,
            Self::Iso { nominal, .. } => *nominal,
        }
    }

    /// The ISO 286 hole class this purpose carries, with its upper deviation in mm (the lower is
    /// zero for H), if it has one.
    fn class(&self, model: f64) -> Option<(String, f64)> {
        let (grade, nominal) = match self {
            Self::Press | Self::Slip => (7, model),
            Self::Iso { grade, nominal } => (*grade, *nominal),
            Self::Clearance { .. } | Self::Tap { .. } => return None,
        };
        Some((format!("H{grade}"), it_mm(grade, nominal)?))
    }

    /// What the view draws at the hole, and what a file says about it, for a model hole of
    /// diameter `model`.
    pub fn label(&self, model: f64) -> String {
        let dia = format_size(self.diameter(model));
        match self {
            Self::Clearance { class, size, .. } => format!("{size} clearance, {}", class.name()),
            Self::Tap { thread, .. } => format!("{thread} tap"),
            Self::Press => format!("\u{d8}{dia} press fit H7"),
            Self::Slip => format!("\u{d8}{dia} slip fit H7"),
            Self::Iso { grade, .. } => format!("\u{d8}{dia} H{grade}"),
        }
    }

    /// [`Purpose::label`] with the class's limits, as the STEP header carries it.
    pub fn described(&self, model: f64) -> String {
        match self.class(model) {
            Some((_, upper)) => format!("{} (+{}/0)", self.label(model), format_size(upper)),
            None => format!("{}, \u{d8}{}", self.label(model), format_size(self.diameter(model))),
        }
    }
}

/// A length in mm for a label: no trailing noise.
pub fn format_size(x: f64) -> String {
    format!("{}", (x * 1e6).round() / 1e6 + 0.0)
}

/// What a pick on a hole's wall needs again: where the hole is, on the exact body.
#[derive(Clone, Copy, Debug)]
pub struct Hole {
    face: usize,
    /// The middle of the wall on the axis.
    pub mid: solidcraft_kernel::api::Vec3,
    /// The unit vector from the axis to the wall at `mid`'s height.
    radial: solidcraft_kernel::api::Vec3,
    /// The wall's radius, in mm.
    pub radius: f64,
    /// The point of the wall at `mid`'s height, on its `radial` side.
    wall: solidcraft_kernel::api::Vec3,
}

impl Hole {
    pub fn diameter(&self) -> f64 {
        2.0 * self.radius
    }
}

/// The hole whose wall is face `face` of `b`: a cylinder whose material lies outside it and that
/// has two rims (a wall that is only part of the way round is no hole of this kind).
pub fn hole_at(b: &solidcraft_kernel::Body, face: usize) -> Option<Hole> {
    if b.is_mesh() || face >= b.face_count() {
        return None;
    }
    let FaceSurface::Cylinder { radius, .. } = solidcraft_kernel::face_surface(b, face)? else { return None };
    if !(radius.is_finite() && radius > 1e-9) {
        return None;
    }
    let rims: Vec<_> = solidcraft_kernel::face_edge_indices(b, face)
        .into_iter()
        .filter_map(|e| solidcraft_kernel::edge_circle(b, e))
        .filter(|c| (c.radius - radius).abs() <= 1e-6 * (1.0 + radius))
        .collect();
    let first = rims.first()?;
    let far = rims.iter().max_by(|a, c| (a.center - first.center).len().total_cmp(&(c.center - first.center).len()))?;
    if (far.center - first.center).len() < 1e-6 {
        return None;
    }
    let mid = (first.center + far.center) / 2.0;
    let out = first.start - first.center;
    let len = out.len();
    if !(len.is_finite() && len > 1e-9) {
        return None;
    }
    let radial = out / len;
    let wall = mid + radial * radius;
    // The outward normal of a hole's wall points at the axis.
    let n = b.face_normal_at(face, wall).ok()??;
    (n.dot(radial) < 0.0).then_some(Hole { face, mid, radial, radius, wall })
}

/// The model's hole made `allowance` mm wider in diameter, on a copy: the wall moves out by
/// half of it. The result is checked on the exact body (a point between the old and the new
/// wall is now empty), so a kernel that moves it the other way is told apart and tried again
/// the other way.
pub fn widen(b: &solidcraft_kernel::Body, hole: &Hole, allowance: f64) -> Result<solidcraft_kernel::Body, String> {
    if !allowance.is_finite() || allowance <= 0.0 || allowance > 20.0 {
        return Err("hole diameter compensation must be finite and positive, at most 20 mm".into());
    }
    let between = hole.mid + hole.radial * (hole.radius + allowance / 4.0);
    if b.classify_point(between).ok() != Some(PointClass::Inside) {
        return Err("its wall is too thin beside the hole to change".to_string());
    }
    let mut why = String::from("the kernel could not move the wall");
    for sign in [-1.0, 1.0] {
        match solidcraft_kernel::offset_faces(b, &[hole.wall], sign * allowance / 2.0) {
            Ok(made) if made.classify_point(between).ok() == Some(PointClass::Outside) && made.validity().is_empty() => return Ok(made),
            Ok(_) => {}
            Err(e) => why = e.to_string(),
        }
    }
    Err(why)
}

pub fn clearance_table() -> &'static [(f64, f64, f64, f64)] {
    const TABLE: [(f64, f64, f64, f64); 21] = [
        (1.6, 1.7, 1.8, 2.0),
        (2.0, 2.2, 2.4, 2.6),
        (2.5, 2.7, 2.9, 3.1),
        (3.0, 3.2, 3.4, 3.6),
        (4.0, 4.3, 4.5, 4.8),
        (5.0, 5.3, 5.5, 5.8),
        (6.0, 6.4, 6.6, 7.0),
        (8.0, 8.4, 9.0, 10.0),
        (10.0, 10.5, 11.0, 12.0),
        (12.0, 13.0, 13.5, 14.5),
        (14.0, 15.0, 15.5, 16.5),
        (16.0, 17.0, 17.5, 18.5),
        (20.0, 21.0, 22.0, 24.0),
        (24.0, 25.0, 26.0, 28.0),
        (30.0, 31.0, 33.0, 35.0),
        (36.0, 37.0, 39.0, 42.0),
        (42.0, 43.0, 45.0, 48.0),
        (48.0, 50.0, 52.0, 56.0),
        (56.0, 58.0, 62.0, 66.0),
        (60.0, 62.0, 66.0, 70.0),
        (64.0, 66.0, 70.0, 74.0),
    ];
    &TABLE
}

/// The bolt sizes [`clearance_diameter`] knows, as `clearance` takes them (`M1.6` to `M64`), for a
/// size list in a dialog.
pub fn clearance_sizes() -> Vec<String> {
    clearance_table().iter().map(|r| format!("M{}", r.0)).collect()
}

/// ISO 273 clearance hole diameter (mm) for a metric bolt size (`M4`, or `M4x0.7` with the pitch)
/// and a fit: `close`, `normal` or `loose` (`fine`, `medium`, `coarse` are older names). `None` for
/// a size or fit outside the table.
pub fn clearance_diameter(size: &str, fit: &str) -> Option<f64> {
    let t = size.trim().trim_start_matches(['M', 'm']);
    let d: f64 = t.split(['x', 'X']).next()?.trim().parse().ok()?;
    let row = clearance_table().iter().find(|r| (r.0 - d).abs() < 1e-9)?;
    match fit {
        "close" | "fine" => Some(row.1),
        "normal" | "medium" => Some(row.2),
        "loose" | "coarse" => Some(row.3),
        _ => None,
    }
}

#[cfg(test)]
mod tests;

/// Compensate a hole only if its non-adjacent walls retain the setup's minimum thickness.
pub fn compensate(body: &solidcraft_kernel::Body, hole: &Hole, allowance: f64, min_wall: f64) -> Result<solidcraft_kernel::Body, String> {
    if !(0.0..=100.0).contains(&min_wall) {
        return Err("minimum wall must be from 0 to 100 mm".into());
    }
    let edges = solidcraft_kernel::face_edge_indices(body, hole.face);
    if min_wall > 0.0 {
        for face in 0..body.face_count() {
            if face == hole.face || solidcraft_kernel::face_edge_indices(body, face).iter().any(|e| edges.contains(e)) {
                continue;
            }
            let distance = solidcraft_kernel::faces_closest(body, &[hole.face], body, &[face])
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "the wall thickness could not be measured".to_string())?;
            if distance.distance > 1e-6 && distance.distance - allowance / 2.0 < min_wall {
                return Err(format!("hole compensation would leave less than the minimum wall of {min_wall} mm"));
            }
        }
    }
    widen(body, hole, allowance)
}
