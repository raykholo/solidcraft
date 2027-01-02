//! Register the real borrowed Amalgamate forms, including role-dependent picks and tool strings.
use std::collections::BTreeMap;

use solidcraft_ui_intent::NodeId;
use solidcraft_ui_intent::form::registration::{Input, Mode, Registration, Route, Visit};
use solidcraft_ui_intent::form::{Accessory, Element, Field, GeometryPick, PickOutcome};

use super::{Configuration, Inspection, Parameter, ToolTag, rows, start};
use crate::SolveApp;
use crate::dialogs::tool_body::{Picks, ToolBody};
use crate::dialogs::{Dialog, Kind};

#[derive(Clone, Copy)]
enum Binding {
    Panel,
    Derived,
    Pick,
    Dictionary,
}

struct Recorder {
    visit: Option<Visit>,
    error: Option<String>,
    fields: BTreeMap<String, Binding>,
}

fn node(path: &str) -> Result<NodeId, String> {
    NodeId::new(path).map_err(|e| e.to_string())
}

impl Recorder {
    fn new() -> Result<Self, String> {
        Ok(Self { visit: Some(Visit::new(node("tool")?)), error: None, fields: BTreeMap::new() })
    }

    fn record(&mut self, field: &Field<'_>) {
        let Some(visit) = self.visit.take() else { return };
        let binding = match &field.element {
            Element::Action { .. } | Element::Hint(_) => None,
            Element::Value(..) => Some(Binding::Derived),
            Element::Accessory(Accessory::GeometryPick(..)) => Some(Binding::Pick),
            Element::Section { .. } if field.id == "amalgam_parameters" => Some(Binding::Dictionary),
            _ => Some(Binding::Panel),
        };
        if let Some(binding) = binding {
            self.fields.insert(field.id.to_owned(), binding);
        }
        let result = if matches!(binding, Some(Binding::Dictionary)) { visit.dictionary(field) } else { visit.batch(std::slice::from_ref(field)) };
        match result {
            Ok(visit) => self.visit = Some(visit),
            Err(error) => self.error = Some(error),
        }
    }

    fn finish(self, key: &str, tag: bool) -> Result<Mode, String> {
        let Self { visit, error, fields } = self;
        let visit = visit.ok_or_else(|| error.unwrap_or_else(|| "missing Amalgamate form visit".into()))?;
        let mut inputs = Vec::new();
        let mut bound = Vec::new();
        for (id, binding) in &fields {
            let parameter = match (tag, id.as_str()) {
                (true, "pick_0") => Some("remove"),
                (true, "pick_1") => Some("add"),
                (true, "pick_2") => Some("new"),
                (true, "pick_3") => Some("seat"),
                (true, "amalgam_name") => Some("name"),
                (true, "amalgam_saved_seat") => None,
                (false, "pick_0") => Some("seeds"),
                (false, "pick_1") => Some("remove_from"),
                (false, "pick_2") => Some("add_to"),
                (false, "amalgam_tool") => None,
                (false, "amalgam_file") => Some("path"),
                (false, "amalgam_tag") => Some("tag"),
                (false, "amalgam_configuration") => Some("configuration"),
                (false, "amalgam_parameters") => Some("parameters"),
                (false, "amalgam_new") => Some("new"),
                (false, "amalgam_turns") => Some("turns"),
                (false, "amalgam_flip") => Some("flip"),
                _ => return Err(format!("{key}: unclassified Amalgamate field {id}")),
            };
            let field = node(&format!("tool/{id}"))?;
            let route = match binding {
                Binding::Panel => Route::Panel(field),
                Binding::Derived => Route::Derived(field),
                Binding::Dictionary => Route::Dictionary(field),
                Binding::Pick => Route::PickValue { role: field.clone(), field },
            };
            if let Some(parameter) = parameter {
                bound.push(parameter);
            }
            inputs.push(Input { parameter, route });
        }
        for parameter in ["participants", "participants[]"] {
            inputs.push(Input { parameter: Some(parameter), route: Route::System { reason: "The feature records its own participating bodies" } });
        }
        if !tag {
            for parameter in ["name", "path", "tag", "remove_from", "add_to", "new", "parameters"] {
                if !bound.contains(&parameter) {
                    let reason = match parameter {
                        "name" => "The feature gets its command name and can be renamed in the timeline",
                        "path" | "tag" => "The chosen built-in tool names its own design and tag",
                        "parameters" => "This tool has no authored parameter strings",
                        _ => "This role is absent from the inspected tool",
                    };
                    inputs.push(Input { parameter: Some(parameter), route: Route::System { reason } });
                }
            }
        }
        visit.finish(node(key)?, &inputs, None)
    }
}

impl ToolBody for Recorder {
    fn fields(&mut self, fields: Vec<Field<'_>>) {
        for field in &fields {
            self.record(field);
        }
    }

    fn picks(&mut self, picks: Picks<'_>) {
        // The native input rows use these same pick_<role> IDs. Capture each actual
        // SelInput offered by the controller, rather than a parallel list of roles.
        for (role, input) in picks.roles().zip(picks.inputs()) {
            let pick = GeometryPick {
                label: input.label,
                prompt: "",
                help: "",
                active: false,
                filled: !input.items.is_empty(),
                available: true,
                clearable: !input.items.is_empty(),
                expanded: None,
                chain: input.chain,
                listed: None,
                colour: None,
            };
            let mut outcome = PickOutcome::default();
            let id = format!("pick_{role}");
            self.record(&Field::accessory(&id, Accessory::GeometryPick(&pick, &mut outcome)));
        }
    }
}

fn mode(app: &mut SolveApp, dialog: &mut Dialog, key: &str, tag: bool) -> Result<Mode, String> {
    let mut recorder = Recorder::new()?;
    rows(app, dialog, &mut recorder);
    recorder.finish(key, tag)
}

pub(crate) fn tag() -> Result<Registration, String> {
    let mut app = SolveApp::new(Default::default(), Default::default());
    let mut modes = vec![mode(&mut app, &mut start(true), "create", true)?];
    let mut edit = start(true);
    edit.editing = Some((1, None));
    if let Kind::AmalgamTag(form) = &mut edit.kind {
        form.seat = Some(solidcraft_engine::doc::AlignFrame::SketchPoint { sketch: solidcraft_engine::doc::SketchId(1), point: "p".into() });
    }
    modes.push(mode(&mut app, &mut edit, "edit", true)?);
    Ok(Registration::Interactive { command: "solid.amalgam_tag", boundary: node("tool")?, modes, inventory: None })
}

pub(crate) fn place() -> Result<Registration, String> {
    let mut app = SolveApp::new(Default::default(), Default::default());
    let mut modes = Vec::new();
    for roles in 1..8 {
        for choices in [1, 2] {
            for parameters in [false, true] {
                for editing in [false, true] {
                    let mut dialog = start(false);
                    dialog.editing = editing.then_some((1, None));
                    if let Kind::Amalgamate(form) = &mut dialog.kind {
                        if editing {
                            form.saved_places.push(solidcraft_engine::doc::amalgam::AmalgamSeed::SavedOrigin { origin: 1, name: String::new() });
                        }
                        let tag = ToolTag {
                            name: "Tool".into(),
                            remove: if roles & 1 != 0 { vec!["Cut".into()] } else { Vec::new() },
                            add: if roles & 2 != 0 { vec!["Boss".into()] } else { Vec::new() },
                            new: if roles & 4 != 0 { vec!["Part".into()] } else { Vec::new() },
                        };
                        form.tag = tag.name.clone();
                        form.inspection = Some(Inspection {
                            tags: vec![tag; choices],
                            tag: form.tag.clone(),
                            configurations: vec![Configuration { id: 1, name: "Default".into() }],
                            parameters: if parameters {
                                vec![Parameter { name: "Depth".into(), value: "4 mm".into(), limits: "2 mm ≤ Depth ≤ 8 mm".into() }]
                            } else {
                                Vec::new()
                            },
                        });
                        if parameters {
                            form.parameters.insert("Depth".into(), "4 mm".into());
                        }
                    }
                    let key = format!("roles:{roles}.choices:{choices}.parameters:{parameters}.editing:{editing}");
                    modes.push(mode(&mut app, &mut dialog, &key, false)?);
                }
            }
        }
    }
    // A built-in tool shows neither a file nor a tag. One visit asks for no file read: the
    // reader waits for a quiet input first.
    let mut dialog = start(false);
    if let Kind::Amalgamate(form) = &mut dialog.kind {
        form.choose_tool(1);
        form.inspection = Some(Inspection {
            tags: vec![ToolTag { name: form.tag.clone(), remove: vec!["Cut".into()], add: Vec::new(), new: vec!["Nut".into()] }],
            tag: form.tag.clone(),
            configurations: Vec::new(),
            parameters: Vec::new(),
        });
    }
    modes.push(mode(&mut app, &mut dialog, "builtin", false)?);
    // Both a file still being inspected and an unavailable file during editing retain
    // the same string drafts. Empty paths keep definition visits free of file reads.
    for editing in [false, true] {
        let mut dialog = start(false);
        dialog.editing = editing.then_some((1, None));
        if let Kind::Amalgamate(form) = &mut dialog.kind {
            form.parameters.insert("Depth".into(), "4 mm".into());
        }
        modes.push(mode(&mut app, &mut dialog, if editing { "saved" } else { "reading" }, false)?);
    }
    Ok(Registration::Interactive { command: "solid.amalgamate", boundary: node("tool")?, modes, inventory: None })
}
