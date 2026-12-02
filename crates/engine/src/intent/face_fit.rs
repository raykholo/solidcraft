//! Face fits adapt shared fit values to the active setup, without changing the model.
use super::{Ctx, Entry, ExportCopy, IntentKind, OverlayShape, Suggestion};
use solidcraft_doc::{Document, FabricationMode, IntentValue, ModelBody};
use solidcraft_hole_fits::face_fits::{Face, Fit, compensate, face_at};
use solidcraft_io::Format;
use std::sync::Arc;
pub const ID: &str = "face_fit";
pub struct FaceFit;

const GRAMMAR: &str = "give a face fit as text: clearance normal, transition, press or allowance 0.2 mm";
/// One shared fit, stored under `none`, read by every process.
fn fit(doc: &Document, body: &str, face: &str, _mode: FabricationMode) -> Result<Option<Fit>, String> {
    let Some(item) = doc.manufacturing_intent.item(ID, body, face) else { return Ok(None) };
    match item.values.get(&FabricationMode::None) {
        None => Ok(None),
        Some(IntentValue::Text { value }) => Fit::parse(value).map(Some),
        Some(IntentValue::Number { .. } | IntentValue::Flag { .. }) => Err(GRAMMAR.to_string()),
    }
}

fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6 + 0.0
}

fn suggestion(b: &ModelBody, face_name: String, face: usize, mating: Face) -> Suggestion {
    Suggestion {
        instance: b.name.clone(),
        body: b.definition_name().to_string(),
        target: vec![face_name],
        faces: vec![face],
        variant: "face".to_string(),
        at: Some([round(mating.point.x), round(mating.point.y), round(mating.point.z)]),
        radius_mm: None,
        data: Arc::new(mating),
    }
}

/// The index of the face a persistent name (without its piece qualifiers) names in `b`.
fn face_index(b: &ModelBody, name: &str) -> Option<usize> {
    solidcraft_doc::naming::face_names(b).iter().position(|n| solidcraft_doc::naming::strip_piece(n) == name)
}

impl IntentKind for FaceFit {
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
            IntentValue::Text { value } => Fit::parse(value).map(|_| ()),
            IntentValue::Number { .. } | IntentValue::Flag { .. } => Err(GRAMMAR.to_string()),
        }
    }

    /// Saved mating faces that still resolve to a planar or cylindrical face.
    fn detect(&self, cx: &Ctx) -> Result<Vec<Suggestion>, String> {
        let mut out = Vec::new();
        for item in cx.doc.manufacturing_intent.items.iter().filter(|x| x.kind == ID) {
            let Some(name) = item.target.faces.first() else { continue };
            for b in cx.state.bodies.iter().filter(|b| b.definition_name() == item.target.body) {
                let Some(face) = face_index(b, name) else { continue };
                if let Some(mating) = face_at(&b.body, face) {
                    out.push(suggestion(b, name.clone(), face, mating));
                }
            }
        }
        Ok(out)
    }

    fn pick(&self, cx: &Ctx, instance: &str, faces: &[usize]) -> Result<Option<Suggestion>, String> {
        let Some(b) = cx.state.bodies.iter().find(|b| b.name == instance) else { return Ok(None) };
        let names = solidcraft_doc::naming::face_names(b);
        for &face in faces {
            let (Some(mating), Some(name)) = (face_at(&b.body, face), names.get(face)) else { continue };
            return Ok(Some(suggestion(b, solidcraft_doc::naming::strip_piece(name).to_string(), face, mating)));
        }
        Ok(None)
    }

    fn no_longer_fits(&self, cx: &Ctx, entry: &Entry) -> Option<(String, Option<f64>)> {
        if cx.mode != FabricationMode::Fdm {
            return None;
        }
        let mating = entry.data::<Face>()?;
        let face = entry.target.first()?;
        let purpose = match fit(cx.doc, &entry.body, face, cx.mode) {
            Ok(Some(p)) => p,
            Ok(None) => return None,
            Err(e) => return Some((e, None)),
        };
        let body = cx.state.bodies.iter().find(|b| b.name == entry.instance)?;
        compensate(&body.body, mating, purpose.allowance(cx.profile.hole_fit_offset), cx.profile.min_wall).err().map(|e| (e, None))
    }

    fn overlay(&self, cx: &Ctx, entry: &Entry) -> Vec<OverlayShape> {
        let (Some(mating), Some(face)) = (entry.data::<Face>(), entry.target.first()) else { return Vec::new() };
        let Ok(Some(purpose)) = fit(cx.doc, &entry.body, face, cx.mode) else { return Vec::new() };
        let mut shapes = vec![OverlayShape::Label { at: [mating.point.x, mating.point.y, mating.point.z], text: purpose.label }];
        if let Some(body) = cx.state.bodies.iter().find(|b| b.name == entry.instance)
            && let Ok(face) = solidcraft_kernel::copy_faces(&body.body, &[mating.point])
        {
            shapes.push(OverlayShape::Solid(super::Solids(vec![Arc::new(body.reshaped(face))])));
        }
        shapes
    }

    fn apply_on_copy(&self, doc: &Document, setup: &solidcraft_doc::IntentSetup, entries: &[&Entry], _format: Format, copy: &mut ExportCopy) {
        let mode = setup.process;
        let fdm = match mode {
            FabricationMode::Fdm => true,
            FabricationMode::Cnc => false,
            FabricationMode::None => return,
        };
        for e in entries {
            let (Some(mating), Some(face)) = (e.data::<Face>(), e.target.first()) else { continue };
            let purpose = match fit(doc, &e.body, face, mode) {
                Ok(Some(p)) => p,
                Ok(None) => continue,
                Err(why) => {
                    copy.warn(format!("`{}`: the face fit at `{face}` is not read: {why}", e.instance));
                    continue;
                }
            };
            if !fdm {
                copy.added.notes.push(format!("{} {face}: mating face {}", e.instance, purpose.label));
                continue;
            }
            let allowance = purpose.allowance(setup.profile.hole_fit_offset);
            let Some(at) = copy.state.bodies.iter().position(|b| b.name == e.instance) else { continue };
            let made = copy.state.bodies.get(at).map(|b| compensate(&b.body, mating, allowance, setup.profile.min_wall).map(|body| b.reshaped(body)));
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
