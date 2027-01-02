//! Amalgam Tag and Amalgamate are forms over the existing commands. File inspection and
//! geometry previews run beside the window; editing preserves the embedded tool snapshot.
pub(crate) mod registration;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use solidcraft_engine::doc::amalgam::{AmalgamSeed, Role};
use solidcraft_engine::doc::{AlignFrame, FeatureKind, SketchId};
use solidcraft_engine::{Sel, Session};

use crate::SolveApp;
use crate::dialogs::tool_body::{PickLayout, ToolBody, picks_range};
use crate::dialogs::{Dialog, Kind, construct_ref};
use crate::selection::{self, SelInput, SelectionExt as _};
use crate::tool_form::Field;

const REMOVE: &str = "amalgam.remove";
const ADD: &str = "amalgam.add";
const NEW: &str = "amalgam.new";
const SEAT: &str = "amalgam.seat";
const PLACES: &str = "amalgam.places";
const REMOVE_FROM: &str = "amalgam.remove_from";
const ADD_TO: &str = "amalgam.add_to";

const BUILTIN_TOOLS: [(&str, &str); 4] = [
    ("builtin:press-in/nut", "Press-in nut"),
    ("builtin:press-in/flush-nut", "Press-in flush nut"),
    ("builtin:press-in/stud", "Press-in stud"),
    ("builtin:press-in/blind-standoff", "Press-in blind standoff"),
];

#[derive(Clone, Debug, Default)]
pub struct Tag {
    pub name: String,
    seat: Option<AlignFrame>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ToolTag {
    pub name: String,
    pub remove: Vec<String>,
    pub add: Vec<String>,
    pub new: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Configuration {
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Parameter {
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub limits: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Inspection {
    pub tags: Vec<ToolTag>,
    pub tag: String,
    pub configurations: Vec<Configuration>,
    pub parameters: Vec<Parameter>,
}

type Reply = Arc<Mutex<mpsc::Receiver<Result<Inspection, String>>>>;

#[derive(Clone, Debug)]
pub struct Place {
    pub path: String,
    pub tag: String,
    pub configuration: Option<u64>,
    pub parameters: BTreeMap<String, String>,
    baseline: BTreeMap<String, String>,
    /// Only author edits enter the parameter map. Merely displaying a default sends nothing.
    original_parameters: BTreeMap<String, String>,
    automatic_thickness: Option<String>,
    pub new: bool,
    pub turns: usize,
    pub flip: bool,
    pub inspection: Option<Inspection>,
    request: Option<Value>,
    inputs_since: Option<(Value, f64)>,
    pending: Option<Reply>,
    error: Option<String>,
    saved_places: Vec<AmalgamSeed>,
    saved_roles: Vec<Role>,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            path: String::new(),
            tag: String::new(),
            configuration: None,
            parameters: BTreeMap::new(),
            baseline: BTreeMap::new(),
            original_parameters: BTreeMap::new(),
            automatic_thickness: None,
            new: true,
            turns: 0,
            flip: false,
            inspection: None,
            request: None,
            inputs_since: None,
            pending: None,
            error: None,
            saved_places: Vec::new(),
            saved_roles: Vec::new(),
        }
    }
}

impl Place {
    pub(crate) fn choose_tool(&mut self, choice: usize) {
        let (path, tag) = choice.checked_sub(1).and_then(|i| BUILTIN_TOOLS.get(i)).copied().unwrap_or(("", ""));
        *self = Self { path: path.into(), tag: tag.into(), ..Default::default() };
    }

    /// An automatic value follows the selected sheets until the author edits it. An absent
    /// or mixed target selection restores the tool's default instead of keeping stale input.
    pub(crate) fn fill_sheet_thickness(&mut self, thickness: Option<f64>) {
        if !BUILTIN_TOOLS.iter().any(|(path, _)| *path == self.path) || !self.parameters.contains_key("SheetThickness") {
            return;
        }
        if self.original_parameters.contains_key("SheetThickness") {
            return;
        }
        let current = self.parameters.get("SheetThickness");
        let previous = self.automatic_thickness.as_ref().or_else(|| self.baseline.get("SheetThickness"));
        if current != previous {
            if let Some(value) = current {
                self.original_parameters.insert("SheetThickness".into(), value.clone());
            }
            self.automatic_thickness = None;
            return;
        }
        self.automatic_thickness = thickness.map(|value| format!("{value} mm"));
        if let Some(value) = self.automatic_thickness.as_ref().or_else(|| self.baseline.get("SheetThickness")) {
            self.parameters.insert("SheetThickness".into(), value.clone());
        }
    }

    /// Use the preview's quiet interval on the host's frame clock: a typed prefix never opens
    /// the file, and a changed request drops the old receiver before it can fill this form.
    pub(crate) fn inspection_due(&mut self, wanted: &Value, now: f64) -> bool {
        if self.request.as_ref() == Some(wanted) {
            return false;
        }
        match &self.inputs_since {
            Some((seen, since)) if seen == wanted => now - since >= crate::preview::PLUGIN_QUIET_MS,
            _ => {
                self.inputs_since = Some((wanted.clone(), now));
                if self.pending.take().is_some() {
                    self.request = None;
                }
                self.error = None;
                false
            }
        }
    }

    fn has(&self, role: Role) -> bool {
        if !self.saved_roles.is_empty() {
            return self.saved_roles.contains(&role);
        }
        self.inspection.as_ref().and_then(|i| i.tags.iter().find(|t| t.name == self.tag)).is_some_and(|t| match role {
            Role::Remove => !t.remove.is_empty(),
            Role::Add => !t.add.is_empty(),
            Role::New => !t.new.is_empty(),
        })
    }

    pub(crate) fn receive(&mut self, info: Inspection) {
        if self.tag.is_empty() {
            self.tag = info.tag.clone();
        }
        for p in &info.parameters {
            // A dimension nobody named is part of how the tool is drawn, not a size to fill in.
            // One the placement already changes stays listed.
            if crate::params_dialog::auto_name(&p.name) && !self.original_parameters.contains_key(&p.name) {
                continue;
            }
            if !self.baseline.contains_key(&p.name) {
                let value = self.original_parameters.get(&p.name).unwrap_or(&p.value).clone();
                self.parameters.insert(p.name.clone(), value.clone());
                self.baseline.insert(p.name.clone(), value);
            }
        }
        self.inspection = Some(info);
        self.pending = None;
        self.request = Some(json!({"path": self.path, "tag": self.tag, "configuration": self.configuration, "parameters": self.overrides()}));
    }

    pub(crate) fn overrides(&self) -> BTreeMap<String, String> {
        let mut values = self.original_parameters.clone();
        if let Some(value) = &self.automatic_thickness {
            values.insert("SheetThickness".into(), value.clone());
        }
        for (name, value) in &self.parameters {
            if self.baseline.get(name) != Some(value) {
                values.insert(name.clone(), value.clone());
            }
        }
        values
    }
}

pub(crate) fn start(tag: bool) -> Dialog {
    if tag {
        Dialog::new(
            Kind::AmalgamTag(Tag::default()),
            vec![
                SelInput::new(REMOVE, selection::BODIES, true),
                SelInput::new(ADD, selection::BODIES, true),
                SelInput::new(NEW, selection::BODIES, true),
                SelInput::new(SEAT, crate::dialogs::ALIGN_PICKS | selection::JOINT_ORIGINS, false),
            ],
        )
    } else {
        Dialog::new(
            Kind::Amalgamate(Box::default()),
            vec![
                SelInput::new(PLACES, selection::POINTS | selection::CURVES | selection::EDGES | selection::JOINT_ORIGINS | selection::FACES, true)
                    .tip("amalgam.named_place"),
                SelInput::new(REMOVE_FROM, selection::BODIES, true),
                SelInput::new(ADD_TO, selection::BODIES, true),
            ],
        )
    }
}

/// Use the same exact frame resolver as Align. A place admits only named points and circles.
fn frame_value(app: &SolveApp, input: &SelInput, pick: &Sel) -> Result<Value, String> {
    Ok(match pick {
        Sel::SketchPoint { .. } | Sel::SketchCurve { .. } => construct_ref(app, pick)?,
        Sel::JointOrigin { name } => json!(name),
        _ => crate::dialogs_assembly::snap_in(app, input, pick).ok_or(tr!("amalgam.named_place"))?.param,
    })
}

fn frame(app: &SolveApp, input: &SelInput, pick: &Sel) -> Result<AlignFrame, String> {
    let value = frame_value(app, input, pick)?;
    if let Some(sketch) = value["sketch"].as_u64() {
        if let Some(point) = value["point"].as_str() {
            return Ok(AlignFrame::SketchPoint { sketch: SketchId(sketch), point: point.into() });
        }
        if let Some(curve) = value["curve"].as_str() {
            return Ok(AlignFrame::SketchCurve { sketch: SketchId(sketch), curve: curve.into() });
        }
    }
    app.session.joint_origin_for_alignment(&value).map(|origin| AlignFrame::Origin { origin: Box::new(origin) }).map_err(|e| e.to_string())
}

fn seed(app: &SolveApp, input: &SelInput, pick: &Sel) -> Result<AmalgamSeed, String> {
    if let Sel::JointOrigin { name } = pick {
        let origin = app.session.doc.assembly.origins.iter().find(|o| o.name == *name).ok_or(tr!("amalgam.named_place"))?;
        return Ok(AmalgamSeed::SavedOrigin { origin: origin.id, name: String::new() });
    }
    match pick {
        Sel::SketchPoint { .. } => {}
        Sel::SketchCurve { .. } => {} // The seed resolver checks that the curve is circular.
        Sel::Edge { body, index, .. } if crate::dialogs_align::is_circle(&app.session, body, *index) => {}
        _ => return Err(tr!("amalgam.named_place").into()),
    }
    let frame = frame(app, input, pick)?;
    let seed = AmalgamSeed::Frame { frame, name: String::new() };
    seed.placement(&app.session.doc, &app.session.model.state()).map_err(|e| e.to_string())?;
    Ok(seed)
}

/// Admission runs before the common pick path, so moving a body between roles is one undo step.
pub(crate) fn admit(s: &Session, d: &mut Dialog, sel: &Sel) -> bool {
    if matches!(d.kind, Kind::Amalgamate(_)) && d.active == 0 {
        let valid = match sel {
            Sel::SketchPoint { .. } | Sel::JointOrigin { .. } => true,
            Sel::SketchCurve { sketch: Some(sketch), id } => {
                AmalgamSeed::Frame { frame: AlignFrame::SketchCurve { sketch: SketchId(*sketch), curve: id.clone() }, name: String::new() }
                    .placement(&s.doc, &s.model.state())
                    .is_ok()
            }
            Sel::SketchCurve { sketch: None, id } => s.active_sketch.is_some_and(|sketch| {
                AmalgamSeed::Frame { frame: AlignFrame::SketchCurve { sketch: SketchId(sketch), curve: id.clone() }, name: String::new() }
                    .placement(&s.doc, &s.model.state())
                    .is_ok()
            }),
            Sel::Edge { body, index, .. } => crate::dialogs_align::is_circle(s, body, *index),
            _ => false,
        };
        if !valid {
            d.pick_refused = Some("amalgam.named_place");
            return false;
        }
    }
    if matches!(d.kind, Kind::AmalgamTag(_)) && d.active < 3 {
        for (i, input) in d.inputs.iter_mut().enumerate().take(3) {
            if i != d.active {
                input.items.retain(|old| old != sel);
            }
        }
    }
    true
}

/// Read metadata on a scratch session. Replacing a dialog drops its receiver; an old reply can
/// never fill a new dialog, nor can a previous file/configuration overwrite a later request.
fn inspect(app: &SolveApp, f: &mut Place, host: &impl ToolBody) {
    if f.path.is_empty() {
        return;
    }
    let wanted = json!({
        "path": f.path,
        "tag": if f.tag.is_empty() { None } else { Some(&f.tag) },
        "configuration": f.configuration,
        "parameters": f.overrides()
    });
    if f.request.as_ref() != Some(&wanted) && !f.inspection_due(&wanted, host.time_seconds() * 1000.0) {
        host.request_frame_after(Duration::from_millis(50));
        return;
    }
    if f.request.as_ref() != Some(&wanted) {
        f.request = Some(wanted.clone());
        f.error = None;
        let mut scratch = app.session.scratch();
        let (tx, rx) = mpsc::channel();
        f.pending = Some(Arc::new(Mutex::new(rx)));
        let result = crate::worker::spawn("amalgam-inspect", move || {
            let result = scratch
                .execute("amalgam.inspect", &wanted)
                .map_err(|e| e.to_string())
                .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()));
            let _ = tx.send(result);
        });
        if let Err(error) = result {
            f.pending = None;
            f.error = Some(error.to_string());
        }
    }
    let reply = f.pending.as_ref().and_then(|rx| rx.lock().ok().map(|rx| rx.try_recv()));
    match reply {
        Some(Ok(Ok(info))) => {
            f.receive(info);
        }
        Some(Ok(Err(error))) => {
            f.error = Some(error);
            f.pending = None;
        }
        Some(Err(mpsc::TryRecvError::Disconnected)) => {
            f.error = Some(tr!("amalgam.read_failed").into());
            f.pending = None;
        }
        _ => {}
    }
    if f.pending.is_some() {
        host.request_frame_after(Duration::from_millis(50));
    }
}

pub(crate) fn rows(app: &mut SolveApp, d: &mut Dialog, host: &mut impl ToolBody) -> bool {
    let editing = d.editing.is_some();
    let thickness = d.inputs.get(1).and_then(|input| {
        let bodies: Vec<_> = input
            .items
            .iter()
            .filter_map(|pick| match pick {
                Sel::Body { name } => Some(name.as_str().into()),
                _ => None,
            })
            .collect();
        app.session.model.state().known_sheet_thickness(&bodies)
    });
    if matches!(d.kind, Kind::AmalgamTag(_)) {
        picks_range(host, d, &app.session, 0..3, PickLayout::Group);
        if let Kind::AmalgamTag(f) = &mut d.kind
            && let Some(seat) = &f.seat
        {
            let label = match seat {
                AlignFrame::SketchPoint { sketch, point } => {
                    let name = app.session.doc.feature(sketch.0).map_or("", |feature| feature.name.as_str());
                    format!("{name} · {point}")
                }
                AlignFrame::SketchCurve { sketch, curve } => {
                    let name = app.session.doc.feature(sketch.0).map_or("", |feature| feature.name.as_str());
                    format!("{name} · {curve}")
                }
                AlignFrame::Origin { origin } => app
                    .session
                    .doc
                    .assembly
                    .origins
                    .iter()
                    .find(|o| o.origin == **origin)
                    .map(|o| o.name.clone())
                    .unwrap_or_else(|| tr!("amalgam.saved_seat").into()),
            };
            host.show([Field::value("amalgam_saved_seat", tr!("amalgam.seat"), &label)]);
            let mut clear = false;
            host.show([Field::action("amalgam_clear_seat", tr!("amalgam.clear_seat"), true, &mut clear)]);
            if clear {
                f.seat = None;
            }
        }
        picks_range(host, d, &app.session, 3..4, PickLayout::Group);
        if let Kind::AmalgamTag(f) = &mut d.kind {
            host.show([Field::text("amalgam_name", tr!("amalgam.name"), &mut f.name, "").target("dialog:amalgam:name")]);
        }
    } else if let Kind::Amalgamate(f) = &mut d.kind {
        let mut selected = BUILTIN_TOOLS.iter().position(|(path, _)| *path == f.path).map_or(0, |i| i + 1);
        let old_choice = selected;
        host.show([Field::choice(
            "amalgam_tool",
            tr!("amalgam.tool"),
            &mut selected,
            &[
                tr!("amalgam.from_file"),
                tr!("amalgam.press_nut"),
                tr!("amalgam.press_flush_nut"),
                tr!("amalgam.press_stud"),
                tr!("amalgam.press_blind_standoff"),
            ],
        )
        .enabled(!editing)
        .target("dialog:amalgam:tool")]);
        if selected != old_choice {
            f.choose_tool(selected);
        }
        let mut browse = false;
        let old_path = f.path.clone();
        // A built-in tool has no file to choose, and its tag is the tool's own name.
        let from_file = selected == 0;
        if from_file {
            host.show([
                Field::text("amalgam_file", tr!("amalgam.file"), &mut f.path, "").enabled(!editing).target("dialog:amalgam:file"),
                Field::action("amalgam_browse", tr!("amalgam.browse"), !editing && !app.file_picker_busy(), &mut browse),
            ]);
        }
        if f.path != old_path {
            **f = Place { path: f.path.clone(), ..Default::default() };
        }
        if browse {
            let mut extensions = solidcraft_engine::io::DESIGN_EXTS.to_vec();
            extensions.push("json");
            let opened = d.opened;
            app.pick_open_for(&extensions, move |app, path| {
                if let Some(path) = path
                    && let Some(d) = app.dialog.as_mut().filter(|d| d.opened == opened)
                    && let Kind::Amalgamate(f) = &mut d.kind
                {
                    **f = Place { path, ..Default::default() };
                }
            });
        }
        if !editing {
            f.fill_sheet_thickness(thickness);
        }
        inspect(app, f, host);
        if editing {
            host.show([Field::hint("amalgam_fixed_source", tr!("amalgam.fixed_source"))]);
        }
        if let Some(info) = &f.inspection {
            if info.tags.len() > 1 {
                let names: Vec<&str> = info.tags.iter().map(|t| t.name.as_str()).collect();
                let mut selected = names.iter().position(|n| *n == f.tag).unwrap_or(0);
                host.show([Field::choice("amalgam_tag", tr!("amalgam.tag"), &mut selected, &names).enabled(!editing)]);
                if let Some(name) = names.get(selected) {
                    f.tag = name.to_string();
                }
            } else if from_file {
                host.show([Field::value("amalgam_tag", tr!("amalgam.tag"), &f.tag)]);
            }
            let mut names = vec![tr!("amalgam.saved_configuration").to_string()];
            names.extend(info.configurations.iter().map(|c| c.name.clone()));
            let labels: Vec<&str> = names.iter().map(String::as_str).collect();
            let mut selected = f.configuration.and_then(|id| info.configurations.iter().position(|c| c.id == id)).map_or(0, |i| i + 1);
            let old = selected;
            host.show([Field::choice("amalgam_configuration", tr!("amalgam.configuration"), &mut selected, &labels).enabled(!editing)]);
            if selected != old {
                f.configuration = selected.checked_sub(1).and_then(|i| info.configurations.get(i)).map(|c| c.id);
                f.baseline.clear();
                f.parameters.clear();
                if BUILTIN_TOOLS.iter().any(|(path, _)| *path == f.path) {
                    f.original_parameters.retain(|name, _| name == "SheetThickness");
                } else {
                    f.original_parameters.clear();
                }
                f.automatic_thickness = None;
            }
        } else if editing || !f.path.is_empty() || !f.parameters.is_empty() {
            host.show([Field::value("amalgam_tag", tr!("amalgam.tag"), &f.tag)]);
            let row = f.configuration.map(|id| id.to_string()).unwrap_or_else(|| tr!("amalgam.saved_configuration").into());
            host.show([Field::value("amalgam_configuration", tr!("amalgam.configuration"), &row)]);
            // A new placement says this once, as the reason OK is not ready.
            if editing {
                host.show([Field::hint("amalgam_reading", f.error.as_deref().unwrap_or(tr!("amalgam.reading")))]);
            }
        }
        let mut remove = None;
        for (i, label) in saved_place_labels(&app.session, &f.saved_places).iter().enumerate() {
            let mut clicked = false;
            host.show([Field::labeled_action(&format!("amalgam_place:{i}"), label, tr!("amalgam.remove_place"), true, &mut clicked)
                .with_help(tr!("amalgam.remove_place"))]);
            if clicked {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            f.saved_places.remove(i);
        }
        let roles = [f.has(Role::Remove), f.has(Role::Add), f.has(Role::New)];
        if (d.active == 1 && !roles[0]) || (d.active == 2 && !roles[1]) {
            d.active = 0;
        }
        picks_range(host, d, &app.session, 0..1, PickLayout::Group);
        for (i, has) in roles[..2].iter().enumerate() {
            if *has {
                picks_range(host, d, &app.session, i + 1..i + 2, PickLayout::Group);
            }
        }
        if let Kind::Amalgamate(f) = &mut d.kind {
            if roles[2] {
                host.show([Field::toggle("amalgam_new", tr!("amalgam.include_new"), &mut f.new)]);
            }
            host.show([
                Field::choice("amalgam_turns", tr!("amalgam.turns"), &mut f.turns, &["0", "1", "2", "3"]),
                Field::toggle("amalgam_flip", tr!("amalgam.flip"), &mut f.flip),
            ]);
            // After the picks: a tool can have more sizes than the dialog has room for. A missing
            // tool file does not prevent editing the embedded placement.
            parameter_rows(host, &mut f.parameters, f.inspection.as_ref().map(|info| info.parameters.as_slice()));
        }
    }
    if let Err(reason) = commands(app, d) {
        host.show([Field::hint("amalgam_required", &reason)]);
    }
    false
}

/// Tool expressions are authored in the tool's units and evaluated by its engine. A host
/// borrows their strings without inventing a length or angle manipulation for unknown units.
fn parameter_rows(host: &mut impl ToolBody, parameters: &mut BTreeMap<String, String>, metadata: Option<&[Parameter]>) {
    if parameters.is_empty() {
        return;
    }
    let ids: Vec<_> = (0..parameters.len()).map(|i| format!("parameter:{i}")).collect();
    let fields = parameters
        .iter_mut()
        .zip(&ids)
        .map(|((name, value), id)| {
            let field = Field::text(id, name, value, "");
            match metadata.and_then(|parameters| parameters.iter().find(|parameter| parameter.name == *name)) {
                Some(parameter) => field.with_help(&parameter.limits),
                None => field,
            }
        })
        .collect();
    host.show([Field::section("amalgam_parameters", tr!("ui.parameters"), true, fields)]);
    for (i, parameter) in metadata.into_iter().flatten().enumerate().filter(|(_, parameter)| !parameter.limits.is_empty()) {
        host.show([Field::hint(&format!("amalgam_limit:{i}"), &parameter.limits)]);
    }
}

/// Display names are independent of the persistent keys that keep copies attached to places.
/// The body owns an edge's readable name; only repeated captions need a number.
pub(crate) fn saved_place_labels(s: &Session, seeds: &[AmalgamSeed]) -> Vec<String> {
    use solidcraft_engine::doc::joints::Snap;
    use solidcraft_engine::doc::naming::{edge_names, face_names};

    let sketch_name = |id, point: &str| {
        let name = s.doc.feature(id).map_or("", |f| f.name.as_str());
        format!("{name} · {point}")
    };
    let st = s.model.state();
    let labels: Vec<String> = seeds
        .iter()
        .map(|seed| {
            let label = match seed {
                AmalgamSeed::SavedOrigin { origin, .. } => s.doc.assembly.origins.iter().find(|o| o.id == *origin).map(|o| o.name.clone()),
                AmalgamSeed::Frame { frame: AlignFrame::SketchPoint { sketch, point }, .. } => Some(sketch_name(sketch.0, point)),
                AmalgamSeed::Frame { frame: AlignFrame::SketchCurve { sketch, curve }, .. } => Some(sketch_name(sketch.0, curve)),
                AmalgamSeed::Frame { frame: AlignFrame::Origin { origin }, .. } => {
                    s.doc.assembly.origins.iter().find(|o| o.origin == **origin).map(|o| o.name.clone()).or_else(|| match &origin.snap {
                        Snap::SketchPoint { sketch, point, .. } => Some(sketch_name(*sketch, point)),
                        Snap::Edge { edge: Some(edge), .. } => st.bodies.iter().find(|b| edge_names(b).contains(edge)).map(|b| b.name.clone()),
                        Snap::CircleCenter { face: Some(face), .. } | Snap::FaceCenter { face: Some(face), .. } => {
                            st.bodies.iter().find(|b| face_names(b).contains(face)).map(|b| b.name.clone())
                        }
                        _ => None,
                    })
                }
            };
            label.unwrap_or_else(|| tr!("amalgam.named_place").into())
        })
        .collect();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for label in &labels {
        *counts.entry(label.clone()).or_default() += 1;
    }
    let mut numbered: BTreeMap<String, usize> = BTreeMap::new();
    labels
        .iter()
        .map(|label| {
            if counts.get(label).copied().unwrap_or(0) > 1 {
                let number = numbered.entry(label.clone()).or_default();
                *number += 1;
                format!("{label} ({number})")
            } else {
                label.clone()
            }
        })
        .collect()
}

fn names(d: &Dialog, i: usize) -> Vec<String> {
    d.inputs.get(i).map(|input| input.items.body_names()).unwrap_or_default()
}

fn place_seeds(app: &SolveApp, d: &Dialog, f: &Place) -> Result<Vec<AmalgamSeed>, String> {
    let mut seeds = f.saved_places.clone();
    if let Some(input) = d.inputs.first() {
        for pick in &input.items {
            seeds.push(seed(app, input, pick)?);
        }
    }
    if seeds.is_empty() {
        return Err(tr!("amalgam.need_place").into());
    }
    let mut keys = Vec::new();
    for seed in &seeds {
        let key = seed.key().map_err(|e| e.to_string())?;
        if keys.contains(&key) {
            return Err(tr!("amalgam.duplicate_place").into());
        }
        keys.push(key);
    }
    Ok(seeds)
}

pub(crate) fn commands(app: &SolveApp, d: &Dialog) -> Result<Vec<(String, Value)>, String> {
    let (command, mut params, name) = match &d.kind {
        Kind::AmalgamTag(f) => {
            let (remove, add, new) = (names(d, 0), names(d, 1), names(d, 2));
            if remove.is_empty() && add.is_empty() && new.is_empty() {
                return Err(tr!("amalgam.need_body").into());
            }
            let seat = match d.inputs.get(3).and_then(|i| i.items.first().map(|p| (i, p))) {
                Some((_, Sel::Vertex { body, point })) if body.is_empty() && *point == cad_values::Vec3::ZERO => None,
                Some((input, pick)) => Some(frame(app, input, pick)?),
                None => f.seat.clone(),
            };
            let params = if d.editing.is_some() {
                json!({"remove": remove, "add": add, "new": new, "seat": seat})
            } else {
                json!({"remove": remove, "add": add, "new": new, "seat": if seat.is_some() {
                    d.inputs.get(3).and_then(|i| i.items.first().map(|p| (i, p))).map(|(i, p)| frame_value(app, i, p)).transpose()?
                } else { None }})
            };
            ("solid.amalgam_tag", params, Some(f.name.trim()))
        }
        Kind::Amalgamate(f) => {
            if f.path.is_empty() {
                return Err(tr!("amalgam.need_file").into());
            }
            let stale_source = f.request.as_ref().is_some_and(|v| v["tag"] != f.tag || v["configuration"] != json!(f.configuration));
            if d.editing.is_none() && (f.pending.is_some() || f.error.is_some() || f.inspection.is_none() || stale_source) {
                return Err(f.error.clone().unwrap_or_else(|| tr!("amalgam.reading").into()));
            }
            let (remove, add) = (names(d, 1), names(d, 2));
            if f.has(Role::Remove) && remove.is_empty() {
                return Err(tr!("amalgam.need_remove").into());
            }
            if f.has(Role::Add) && add.is_empty() {
                return Err(tr!("amalgam.need_add").into());
            }
            let seeds = place_seeds(app, d, f)?;
            let mut params = json!({"new": f.new, "turns": f.turns, "flip": f.flip});
            if d.editing.is_some() {
                params["seeds"] = json!(seeds);
                params["remove_from"] = json!(remove);
                params["add_to"] = json!(add);
            } else {
                params["path"] = json!(f.path);
                params["tag"] = json!(f.tag);
                if let Some(configuration) = f.configuration {
                    params["configuration"] = json!(configuration);
                }
                // Creation takes public frame picks; timeline.edit takes the stored seed form.
                // In particular a circular edge's JointOrigin is not a public command argument.
                let places = d
                    .inputs
                    .first()
                    .map(|input| {
                        input
                            .items
                            .iter()
                            .map(|pick| match pick {
                                Sel::JointOrigin { name } => app
                                    .session
                                    .doc
                                    .assembly
                                    .origins
                                    .iter()
                                    .find(|o| o.name == *name)
                                    .map(|o| json!(o.id))
                                    .ok_or_else(|| tr!("amalgam.named_place").into()),
                                _ => frame_value(app, input, pick),
                            })
                            .collect::<Result<Vec<_>, String>>()
                    })
                    .transpose()?
                    .unwrap_or_default();
                params["seeds"] = json!(places);
                if f.has(Role::Remove) {
                    params["remove_from"] = json!(remove);
                }
                if f.has(Role::Add) {
                    params["add_to"] = json!(add);
                }
            }
            let overrides = f.overrides();
            if overrides != f.original_parameters || (d.editing.is_none() && !overrides.is_empty()) {
                params["parameters"] = json!(overrides);
            }
            ("solid.amalgamate", params, None)
        }
        _ => return Err(tr!("amalgam.need_file").into()),
    };
    if let Some((id, _)) = d.editing {
        let mut commands = vec![("timeline.edit".into(), json!({"feature": id, "set": params}))];
        if let Some(name) = name.filter(|name| !name.is_empty())
            && app.session.doc.feature(id).is_some_and(|feature| feature.name != name)
        {
            commands.push(("timeline.rename".into(), json!({"feature": id, "name": name})));
        }
        Ok(commands)
    } else {
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            params["name"] = json!(name);
        }
        Ok(vec![(command.into(), params)])
    }
}

pub(crate) fn restore(feature: &solidcraft_engine::doc::Feature) -> Option<Dialog> {
    let body = |name: &solidcraft_engine::doc::BodyName| Sel::Body { name: name.to_string() };
    match &feature.kind {
        FeatureKind::AmalgamTag { remove, add, new, seat } => {
            let mut d = start(true);
            d.kind = Kind::AmalgamTag(Tag { name: feature.name.clone(), seat: seat.clone() });
            for (input, bodies) in d.inputs.iter_mut().zip([remove, add, new]) {
                input.items = bodies.iter().map(body).collect();
            }
            Some(d)
        }
        FeatureKind::Amalgamate { tool, seeds, turns, flip, remove_from, add_to } => {
            let mut d = start(false);
            d.kind = Kind::Amalgamate(Box::new(Place {
                path: tool.source.path.clone(),
                tag: tool.tag.clone(),
                configuration: tool.source.configuration,
                parameters: tool.source.parameters.clone(),
                baseline: tool.source.parameters.clone(),
                original_parameters: tool.source.parameters.clone(),
                new: tool.new,
                turns: *turns as usize,
                flip: *flip,
                saved_places: seeds.clone(),
                saved_roles: tool.roles.clone(),
                ..Default::default()
            }));
            if let Some(input) = d.inputs.get_mut(1) {
                input.items = remove_from.iter().map(body).collect();
            }
            if let Some(input) = d.inputs.get_mut(2) {
                input.items = add_to.iter().map(body).collect();
            }
            Some(d)
        }
        _ => None,
    }
}
