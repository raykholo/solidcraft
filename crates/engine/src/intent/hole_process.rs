//! The hole process, the second kind of manufacturing intent: one hole, two ways. Under CNC the
//! hole is a tapped thread (`M3x0.5`, a depth); under FDM it is the bore of a heat-set insert
//! (chosen from an insert preset, with its bore diameter, depth and optional lead-in chamfer).
//! The model's hole is the nominal one and never changes:
//!
//! - the view draws a thread callout (dashed rings and the designation) in a CNC setup, and the
//!   bore as a translucent solid with its label (`M3 insert`) in an FDM setup;
//! - an export from (or through) an FDM setup enlarges the hole to the insert's bore on its own
//!   copy, in any format;
//! - an export from a CNC setup gives its copy a cosmetic thread on the hole, the same record a
//!   Hole's tapped thread evaluates to, and never changes a shape.
//!
//! An insert whose bore would leave the body invalid, or a wall thinner than the FDM profile's
//! minimum wall, is refused for that hole alone (`copy.skip`); the rest of the setup applies.
//!
//! # Detection
//!
//! The search lists every round hole (an internal cylinder between two circular rims with an open
//! end, found on the exact faces) and nothing applies by itself: the kind is **manual** (its
//! items apply only when switched `on`, see [`IntentKind::auto_applies`]). A hole's diameter
//! alone does not say how it is made, so no hole is guessed to be a threaded one. An item with no
//! value of its own takes what the other mode or the diameter says: the thread whose tap drill
//! the hole's diameter matches, the insert preset of the same size.
//!
//! # Values
//!
//! A value is a set of fields ([`IntentValue::Fields`]): CNC `{thread?, depth?}` and FDM
//! `{preset?, bore_diameter?, bore_depth?, chamfer?}` (the typed forms are
//! [`HoleProcessCnc`] and [`HoleProcessFdm`] in the command schema).
//!
//! # Insert presets
//!
//! The presets are generic: rounded diameters and depths of the brass, knurled, metric heat-set
//! inserts that makers' guides commonly give for printed parts, with room for the plastic that
//! the insert displaces. They are not a vendor's table, copy no catalogue and are a starting
//! point: a different insert takes its own numbers as overrides.

use std::f64::consts::TAU;
use std::sync::Arc;

use serde_json::{Map, Value};
use solidcore_record::{Loop2, Plane, Region2, Vec2, Vec3};
use solidcraft_doc::thread_forms::{ThreadForm, ThreadHand};
use solidcraft_doc::{Document, FabricationMode, FdmSettings, IntentSetup, IntentValue, ModelBody, TappedThread, TappedThreadFamily, ThreadInfo};
use solidcraft_geom::prelude::*;
use solidcraft_io::Format;
use solidcraft_kernel::{BoolOp, PointClass};

use super::{Ctx, Entry, ExportCopy, IntentKind, OverlayShape, Preset, Solids, Suggestion};
use crate::schema::intent::{HoleProcessCnc, HoleProcessFdm};

/// The kind's id in the design file and the commands.
pub const ID: &str = "hole_process";

/// Where the preset numbers come from.
const SOURCE: &str = "generic: rounded bore sizes of metric brass heat-set inserts as makers' guides commonly give them for printed parts; not a vendor table, override per item for a specific insert";

/// A heat-set insert size: the bore it is pressed into.
pub struct InsertPreset {
    /// What a value names it by.
    pub id: &'static str,
    /// What the user sees.
    pub label: &'static str,
    /// The thread's major diameter in mm (what the insert takes).
    pub major: f64,
    /// The bore's diameter in mm.
    pub bore_diameter: f64,
    /// The bore's depth from the entry in mm (the insert's length and room for the melt).
    pub bore_depth: f64,
    /// The lead-in chamfer at the entry in mm.
    pub chamfer: f64,
}

/// The presets, smallest first.
pub const INSERT_PRESETS: &[InsertPreset] = &[
    InsertPreset { id: "m2", label: "M2", major: 2.0, bore_diameter: 3.2, bore_depth: 4.0, chamfer: 0.2 },
    InsertPreset { id: "m2_5", label: "M2.5", major: 2.5, bore_diameter: 3.6, bore_depth: 5.5, chamfer: 0.3 },
    InsertPreset { id: "m3", label: "M3", major: 3.0, bore_diameter: 4.0, bore_depth: 5.7, chamfer: 0.4 },
    InsertPreset { id: "m4", label: "M4", major: 4.0, bore_diameter: 5.6, bore_depth: 8.0, chamfer: 0.5 },
    InsertPreset { id: "m5", label: "M5", major: 5.0, bore_diameter: 6.4, bore_depth: 9.5, chamfer: 0.5 },
];

/// The preset a value names.
fn preset_by_id(id: &str) -> Option<&'static InsertPreset> {
    INSERT_PRESETS.iter().find(|p| p.id == id)
}

/// The preset for a thread of this major diameter.
fn preset_by_major(major: f64) -> Option<&'static InsertPreset> {
    INSERT_PRESETS.iter().find(|p| (p.major - major).abs() < 1e-9)
}

/// The metric thread of this major diameter (the coarse one first).
fn thread_by_major(major: f64) -> Option<TappedThread> {
    solidcraft_doc::tapped_thread_sizes(TappedThreadFamily::Metric).into_iter().find(|t| (t.major_diameter - major).abs() < 1e-9)
}

/// The metric thread whose tap drill a hole of this diameter matches (within the drill's range
/// and a few hundredths of a mm).
fn thread_by_diameter(diameter: f64) -> Option<TappedThread> {
    solidcraft_doc::tapped_thread_sizes(TappedThreadFamily::Metric).into_iter().find(|t| {
        let (lo, hi) = t.drill_range();
        diameter >= lo - 0.02 && diameter <= hi + 0.02
    })
}

/// The hole process kind.
pub struct HoleProcess;

/// What the search found about one hole, for drawing and applying it.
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

/// A CNC hole as its values and the hole make it.
#[derive(Clone, Debug)]
struct Cnc {
    thread: TappedThread,
    depth: f64,
}

/// An FDM hole as its values and the hole make it.
#[derive(Clone, Debug)]
struct Fdm {
    label: String,
    bore_diameter: f64,
    bore_depth: f64,
    chamfer: f64,
}

/// Millimetres to a nanometre (and no negative zero): readable output.
fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6 + 0.0
}

fn arr(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

/// A value's fields as the JSON object the typed forms read.
fn fields_json(value: &IntentValue) -> Result<Value, String> {
    let IntentValue::Fields { fields } = value else {
        return Err("the hole process takes `fields`: cnc {thread?, depth?}, fdm {preset?, bore_diameter?, bore_depth?, chamfer?}".to_string());
    };
    let mut out = Map::new();
    for (name, v) in fields {
        let j = match v {
            IntentValue::Number { value } => serde_json::Number::from_f64(*value).map(Value::Number).ok_or_else(|| format!("`{name}` must be a finite number"))?,
            IntentValue::Text { value } => Value::String(value.clone()),
            IntentValue::Flag { value } => Value::Bool(*value),
            IntentValue::Fields { .. } => return Err(format!("`{name}` must be a number or text")),
        };
        out.insert(name.clone(), j);
    }
    Ok(Value::Object(out))
}

/// A length that must be above `lo` and at most `hi` (mm).
fn within(name: &str, x: f64, lo: f64, hi: f64) -> Result<f64, String> {
    if x.is_finite() && x > lo && x <= hi { Ok(x) } else { Err(format!("`{name}` must be more than {lo} and at most {hi} mm")) }
}

/// A CNC value, checked.
fn cnc_of(value: &IntentValue) -> Result<(HoleProcessCnc, Option<TappedThread>), String> {
    let v: HoleProcessCnc = serde_json::from_value(fields_json(value)?).map_err(|e| format!("a CNC hole value is {{thread?, depth?}}: {e}"))?;
    let thread = match &v.thread {
        Some(t) => Some(solidcraft_doc::parse_tapped_thread(t).ok_or_else(|| format!("`{t}` is not a thread of the tapped-hole catalogue (write it as M3x0.5)"))?),
        None => None,
    };
    if let Some(d) = v.depth {
        within("depth", d, 0.0, 1000.0)?;
    }
    Ok((v, thread))
}

/// An FDM value, checked.
fn fdm_of(value: &IntentValue) -> Result<(HoleProcessFdm, Option<&'static InsertPreset>), String> {
    let v: HoleProcessFdm =
        serde_json::from_value(fields_json(value)?).map_err(|e| format!("an FDM hole value is {{preset?, bore_diameter?, bore_depth?, chamfer?}}: {e}"))?;
    let preset = match &v.preset {
        Some(id) => {
            let known: Vec<&str> = INSERT_PRESETS.iter().map(|p| p.id).collect();
            Some(preset_by_id(id).ok_or_else(|| format!("no insert preset `{id}` (known: {})", known.join(", ")))?)
        }
        None => None,
    };
    if let Some(d) = v.bore_diameter {
        within("bore_diameter", d, 0.5 - 1e-9, 100.0)?;
    }
    if let Some(d) = v.bore_depth {
        within("bore_depth", d, 0.0, 1000.0)?;
    }
    if let Some(c) = v.chamfer
        && !(c.is_finite() && (0.0..=10.0).contains(&c))
    {
        return Err("`chamfer` must be from 0 to 10 mm".to_string());
    }
    Ok((v, preset))
}

/// The two values an item holds, if any.
fn saved<'a>(doc: &'a Document, body: &str, first: &str) -> (Option<&'a IntentValue>, Option<&'a IntentValue>) {
    let item = doc.manufacturing_intent.item(ID, body, first);
    (item.and_then(|x| x.values.get(&FabricationMode::Cnc)), item.and_then(|x| x.values.get(&FabricationMode::Fdm)))
}

/// The thread of a hole in CNC: its own value, else the size of the FDM insert, else the thread
/// whose tap drill the hole's diameter matches.
fn resolve_cnc(doc: &Document, body: &str, first: &str, hole: &HoleData) -> Result<Cnc, String> {
    let (cnc, fdm) = saved(doc, body, first);
    let own = match cnc {
        Some(v) => Some(cnc_of(v)?),
        None => None,
    };
    let thread = match own.as_ref().and_then(|(_, t)| t.clone()) {
        Some(t) => t,
        None => {
            let from_insert = match fdm {
                Some(v) => fdm_of(v)?.1.and_then(|p| thread_by_major(p.major)),
                None => None,
            };
            match from_insert.or_else(|| thread_by_diameter(hole.radius * 2.0)) {
                Some(t) => t,
                None => {
                    return Err(format!(
                        "no thread of the catalogue has a tap drill near the hole's diameter {} mm: give `value.fields.thread` (such as M3x0.5)",
                        round(hole.radius * 2.0)
                    ));
                }
            }
        }
    };
    let depth = own.as_ref().and_then(|(v, _)| v.depth).map_or(hole.length, |d| d.min(hole.length));
    Ok(Cnc { thread, depth })
}

/// The insert of a hole in FDM: its own preset and numbers, else the preset of the CNC thread's
/// size, else the preset of the thread whose tap drill the hole's diameter matches.
fn resolve_fdm(doc: &Document, body: &str, first: &str, hole: &HoleData) -> Result<Fdm, String> {
    let (cnc, fdm) = saved(doc, body, first);
    let own = match fdm {
        Some(v) => Some(fdm_of(v)?),
        None => None,
    };
    let overrides = own.as_ref().map(|(v, _)| v);
    let named = own.as_ref().and_then(|(_, p)| *p);
    let preset = match named {
        Some(p) => Some(p),
        None => {
            let thread = match cnc {
                Some(v) => cnc_of(v)?.1,
                None => None,
            };
            thread.or_else(|| thread_by_diameter(hole.radius * 2.0)).and_then(|t| preset_by_major(t.major_diameter))
        }
    };
    let bore_diameter = overrides.and_then(|v| v.bore_diameter).or(preset.map(|p| p.bore_diameter));
    let bore_depth = overrides.and_then(|v| v.bore_depth).or(preset.map(|p| p.bore_depth));
    let (Some(bore_diameter), Some(bore_depth)) = (bore_diameter, bore_depth) else {
        return Err(format!(
            "no insert preset matches the hole's diameter {} mm: give `value.fields.preset` (m2, m2_5, m3, m4, m5) or `bore_diameter` and `bore_depth`",
            round(hole.radius * 2.0)
        ));
    };
    let chamfer = overrides.and_then(|v| v.chamfer).or(preset.map(|p| p.chamfer)).unwrap_or(0.0);
    let label = match preset {
        Some(p) => format!("{} insert", p.label),
        None => format!("\u{d8}{} insert", round(bore_diameter)),
    };
    Ok(Fdm { label, bore_diameter, bore_depth, chamfer })
}

/// The round holes of a body, found on its exact faces: an internal cylinder between two
/// circular rims with an open end. The entry is the open rim (of a through hole, the one nearer
/// the top along `up`).
fn holes(b: &ModelBody, up: Vec3) -> Vec<(usize, HoleData)> {
    let mut out = Vec::new();
    if b.body.is_mesh() {
        return out;
    }
    for face in 0..b.body.face_count() {
        if out.len() >= 4096 {
            break;
        }
        let Some(c) = solidcraft_kernel::cylinder_between_rims(&b.body, face) else { continue };
        if !c.internal || !(c.radius.is_finite() && c.radius > 1e-6) || !(c.end - c.start > 1e-6) {
            continue;
        }
        let axis = Vec3::from(c.axis);
        let (low, high) = (c.axis_point + axis * c.start, c.axis_point + axis * c.end);
        let open = |p: Vec3| matches!(b.body.classify_point(p), Ok(PointClass::Outside));
        let (low_open, high_open) = (open(low), open(high));
        // The entry end, and the direction from it into the hole.
        let from_low = match (low_open, high_open) {
            (false, false) => continue,
            (true, false) => true,
            (false, true) => false,
            (true, true) => low.dot(up) >= high.dot(up),
        };
        let (entry, inward) = if from_low { (low, axis) } else { (high, -axis) };
        out.push((face, HoleData { entry, inward, radius: c.radius, length: c.end - c.start }));
    }
    out
}

/// Two unit vectors across the hole's axis.
fn across(inward: Vec3) -> (Vec3, Vec3) {
    let u = inward.any_perp().normalized().unwrap_or(Vec3::X);
    let v = inward.cross(u).normalized().unwrap_or(Vec3::Y);
    (u, v)
}

/// A dashed ring set along the hole: the callout of a thread.
fn thread_shapes(hole: &HoleData, cnc: &Cnc) -> Vec<OverlayShape> {
    const RINGS: usize = 6;
    const DASHES: usize = 12;
    let (u, v) = across(hole.inward);
    let r = cnc.thread.major_diameter / 2.0;
    let at = |s: f64, a: f64| hole.entry + hole.inward * s + (u * a.cos() + v * a.sin()) * r;
    let mut out = Vec::new();
    for k in 0..RINGS {
        let s = cnc.depth * (k as f64 + 0.5) / RINGS as f64;
        let phase = k as f64 * 0.35;
        for d in 0..DASHES {
            let a0 = phase + TAU * d as f64 / DASHES as f64;
            let points = (0..4).map(|i| arr(at(s, a0 + 0.55 * TAU / DASHES as f64 * f64::from(i) / 3.0))).collect();
            out.push(OverlayShape::Polyline { points, closed: false });
        }
    }
    out.push(OverlayShape::Label { at: arr(hole.entry + u * (r * 1.6 + 1.0)), text: cnc.thread.designation.clone() });
    out
}

/// The insert's bore as a revolved solid, from `ext` above the hole's entry down the hole's axis
/// (with its lead-in chamfer): the tool a copy is cut with, and the solid the view draws.
fn bore_tool(hole: &HoleData, fdm: &Fdm, ext: f64) -> Result<solidcraft_kernel::Body, String> {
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

/// The insert's bore as a translucent solid (the view tessellates it like any model body), with
/// its label.
fn bore_shapes(hole: &HoleData, fdm: &Fdm) -> Vec<OverlayShape> {
    let (u, _) = across(hole.inward);
    let r = fdm.bore_diameter / 2.0;
    let mut shapes = Vec::new();
    if let Ok(tool) = bore_tool(hole, fdm, 0.0) {
        shapes.push(OverlayShape::Solid(Solids(vec![Arc::new(ModelBody::new("Insert bore".into(), tool, 0))])));
    }
    shapes.push(OverlayShape::Label { at: arr(hole.entry + u * (r * 1.4 + 1.0)), text: fdm.label.clone() });
    shapes
}

impl IntentKind for HoleProcess {
    fn id(&self) -> &'static str {
        ID
    }

    fn modes(&self) -> &'static [FabricationMode] {
        &[FabricationMode::Fdm, FabricationMode::Cnc]
    }

    fn value_modes(&self) -> &'static [FabricationMode] {
        &[FabricationMode::Fdm, FabricationMode::Cnc]
    }

    fn auto_applies(&self) -> bool {
        false
    }

    fn check_value(&self, mode: FabricationMode, value: &IntentValue) -> Result<(), String> {
        match mode {
            FabricationMode::Cnc => cnc_of(value).map(|_| ()),
            FabricationMode::Fdm => fdm_of(value).map(|_| ()),
            FabricationMode::None => Err("the hole process has no value in the none mode".to_string()),
        }
    }

    fn presets(&self) -> Vec<Preset> {
        INSERT_PRESETS
            .iter()
            .map(|p| Preset {
                id: p.id.to_string(),
                mode: FabricationMode::Fdm,
                label: format!("{} heat-set insert", p.label),
                values: vec![
                    ("bore_diameter".to_string(), p.bore_diameter),
                    ("bore_depth".to_string(), p.bore_depth),
                    ("chamfer".to_string(), p.chamfer),
                ],
                source: SOURCE.to_string(),
            })
            .collect()
    }

    fn detect(&self, cx: &Ctx) -> Result<Vec<Suggestion>, String> {
        let up = {
            let d = cx.profile.direction;
            Vec3::new(d[0], d[1], d[2])
        };
        let mut out = Vec::new();
        for b in &cx.state.bodies {
            let names = solidcraft_doc::naming::face_names(b);
            for (face, hole) in holes(b, up) {
                let Some(name) = names.get(face).map(|n| solidcraft_doc::naming::strip_piece(n).to_string()) else { continue };
                let body = b.definition_name().to_string();
                // What this hole is in the mode being read: its thread, its insert, or a plain hole.
                let variant = match cx.mode {
                    FabricationMode::Cnc => resolve_cnc(cx.doc, &body, &name, &hole).ok().map(|c| c.thread.designation),
                    FabricationMode::Fdm => resolve_fdm(cx.doc, &body, &name, &hole).ok().map(|f| f.label),
                    FabricationMode::None => None,
                };
                out.push(Suggestion {
                    instance: b.name.clone(),
                    body,
                    target: vec![name],
                    faces: vec![face],
                    variant: variant.unwrap_or_else(|| "hole".to_string()),
                    at: Some([round(hole.entry.x), round(hole.entry.y), round(hole.entry.z)]),
                    radius_mm: Some(round(hole.radius)),
                    data: Arc::new(hole),
                });
            }
        }
        Ok(out)
    }

    fn overlay(&self, cx: &Ctx, entry: &Entry) -> Vec<OverlayShape> {
        let Some(hole) = entry.data::<HoleData>() else { return Vec::new() };
        let first = entry.target.first().map_or("", String::as_str);
        match cx.mode {
            FabricationMode::Cnc => resolve_cnc(cx.doc, &entry.body, first, hole).map(|c| thread_shapes(hole, &c)).unwrap_or_default(),
            FabricationMode::Fdm => resolve_fdm(cx.doc, &entry.body, first, hole).map(|f| bore_shapes(hole, &f)).unwrap_or_default(),
            FabricationMode::None => Vec::new(),
        }
    }

    fn apply_on_copy(&self, doc: &Document, setup: &IntentSetup, entries: &[&Entry], _format: Format, copy: &mut ExportCopy) {
        for e in entries {
            let Some(hole) = e.data::<HoleData>() else { continue };
            let first = e.target.first().map_or("", String::as_str);
            let result = match setup.process {
                FabricationMode::Fdm => resolve_fdm(doc, &e.body, first, hole).and_then(|f| bore(copy, &e.instance, hole, &f, &setup.profile)),
                FabricationMode::Cnc => resolve_cnc(doc, &e.body, first, hole).map(|c| thread(copy, &e.instance, hole, &c)).map(|()| None),
                FabricationMode::None => Ok(None),
            };
            match result {
                Ok(Some(note)) => copy.warn(format!("`{}`: the hole at `{first}`: {note}", e.instance)),
                Ok(None) => {}
                Err(why) => copy.skip(ID, e, why),
            }
        }
    }
}

/// Give the export copy's body a cosmetic thread on the hole: the record a Hole's tapped thread
/// evaluates to. No shape changes.
fn thread(copy: &mut ExportCopy, instance: &str, hole: &HoleData, cnc: &Cnc) {
    let Some(axis) = solidcraft_geom::UnitVec3::new(hole.inward) else { return };
    let feature = copy.state.bodies.iter().find(|b| b.name == instance).map_or(0, |b| b.feature);
    let t = &cnc.thread;
    copy.state.threads.push(ThreadInfo {
        feature,
        body: instance.to_string(),
        designation: t.designation.clone(),
        major_diameter: t.major_diameter,
        radius: hole.radius,
        pitch: t.pitch,
        internal: true,
        axis_point: hole.entry,
        axis,
        start: 0.0,
        end: cnc.depth,
        form: ThreadForm::of_designation(&t.designation).unwrap_or_default(),
        hand: ThreadHand::default(),
        starts: 1,
    });
}

/// Whether a wall of at least `min_wall` stands round the bore: sample the old body at that
/// distance from the bore's axis, at three depths and round the circle; any point in the open
/// means the bore leaves less than the minimum.
fn keeps_wall(old: &ModelBody, hole: &HoleData, fdm: &Fdm, min_wall: f64) -> bool {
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
            if matches!(old.body.classify_point(p), Ok(PointClass::Outside)) {
                return false;
            }
        }
    }
    true
}

/// Enlarge the export copy's hole to the insert's bore: a revolved tool (the bore, with its
/// lead-in chamfer) cut from the copy's body, from the hole's entry. Refused (`Err`) when the
/// cut would not leave a valid solid or would thin a wall below `profile.min_wall`; `Ok(note)`
/// when it applied with something to say.
fn bore(copy: &mut ExportCopy, instance: &str, hole: &HoleData, fdm: &Fdm, profile: &FdmSettings) -> Result<Option<String>, String> {
    let r = fdm.bore_diameter / 2.0;
    if r <= hole.radius + 1e-6 {
        return Ok(Some(format!(
            "it is already {} mm wide, as wide as the insert's bore ({} mm): left as it is",
            round(hole.radius * 2.0),
            round(fdm.bore_diameter)
        )));
    }
    let depth = fdm.bore_depth.min(hole.length);
    let at = copy.state.bodies.iter().position(|b| b.name == instance).ok_or("the body is not in the export")?;
    let old = copy.state.bodies.get(at).ok_or("the body is not in the export")?;
    if !keeps_wall(old, hole, fdm, profile.min_wall) {
        return Err(format!("the bore would leave a wall thinner than the setup's minimum of {} mm", round(profile.min_wall)));
    }
    let ext = (old.body.size() * 1e-4).max(1e-3);
    let tool = bore_tool(hole, fdm, ext)?;
    let cut = solidcraft_kernel::boolean(&old.body, &tool, BoolOp::Cut).map_err(|e| e.to_string())?.ok_or("cutting the bore leaves nothing of the body")?;
    if let Some(first) = cut.validity().first() {
        return Err(format!("`{instance}` would not be a valid solid with the bore: {first}"));
    }
    // The colour and look carry over; the paint of single faces is by face number, which the cut renumbers.
    let paint = old.body.paint().cloned().map(|mut p| {
        p.faces.clear();
        p
    });
    let cut = cut.with_color(old.body.color()).with_paint(paint);
    let mut made = ModelBody::new(old.name.clone(), cut, old.feature);
    made.source_name = old.source_name.clone();
    made.source_transform = old.source_transform;
    made.component = old.component;
    made.transferred = old.transferred;
    made.split_from = old.split_from.clone();
    made.imported = old.imported.clone();
    made.envelope = old.envelope;
    made.sheet = old.sheet;
    if let Some(slot) = copy.state.bodies.get_mut(at) {
        *slot = made;
    }
    Ok((fdm.bore_depth > depth + 1e-6).then(|| {
        format!("the hole is {} mm long, shorter than the insert's bore ({} mm): the bore is cut to the hole's length", round(hole.length), round(fdm.bore_depth))
    }))
}
