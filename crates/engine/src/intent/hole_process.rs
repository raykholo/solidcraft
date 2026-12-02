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
//! `{preset?, bore_diameter?, bore_depth?, chamfer?}` or `{thread, depth?}` for a tap-drill pilot (the typed forms are
//! [`HoleProcessCnc`] and [`HoleProcessFdm`] in the command schema).
//!
//! # Insert presets
//!
//! The presets are generic: rounded diameters and depths of the brass, knurled, metric heat-set
//! inserts that makers' guides commonly give for printed parts, with room for the plastic that
//! the insert displaces. They are not a vendor's table, copy no catalogue and are a starting
//! point: a different insert takes its own numbers as overrides.

use std::sync::Arc;

use serde_json::{Map, Value};
use solidcraft_doc::thread_forms::{ScrewThread, ThreadHand, ThreadItem};
use solidcraft_doc::{Document, FabricationMode, FdmSettings, IntentSetup, IntentValue, ModelBody, ThreadInfo};
use solidcraft_hole_process::{Cnc as ThreadDisplay, Fdm, HoleData, bore_tool, holes, keeps_wall};
use solidcraft_io::Format;
use solidcraft_kernel::BoolOp;
use solidcraft_kernel::api::Vec3;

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

fn metric_threads() -> Vec<ScrewThread> {
    solidcraft_doc::thread_forms::series_sizes(ThreadItem::IsoMetricCoarse)
        .into_iter()
        .filter_map(|s| solidcraft_doc::tapped_thread(&s).ok())
        .collect()
}

/// The metric thread of this major diameter (the coarse one first).
fn thread_by_major(major: f64) -> Option<ScrewThread> {
    metric_threads().into_iter().find(|t| (t.major_diameter - major).abs() < 1e-9)
}

/// The metric thread whose tap drill a hole of this diameter matches (within the drill's range
/// and a few hundredths of a mm).
fn thread_by_diameter(diameter: f64) -> Option<ScrewThread> {
    metric_threads().into_iter().find(|t| {
        let Ok((lo, hi)) = t.drill_range(None) else { return false };
        diameter >= lo - 0.02 && diameter <= hi + 0.02
    })
}

/// The hole process kind.
pub struct HoleProcess;

/// Resolved document thread; only its display data crosses into the feature crate.
#[derive(Clone, Debug)]
struct Cnc {
    thread: ScrewThread,
    depth: f64,
}

impl Cnc {
    fn display(&self) -> ThreadDisplay {
        ThreadDisplay { designation: self.thread.designation.clone(), major_diameter: self.thread.major_diameter, depth: self.depth }
    }
}

/// Millimetres to a nanometre (and no negative zero): readable output.
fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6 + 0.0
}

/// A value's fields as the JSON object the typed forms read.
fn fields_json(value: &IntentValue) -> Result<Value, String> {
    let IntentValue::Fields { fields } = value else {
        return Err("the hole process takes `fields`: cnc {thread?, depth?}, fdm {preset?, bore_diameter?, bore_depth?, chamfer?}".to_string());
    };
    let mut out = Map::new();
    for (name, v) in fields {
        let j = match v {
            IntentValue::Number { value } => {
                serde_json::Number::from_f64(*value).map(Value::Number).ok_or_else(|| format!("`{name}` must be a finite number"))?
            }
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
fn cnc_of(value: &IntentValue) -> Result<(HoleProcessCnc, Option<ScrewThread>), String> {
    let v: HoleProcessCnc = serde_json::from_value(fields_json(value)?).map_err(|e| format!("a CNC hole value is {{thread?, depth?}}: {e}"))?;
    let thread = match &v.thread {
        Some(t) => {
            Some(solidcraft_doc::tapped_thread(t).map_err(|_| format!("`{t}` is not a thread of the tapped-hole catalogue (write it as M3x0.5)"))?)
        }
        None => None,
    };
    if let Some(d) = v.depth {
        within("depth", d, 0.0, 1000.0)?;
    }
    Ok((v, thread))
}

/// An FDM value, checked.
fn fdm_of(value: &IntentValue) -> Result<(HoleProcessFdm, Option<&'static InsertPreset>), String> {
    let v: HoleProcessFdm = serde_json::from_value(fields_json(value)?)
        .map_err(|e| format!("an FDM hole value is {{preset?, bore_diameter?, bore_depth?, chamfer?}} or {{thread, depth?}}: {e}"))?;
    if let Some(t) = &v.thread {
        solidcraft_doc::tapped_thread(t)?;
        if v.preset.is_some() || v.bore_diameter.is_some() || v.bore_depth.is_some() || v.chamfer.is_some() {
            return Err("give either a thread pilot or an insert recipe".into());
        }
    }
    if let Some(depth) = v.depth {
        within("depth", depth, 0.0, 1000.0)?;
    }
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
                Some(v) => {
                    let (recipe, preset) = fdm_of(v)?;
                    if let Some(t) = recipe.thread { Some(solidcraft_doc::tapped_thread(&t)?) } else { preset.and_then(|p| thread_by_major(p.major)) }
                }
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
    if let Some((v, _)) = &own
        && let Some(name) = &v.thread
    {
        let thread = solidcraft_doc::tapped_thread(name)?;
        return Ok(Fdm {
            label: format!("{} tap drill", thread.designation),
            bore_diameter: thread.tap_drill()?,
            bore_depth: v.depth.unwrap_or(hole.length),
            chamfer: 0.0,
        });
    }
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
            for (face, hole) in holes(&b.body, up) {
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

    fn no_longer_fits(&self, cx: &Ctx, entry: &Entry) -> Option<(String, Option<f64>)> {
        let hole = entry.data::<HoleData>()?;
        let first = entry.target.first()?;
        if cx.mode == FabricationMode::Fdm {
            let fdm = match resolve_fdm(cx.doc, &entry.body, first, hole) {
                Ok(fdm) => fdm,
                Err(reason) => return Some((reason, None)),
            };
            let body = cx.state.bodies.iter().find(|b| b.name == entry.instance)?;
            if !keeps_wall(&body.body, hole, &fdm, cx.profile.min_wall) {
                return Some(("the insert bore would leave less than the setup's minimum wall".into(), None));
            }
        } else if let Err(reason) = resolve_cnc(cx.doc, &entry.body, first, hole) {
            return Some((reason, None));
        }
        None
    }

    fn overlay(&self, cx: &Ctx, entry: &Entry) -> Vec<OverlayShape> {
        let Some(hole) = entry.data::<HoleData>() else { return Vec::new() };
        let first = entry.target.first().map_or("", String::as_str);
        match cx.mode {
            FabricationMode::Cnc => resolve_cnc(cx.doc, &entry.body, first, hole)
                .map(|c| solidcraft_hole_process::thread_shapes(hole, &c.display()).into_iter().map(shape).collect())
                .unwrap_or_default(),
            FabricationMode::Fdm => resolve_fdm(cx.doc, &entry.body, first, hole)
                .map(|f| solidcraft_hole_process::bore_shapes(hole, &f).into_iter().map(shape).collect())
                .unwrap_or_default(),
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
        series: t.series,
        class: t.class.clone(),
        hand: if t.left_hand { ThreadHand::Left } else { ThreadHand::Right },
        starts: t.starts,
    });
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
    if !keeps_wall(&old.body, hole, fdm, profile.min_wall) {
        return Err(format!("the bore would leave a wall thinner than the setup's minimum of {} mm", round(profile.min_wall)));
    }
    let ext = (old.body.size() * 1e-4).max(1e-3);
    let tool = bore_tool(hole, fdm, ext)?;
    let cut =
        solidcraft_kernel::boolean(&old.body, &tool, BoolOp::Cut).map_err(|e| e.to_string())?.ok_or("cutting the bore leaves nothing of the body")?;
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
        format!(
            "the hole is {} mm long, shorter than the insert's bore ({} mm): the bore is cut to the hole's length",
            round(hole.length),
            round(fdm.bore_depth)
        )
    }))
}

fn shape(s: solidcraft_hole_process::Shape) -> OverlayShape {
    match s {
        solidcraft_hole_process::Shape::Solid(b) => OverlayShape::Solid(Solids(vec![Arc::new(ModelBody::new("Insert bore".into(), b, 0))])),
        solidcraft_hole_process::Shape::Polyline { points, closed } => OverlayShape::Polyline { points, closed },
        solidcraft_hole_process::Shape::Label { at, text } => OverlayShape::Label { at, text },
    }
}
