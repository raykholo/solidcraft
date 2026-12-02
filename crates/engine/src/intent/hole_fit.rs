//! Hole fits adapt shared fit values to the active setup, without changing the model.
use super::{Ctx, Entry, ExportCopy, IntentKind, OverlayShape, Suggestion};
use solidcraft_doc::{Document, FabricationMode, IntentValue, ModelBody};
use solidcraft_hole_fits::{Hole, Purpose, compensate, hole_at};
use solidcraft_io::Format;
use std::sync::Arc;
pub const ID: &str = "hole_fit";
pub struct HoleFit;
const SIZE_NOTE_MM: f64 = 0.005;
const GRAMMAR: &str = "give a hole fit as text: clearance normal M3, press, slip or iso H7 6";
fn num(x: f64) -> String {
    solidcraft_hole_fits::format_size(x)
}
/// One shared fit, stored under `none`, read by every process.
fn fit(doc: &Document, body: &str, face: &str, _mode: FabricationMode) -> Result<Option<Purpose>, String> {
    let Some(item) = doc.manufacturing_intent.item(ID, body, face) else { return Ok(None) };
    match item.values.get(&FabricationMode::None) {
        None => Ok(None),
        Some(IntentValue::Text { value }) => Purpose::parse(value).map(Some),
        Some(IntentValue::Number { .. } | IntentValue::Flag { .. }) => Err(GRAMMAR.to_string()),
    }
}

fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6 + 0.0
}

fn suggestion(b: &ModelBody, face_name: String, face: usize, hole: Hole) -> Suggestion {
    Suggestion {
        instance: b.name.clone(),
        body: b.definition_name().to_string(),
        target: vec![face_name],
        faces: vec![face],
        variant: "hole".to_string(),
        at: Some([round(hole.mid.x), round(hole.mid.y), round(hole.mid.z)]),
        radius_mm: Some(round(hole.radius)),
        data: Arc::new(hole),
    }
}

/// The index of the face a persistent name (without its piece qualifiers) names in `b`.
fn face_index(b: &ModelBody, name: &str) -> Option<usize> {
    solidcraft_doc::naming::face_names(b).iter().position(|n| solidcraft_doc::naming::strip_piece(n) == name)
}

impl IntentKind for HoleFit {
    fn id(&self) -> &'static str {
        ID
    }

    fn modes(&self) -> &'static [FabricationMode] {
        &[FabricationMode::Fdm, FabricationMode::Cnc]
    }

    fn value_modes(&self) -> &'static [FabricationMode] {
        &[FabricationMode::None]
    }

    fn check_value(&self, _mode: FabricationMode, value: &IntentValue) -> Result<(), String> {
        match value {
            IntentValue::Text { value } => Purpose::parse(value).map(|_| ()),
            IntentValue::Number { .. } | IntentValue::Flag { .. } => Err(GRAMMAR.to_string()),
        }
    }

    /// The holes the design gave a fit: each saved item whose wall is still a hole.
    fn detect(&self, cx: &Ctx) -> Result<Vec<Suggestion>, String> {
        let mut out = Vec::new();
        for item in cx.doc.manufacturing_intent.items.iter().filter(|x| x.kind == ID) {
            let Some(name) = item.target.faces.first() else { continue };
            for b in cx.state.bodies.iter().filter(|b| b.definition_name() == item.target.body) {
                let Some(face) = face_index(b, name) else { continue };
                if let Some(hole) = hole_at(&b.body, face) {
                    out.push(suggestion(b, name.clone(), face, hole));
                }
            }
        }
        Ok(out)
    }

    fn pick(&self, cx: &Ctx, instance: &str, faces: &[usize]) -> Result<Option<Suggestion>, String> {
        let Some(b) = cx.state.bodies.iter().find(|b| b.name == instance) else { return Ok(None) };
        let names = solidcraft_doc::naming::face_names(b);
        for &face in faces {
            let (Some(hole), Some(name)) = (hole_at(&b.body, face), names.get(face)) else { continue };
            return Ok(Some(suggestion(b, solidcraft_doc::naming::strip_piece(name).to_string(), face, hole)));
        }
        Ok(None)
    }

    fn no_longer_fits(&self, cx: &Ctx, entry: &Entry) -> Option<(String, Option<f64>)> {
        if cx.mode != FabricationMode::Fdm {
            return None;
        }
        let hole = entry.data::<Hole>()?;
        let face = entry.target.first()?;
        let purpose = match fit(cx.doc, &entry.body, face, cx.mode) {
            Ok(Some(p)) => p,
            Ok(None) => return None,
            Err(e) => return Some((e, None)),
        };
        let body = cx.state.bodies.iter().find(|b| b.name == entry.instance)?;
        compensate(&body.body, hole, purpose.fdm_allowance() + cx.profile.hole_fit_offset, cx.profile.min_wall).err().map(|e| (e, None))
    }

    fn overlay(&self, cx: &Ctx, entry: &Entry) -> Vec<OverlayShape> {
        let (Some(hole), Some(face)) = (entry.data::<Hole>(), entry.target.first()) else { return Vec::new() };
        let Ok(Some(purpose)) = fit(cx.doc, &entry.body, face, cx.mode) else { return Vec::new() };
        let mut text = purpose.label(hole.diameter());
        if cx.mode == FabricationMode::Fdm {
            text = format!("{text} (prints \u{d8}{})", num(hole.diameter() + (purpose.fdm_allowance() + cx.profile.hole_fit_offset)));
        }
        vec![OverlayShape::Label { at: [hole.mid.x, hole.mid.y, hole.mid.z], text }]
    }

    fn apply_on_copy(&self, doc: &Document, setup: &solidcraft_doc::IntentSetup, entries: &[&Entry], _format: Format, copy: &mut ExportCopy) {
        let mode = setup.process;
        let fdm = match mode {
            FabricationMode::Fdm => true,
            FabricationMode::Cnc => false,
            FabricationMode::None => return,
        };
        for e in entries {
            let (Some(hole), Some(face)) = (e.data::<Hole>(), e.target.first()) else { continue };
            let purpose = match fit(doc, &e.body, face, mode) {
                Ok(Some(p)) => p,
                Ok(None) => continue,
                Err(why) => {
                    copy.warn(format!("`{}`: the hole fit at `{face}` is not read: {why}", e.instance));
                    continue;
                }
            };
            let model = hole.diameter();
            let wanted = purpose.diameter(model);
            if (model - wanted).abs() > SIZE_NOTE_MM {
                copy.warn(format!(
                    "`{}`: the hole at `{face}` is \u{d8}{} in the model, and {} is \u{d8}{}: the model's hole is the nominal and is not changed",
                    e.instance,
                    num(model),
                    purpose.label(model),
                    num(wanted)
                ));
            }
            if !fdm {
                copy.added.notes.push(format!("{} {face}: {}", e.instance, purpose.described(model)));
                continue;
            }
            let allowance = purpose.fdm_allowance() + setup.profile.hole_fit_offset;
            if allowance <= 0.0 {
                continue;
            }
            let Some(at) = copy.state.bodies.iter().position(|b| b.name == e.instance) else { continue };
            let made = copy.state.bodies.get(at).map(|b| compensate(&b.body, hole, allowance, setup.profile.min_wall).map(|body| b.reshaped(body)));
            match made {
                Some(Ok(reshaped)) => {
                    if let Some(slot) = copy.state.bodies.get_mut(at) {
                        *slot = reshaped;
                    }
                }
                Some(Err(why)) => copy.skip(ID, e, why),
                None => {}
            }
        }
    }
}
