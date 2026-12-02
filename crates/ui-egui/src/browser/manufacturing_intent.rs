//! The Manufacturing intent group of the Browser (#21070, RFC 0023): the design's intent items,
//! apart from the Bodies and the timeline, because they are not geometry and not features. The
//! group's eye is the View menu's Show manufacturing intent; each item has an eye of its own
//! (`intent.set` `visible`), separate from what it does (auto, on or off). The group is listed
//! only while the active setup's process has something to say. It sits beside the timeline, next
//! to Joints. Each item shows its status: OK, Lost or No longer fits.

use serde_json::{Value, json};

use solidcraft_engine::intent::{Entry, Status};

use super::{Actions, Row, Rows, Spec, is_open, node_row, rows_start_open, toggle};
use crate::SolveApp;
use crate::context_menu::{Target, cmd};
use crate::ui_kit::{self, Item};

/// The item picked in the Browser's group: its kind, its body as the model shows it and its
/// first face, which together name it as `intent.set` does.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Pick {
    pub(crate) kind: String,
    pub(crate) body: String,
    pub(crate) face: String,
}

impl Pick {
    pub(crate) fn of(e: &Entry) -> Self {
        Self { kind: e.kind.clone(), body: e.instance.clone(), face: e.target.first().cloned().unwrap_or_default() }
    }

    /// The parameters of an `intent.set` that names this item.
    fn params(&self) -> Value {
        json!({"body": self.body, "kind": self.kind, "face": self.face})
    }
}

/// The styles an item can take, as `value.text` names them, in the order the panel lists them.
const STYLES: &[&str] = &["criss_cross", "floor"];
/// The states a person picks, as `state` names them.
const STATES: &[&str] = &["auto", "on", "off"];

/// What the Browser calls a kind.
fn kind_label(app: &SolveApp, kind: &str) -> String {
    match kind {
        "print_bridge" => tr!(app, "ui.intent.kind_print_bridge").to_string(),
        "hole_process" => tr!(app, "ui.intent.kind_hole_process").to_string(),
        other => other.replace('_', " "),
    }
}

/// How the Browser says where an item stands: OK, Lost with its reason, or No longer fits with
/// its reason and the size that does fit.
fn status_text(app: &SolveApp, status: &Status) -> String {
    match status {
        Status::Ok => tr!(app, "ui.intent.status_ok").to_string(),
        Status::Lost { reason } => tr!(app, "ui.intent.status_lost", reason = reason),
        Status::NoLongerFits { reason, fits } => {
            let mut text = tr!(app, "ui.intent.status_no_longer_fits", reason = reason);
            if let Some(size) = fits {
                text = format!("{text}, {}", tr!(app, "ui.intent.status_fits", size = &size.to_string()));
            }
            text
        }
    }
}

pub(super) fn rows(app: &mut SolveApp, rows: &mut Rows<'_>, depth: usize, _acts: &mut Actions) {
    let mode = app.session.doc.fabrication_mode();
    if mode.is_none() {
        return;
    }
    let mut entries = crate::dialogs_intent::computed(app).entries.clone();
    // A kind that only lists candidates (every hole) shows the ones the user chose.
    entries.retain(|e| !solidcraft_engine::intent::is_candidate(e));
    if entries.is_empty() {
        return;
    }
    let key = "manufacturing_intent";
    // Like the other folders, it starts closed while the Browser's rows do (Preferences › Layout).
    let start_open = rows_start_open(app);
    let open = is_open(app, key, start_open);
    let shown = app.intent_shown.get();
    let label = tr!(app, "ui.intent.folder").to_string();
    let r = node_row(
        rows,
        Spec { key, ..Default::default() },
        Row { depth, fold: Some(open), eye: Some(shown), icon: "folder", label: &label, dim: !shown, ..Default::default() },
    );
    if r.fold || r.clicked {
        toggle(app, key, start_open);
    }
    if r.eye {
        let _ = app.run("intent.show", json!({"visible": !shown}));
    }
    if !open {
        return;
    }
    for (n, e) in entries.into_iter().enumerate() {
        let pick = Pick::of(&e);
        let first = pick.face.clone();
        let item_key = format!("intent_item:{}:{}:{first}", e.kind, e.body);
        let selected = app.tree.picked_intent.as_ref() == Some(&pick);
        let style = e.style.as_deref().map(|style| style_label(app, style)).map(|style| format!("{style} · ")).unwrap_or_default();
        // The row is short ("Print bridge 1"): where it is, its style and its status are in the
        // tooltip, and a status that is not OK is marked on the row like a failed feature.
        let text = format!("{} {}", kind_label(app, &e.kind), n + 1);
        let hole = if first.is_empty() { e.instance.clone() } else { format!("{} · {first}", e.instance) };
        let said = format!("{style}{}", status_text(app, &e.status));
        let tip = format!("{hole} · {said}");
        let marked = match &e.status {
            Status::Ok => None,
            Status::Lost { .. } => Some(ui_kit::StatusTip { head: hole.clone(), error: Some(said.clone()), ..Default::default() }),
            Status::NoLongerFits { .. } => Some(ui_kit::StatusTip { head: hole.clone(), warning: Some(said.clone()), ..Default::default() }),
        };
        let r = node_row(
            rows,
            Spec { key: &item_key, ..Default::default() },
            Row {
                depth: depth + 1,
                eye: Some(e.visible),
                icon: "point",
                label: &text,
                selected,
                dim: !e.visible || !shown || !e.active || e.status != Status::Ok,
                tip: Some(&tip),
                status: marked.as_ref().map(|t| if t.error.is_some() { super::Status::Error } else { super::Status::Warning }),
                status_tip: marked.as_ref(),
                ..Default::default()
            },
        );
        if r.eye {
            let _ = app.run("intent.set", json!({"body": e.instance, "kind": e.kind, "face": first, "visible": !e.visible}));
        } else if r.clicked {
            let add = rows.ui().input(|i| i.modifiers.command || i.modifiers.ctrl);
            select(app, pick.clone(), add);
        }
        // The same menu as the other Browser items, not the viewport's.
        if let Some(at) = r.secondary {
            select(app, pick.clone(), true);
            crate::context_menu::open_for(app, at, Target::IntentItem { kind: pick.kind, body: pick.body, face: pick.face });
        }
    }
}

/// A click on an item's row picks it: its overlay is drawn highlighted and the item panel shows
/// its properties. A second plain click on the picked item lets it go; Ctrl adds to the pick.
fn select(app: &mut SolveApp, pick: Pick, add: bool) {
    let was = app.tree.picked_intent.as_ref() == Some(&pick);
    if !add || !was {
        app.tree.picked_timeline_groups.clear();
        app.tree.timeline_anchor = None;
        app.tree.picked_components.clear();
        app.tree.picked_canvases.clear();
        app.tree.picked_joints.clear();
        let _ = app.run("select.clear", json!({}));
    }
    app.tree.picked_intent = if was && !add { None } else { Some(pick) };
}

/// What the Browser calls a style.
fn style_label(app: &SolveApp, style: &str) -> String {
    match style {
        "floor" => tr!(app, "ui.intent.style_floor").to_string(),
        "criss_cross" => tr!(app, "ui.intent.style_criss_cross").to_string(),
        other => other.replace('_', " "),
    }
}

/// What the Browser calls a state.
fn state_label(app: &SolveApp, state: &str) -> String {
    match state {
        "on" => tr!(app, "ui.intent.on").to_string(),
        "off" => tr!(app, "ui.intent.off").to_string(),
        _ => tr!(app, "ui.intent.auto").to_string(),
    }
}

/// The entry a pick names, as the active setup reports it now.
fn entry_of(app: &SolveApp, pick: &Pick) -> Option<Entry> {
    crate::dialogs_intent::computed(app).entries.iter().find(|e| Pick::of(e) == *pick).cloned()
}

/// An `intent.set` that names `pick` and changes `change` (a JSON object merged in).
fn set(pick: &Pick, change: Value) -> Value {
    let mut p = pick.params();
    if let (Some(into), Some(from)) = (p.as_object_mut(), change.as_object()) {
        for (k, v) in from {
            into.insert(k.clone(), v.clone());
        }
    }
    p
}

/// `intent.set`'s `value` for a style, in the active setup's process.
fn style_value(app: &SolveApp, style: &str) -> Value {
    json!({"mode": app.session.doc.fabrication_mode().name(), "text": style})
}

/// The menu of an item: its state, its style (print bridges), whether the view draws it, and
/// Delete, which forgets what was chosen for it. Every entry is an `intent.set`.
pub(crate) fn item_items(app: &SolveApp, kind: &str, body: &str, face: &str) -> Vec<Item> {
    let pick = Pick { kind: kind.to_string(), body: body.to_string(), face: face.to_string() };
    let Some(e) = entry_of(app, &pick) else { return Vec::new() };
    let mut out: Vec<Item> = Vec::new();
    for (state, label) in [("auto", "Auto"), ("on", "On"), ("off", "Off")] {
        out.push(cmd(app, "intent.set", label).with(set(&pick, json!({"state": state}))).checked(e.state.name() == state));
    }
    if let Some(now) = e.style.as_deref() {
        out.push(Item::sep());
        for (style, label) in [("criss_cross", "Criss-cross"), ("floor", "Floor")] {
            out.push(cmd(app, "intent.set", label).with(set(&pick, json!({"value": style_value(app, style)}))).checked(now == style));
        }
    }
    out.push(Item::sep());
    out.push(cmd(app, "intent.set", "Show/Hide").with(set(&pick, json!({"visible": !e.visible}))));
    let saved = app.session.doc.manufacturing_intent.item(&e.kind, &e.body, face).is_some();
    let mut forget = json!({"state": "auto"});
    if e.style.is_some() {
        forget["value"] = json!({"mode": app.session.doc.fabrication_mode().name()});
    }
    out.push(cmd(app, "intent.set", "Delete").with(set(&pick, forget)).on(saved));
    out
}

/// The item panel: what the picked item is and how it stands, its state, its style, and the eye.
/// Each change is one `intent.set`, so it undoes.
pub(crate) fn panel(app: &mut SolveApp, ctx: &egui::Context) {
    let Some(pick) = app.tree.picked_intent.clone() else { return };
    let Some(e) = entry_of(app, &pick) else {
        app.tree.picked_intent = None;
        return;
    };
    // The card goes when a modal dialog opens (it would draw under it), when something in the model
    // is selected (a face clicked in the view) and on Esc, like the other floating cards.
    if app.dialog.is_some() || !app.session.selection.is_empty() || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        app.tree.picked_intent = None;
        return;
    }
    let title = format!("{} · {}", kind_label(app, &e.kind), e.instance);
    let status = status_text(app, &e.status);
    let (state_names, style_names) =
        (STATES.iter().map(|s| state_label(app, s)).collect::<Vec<_>>(), STYLES.iter().map(|s| style_label(app, s)).collect::<Vec<_>>());
    let (pivot, at) = crate::shell::floating_editor_anchor(app, ctx);
    let mut changes: Vec<Value> = Vec::new();
    let closed = ui_kit::Window::new(egui::Id::unique("sc_intent_item_panel"), "point", &title).placed(pivot, at).show_body(ctx, |ui| {
        let label = tr!(app, "ui.intent.item_status").to_string();
        let _ = ui_kit::value_row(ui, &label, &status);
        let mut state = STATES.iter().position(|s| *s == e.state.name()).unwrap_or(0);
        let options: Vec<&str> = state_names.iter().map(String::as_str).collect();
        let targets = ["intent_item:state:auto", "intent_item:state:on", "intent_item:state:off"];
        let label = tr!(app, "ui.intent.item_state").to_string();
        let picked =
            ui_kit::row(ui, &label, |ui| ui_kit::segmented(ui, &mut state, &options, ui_kit::Segments { targets: &targets, ..Default::default() }));
        if picked && let Some(state) = STATES.get(state) {
            changes.push(set(&pick, json!({"state": state})));
        }
        if let Some(now) = e.style.as_deref() {
            let mut style = STYLES.iter().position(|s| *s == now).unwrap_or(0);
            let options: Vec<&str> = style_names.iter().map(String::as_str).collect();
            let targets = ["intent_item:style:criss_cross", "intent_item:style:floor"];
            let label = tr!(app, "ui.intent.item_style").to_string();
            let picked = ui_kit::row(ui, &label, |ui| {
                ui_kit::segmented(ui, &mut style, &options, ui_kit::Segments { targets: &targets, ..Default::default() })
            });
            if picked && let Some(style) = STYLES.get(style) {
                changes.push(set(&pick, json!({"value": style_value(app, style)})));
            }
        }
        if let Some(change) = hole_recipe(app, ui, &e) {
            changes.push(change);
        }
        let label = tr!(app, "ui.intent.item_visible").to_string();
        if ui_kit::checkbox_row(ui, "intent_item_visible", &label, e.visible) {
            changes.push(set(&pick, json!({"visible": !e.visible})));
        }
    });
    for change in changes {
        if let Err(error) = app.run("intent.set", change) {
            app.set_status(error, true);
        }
    }
    if closed {
        app.tree.picked_intent = None;
    }
}

/// Shared recipe editor in the item panel and Manufacturing settings.
pub(crate) fn hole_recipe(app: &SolveApp, ui: &mut egui::Ui, e: &Entry) -> Option<Value> {
    if e.kind != "hole_process" {
        return None;
    }
    let mode = app.session.doc.fabrication_mode();
    let first = e.target.first()?;
    let saved = app.session.doc.manufacturing_intent.item(&e.kind, &e.body, first).and_then(|i| i.values.get(&mode));
    let pick = Pick::of(e);
    let mut change = None;
    let tapped = saved.and_then(|v| v.field_text("thread")).is_some();
    if mode == solidcraft_engine::doc::FabricationMode::Fdm {
        let mut recipe = usize::from(tapped);
        ui_kit::choice_row(
            ui,
            tr!(app, "ui.intent.item_kind"),
            "hole_recipe",
            &mut recipe,
            &[tr!(app, "ui.intent.insert_preset"), tr!(app, "ui.intent.thread")],
        );
        if recipe != usize::from(tapped) {
            let fields = if recipe == 1 { json!({"thread":"M3x0.5"}) } else { json!({"preset":"m3"}) };
            return Some(set(&pick, json!({"value":{"mode":mode.name(),"fields":fields}})));
        }
    }
    let fields: &[(&str, &str, &str)] = if mode == solidcraft_engine::doc::FabricationMode::Fdm && !tapped {
        &[
            ("preset", "ui.intent.insert_preset", "m3"),
            ("bore_diameter", "ui.intent.bore_diameter", "4"),
            ("bore_depth", "ui.intent.bore_depth", "5.7"),
            ("chamfer", "ui.intent.chamfer", "0.4"),
        ]
    } else {
        &[("thread", "ui.intent.thread", "M3x0.5"), ("depth", "ui.intent.thread_depth", "6")]
    };
    for &(key, label, default) in fields {
        let id = ui.make_persistent_id((&e.body, first, mode.name(), key));
        let initial = saved
            .and_then(|v| v.field_text(key).map(str::to_string).or_else(|| v.field_number(key).map(|n| n.to_string())))
            .unwrap_or_else(|| default.into());
        let mut text = ui.ctx().data_mut(|d| d.get_temp::<String>(id)).unwrap_or(initial);
        let (committed, _) = ui_kit::text_row(ui, app.tr_by_id(label), &mut text, default);
        ui.ctx().data_mut(|d| d.insert_temp(id, text.clone()));
        if committed {
            let mut values = serde_json::Map::new();
            if let Some(solidcraft_engine::doc::IntentValue::Fields { fields }) = saved {
                for (k, v) in fields {
                    let v = match v {
                        solidcraft_engine::doc::IntentValue::Text { value } => json!(value),
                        solidcraft_engine::doc::IntentValue::Number { value } => json!(value),
                        solidcraft_engine::doc::IntentValue::Flag { value } => json!(value),
                        _ => continue,
                    };
                    values.insert(k.clone(), v);
                }
            }
            let value = if key == "preset" || key == "thread" {
                json!(text)
            } else if let Ok(n) = text.parse::<f64>() {
                json!(n)
            } else {
                continue;
            };
            values.insert(key.into(), value);
            change = Some(set(&pick, json!({"value": {"mode": mode.name(), "fields": values}})));
        }
    }
    change
}
