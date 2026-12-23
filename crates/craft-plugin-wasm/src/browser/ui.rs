//! Conversion between jco's WIT objects and the shared panel model.
use craft_plugin::{HostError, Result, RuntimeManifest, ui as model};
use serde_json::{Map, Value};

fn invalid(reason: impl ToString) -> HostError {
    HostError::InvalidInput { field: "ui-provider.describe".into(), reason: reason.to_string() }
}

fn snake(name: &str) -> String {
    let mut result = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            result.push('_');
            result.push(c.to_ascii_lowercase());
        } else {
            result.push(c);
        }
    }
    result
}

/// WIT variants use `{tag, val}`; serde uses an externally tagged object.
fn variant(value: Value) -> Result<Value> {
    let Value::Object(mut object) = value else { return Err(invalid("expected a WIT variant")) };
    let tag = object.remove("tag").and_then(|v| v.as_str().map(str::to_owned)).ok_or_else(|| invalid("missing variant tag"))?;
    if let Some(payload) = object.remove("val") { Ok(Value::Object(Map::from_iter([(tag, payload)]))) } else { Ok(Value::String(tag)) }
}

fn normalize(value: Value, depth: usize) -> Result<Value> {
    if depth > 64 {
        return Err(invalid("declarations exceed 64 nested levels"));
    }
    match value {
        Value::Array(values) => values.into_iter().map(|value| normalize(value, depth + 1)).collect::<Result<Vec<_>>>().map(Value::Array),
        Value::Object(values) => {
            let mut result = Map::new();
            for (key, value) in values {
                let key = snake(&key);
                let value = normalize(value, depth + 1)?;
                let value = match key.as_str() {
                    "widget" => {
                        let mut widget = variant(value)?;
                        if let Some(tree) = widget.get_mut("controls") {
                            *tree = serde_json::to_value(controls(tree.take())?).map_err(invalid)?;
                        }
                        widget
                    }
                    "enabled" if !value.is_null() => {
                        let tag = value.get("tag").and_then(Value::as_str).ok_or_else(|| invalid("missing enabled tag"))?;
                        let payload = value.get("val").cloned().ok_or_else(|| invalid("missing enabled value"))?;
                        match tag {
                            "literal" if payload.is_boolean() => payload,
                            "bind" if payload.is_string() => Value::Object(Map::from_iter([("bind".into(), payload)])),
                            _ => return Err(invalid("invalid enabled variant")),
                        }
                    }
                    _ => value,
                };
                result.insert(key, value);
            }
            Ok(Value::Object(result))
        }
        value => Ok(value),
    }
}

pub(super) fn declarations(value: Value, runtime: &RuntimeManifest) -> Result<model::Declarations> {
    let mut declarations: model::Declarations = serde_json::from_value(normalize(value, 0)?).map_err(invalid)?;
    if let Some(approved) = runtime.ui.as_ref() {
        for panel in &mut declarations.panels {
            if let Some(declared) = approved.panel(&panel.id) {
                panel.initially_visible = declared.initially_visible;
                panel.default_height = declared.default_height;
                panel.on_show.clone_from(&declared.on_show);
            }
        }
    }
    declarations.validate(runtime)?;
    if runtime.ui.as_ref().is_some_and(|approved| approved != &declarations) {
        return Err(HostError::InvalidManifest {
            field: "runtime.ui".into(),
            reason: "ui-provider.describe differs from the manifest's approved declarations".into(),
        });
    }
    Ok(declarations)
}

/// The declared panels with the control trees the plugin last set: the buttons on screen now.
/// The approved declarations stay as they are, and a press is checked against these.
pub(super) fn live<H: craft_plugin::PluginHost>(host: &H, mut panels: model::Declarations, runtime: &RuntimeManifest) -> Result<model::Declarations> {
    for panel in &mut panels.panels {
        if let Some(tree) = host.ui_controls(&panel.id) {
            for node in &mut panel.layout.nodes {
                if matches!(node.widget, model::Widget::Controls(_)) {
                    node.widget = model::Widget::Controls(tree.clone());
                }
            }
        }
    }
    panels.validate(runtime)?;
    Ok(panels)
}

pub(super) fn event(event: &model::UiEvent) -> Result<Value> {
    let mut value = serde_json::to_value(event).map_err(invalid)?;
    if let Some(scalar) = value.get_mut("value") {
        *scalar = match scalar.take() {
            Value::String(tag) => serde_json::json!({"tag": tag}),
            Value::Object(object) => {
                let (tag, payload) = object.into_iter().next().ok_or_else(|| invalid("empty event value"))?;
                let payload = if tag == "integer" { Value::String(payload.to_string()) } else { payload };
                serde_json::json!({"tag": tag, "val": payload})
            }
            Value::Null => Value::Null,
            _ => return Err(invalid("invalid event value")),
        };
    }
    Ok(value)
}

pub(super) fn data(value: Value) -> Result<Vec<model::Datum>> {
    let Value::Array(values) = value else { return Err(invalid("expected datum list")) };
    values
        .into_iter()
        .map(|mut value| {
            let object = value.as_object_mut().ok_or_else(|| invalid("expected datum"))?;
            let mut scalar = object.remove("value").ok_or_else(|| invalid("missing datum value"))?;
            if scalar.get("tag").and_then(Value::as_str) == Some("integer") {
                if let Some(text) = scalar.get("val").and_then(Value::as_str) {
                    let integer: i64 = text.parse().map_err(invalid)?;
                    scalar["val"] = Value::from(integer);
                }
            }
            object.insert("value".into(), variant(scalar)?);
            serde_json::from_value(value).map_err(invalid)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wasm_bindgen_test::wasm_bindgen_test;

    #[wasm_bindgen_test]
    fn panel_v2_buttons_keep_enabled_bindings() {
        let value = normalize(
            json!({"widget": {"tag": "button", "val": {
                "label": "Next", "icon": null, "entry": "next",
                "enabled": {"tag": "bind", "val": "/ready"}
            }}}),
            0,
        )
        .expect("valid WIT button");
        let node: model::Node = serde_json::from_value(value).expect("shared node model");
        assert!(matches!(node.widget, model::Widget::Button(model::ButtonSpec {
            enabled: Some(model::BindableBool::Binding { bind }), ..
        }) if bind == "/ready"));
    }

    #[wasm_bindgen_test]
    fn panel_values_round_trip_without_losing_integer_precision() {
        let event = model::UiEvent {
            panel: "lesson".into(),
            event: model::EventKind::Change,
            path: "/step".into(),
            row: None,
            value: Some(model::UiValue::Integer(i64::MAX)),
        };
        let wire = super::event(&event).expect("event");
        let converted = data(json!([{"path": "/step", "value": wire["value"]}])).expect("data");
        assert_eq!(converted[0].value, model::UiValue::Integer(i64::MAX));
    }

    #[wasm_bindgen_test]
    fn oversized_ui_nesting_is_refused() {
        let mut value = Value::Null;
        for _ in 0..66 {
            value = json!([value]);
        }
        assert!(normalize(value, 0).is_err());
    }
}

#[derive(serde::Deserialize)]
struct ControlTree {
    root: u32,
    nodes: Vec<ControlNode>,
}
#[derive(serde::Deserialize)]
struct ControlNode {
    control: String,
    id: String,
    props: Vec<Prop>,
    children: Vec<u32>,
}
#[derive(serde::Deserialize)]
struct Prop {
    name: String,
    value: PropValue,
}
#[derive(serde::Deserialize)]
#[serde(tag = "tag", content = "val", rename_all = "kebab-case")]
enum PropValue {
    Flag(bool),
    Number(f64),
    Text(String),
    Bind(String),
}
use std::collections::BTreeSet;
fn limit(reason: &str) -> HostError {
    HostError::LimitExceeded { limit: reason.into() }
}
pub(super) fn controls(value: Value) -> Result<model::ControlsSpec> {
    control_tree(serde_json::from_value(value).map_err(invalid)?)
}
// Included with the additive ui-v3 adapter; older panel interfaces remain unchanged.
fn control_tree(tree: ControlTree) -> Result<model::ControlsSpec> {
    fn bad(reason: &str) -> HostError {
        HostError::InvalidInput { field: "ui.controls".into(), reason: reason.into() }
    }
    fn visit(index: u32, nodes: &[ControlNode], seen: &mut BTreeSet<u32>, depth: usize) -> Result<Value> {
        if depth >= model::CONTROLS_MAX_DEPTH {
            return Err(limit("ui.controls: at most 16 levels deep"));
        }
        if !seen.insert(index) {
            return Err(bad("control nodes must form a tree, without cycles or shared children"));
        }
        let node = nodes.get(index as usize).ok_or_else(|| bad("control child index is out of range"))?;
        if node.props.len() > 32 {
            return Err(limit("ui.controls: at most 32 props per node"));
        }
        let mut object = serde_json::Map::new();
        object.insert("control".into(), Value::String(node.control.clone()));
        object.insert("id".into(), Value::String(node.id.clone()));
        for prop in &node.props {
            let value = match &prop.value {
                PropValue::Flag(value) => Value::Bool(*value),
                PropValue::Number(value) => serde_json::Number::from_f64(*value).map(Value::Number).ok_or_else(|| bad("numbers must be finite"))?,
                PropValue::Text(value) => Value::String(value.clone()),
                PropValue::Bind(value) => serde_json::json!({"bind": value}),
            };
            if prop.name == "children" || object.insert(prop.name.clone(), value).is_some() {
                return Err(bad("duplicate or reserved control prop"));
            }
        }
        if !node.children.is_empty() {
            let children = node.children.iter().map(|child| visit(*child, nodes, seen, depth + 1)).collect::<Result<Vec<_>>>()?;
            object.insert("children".into(), Value::Array(children));
        }
        Ok(Value::Object(object))
    }
    if tree.nodes.len() > model::MAX_WIDGETS {
        return Err(limit("ui.controls: at most 512 nodes"));
    }
    let mut seen = BTreeSet::new();
    let root = visit(tree.root, &tree.nodes, &mut seen, 0)?;
    if seen.len() != tree.nodes.len() {
        return Err(bad("control tree contains unreachable nodes"));
    }
    Ok(model::ControlsSpec { root })
}

#[cfg(test)]
mod controls_tests {
    use super::*;
    use serde_json::json;
    use wasm_bindgen_test::wasm_bindgen_test;

    #[wasm_bindgen_test]
    fn flat_controls_reject_invalid_graphs_and_hostile_props() {
        let node = |children: Vec<u32>| json!({"control":"column","id":"root","props":[],"children":children});
        for value in [
            json!({"root":0,"nodes":[]}),
            json!({"root":1,"nodes":[node(vec![])]}),
            json!({"root":0,"nodes":[node(vec![0])]}),
            json!({"root":0,"nodes":[node(vec![1,1]),node(vec![])]}),
            json!({"root":0,"nodes":[node(vec![]),node(vec![])]}),
            json!({"root":0,"nodes":[{"control":"column","id":"root","children":[],"props":[
                {"name":"id","value":{"tag":"text","val":"reserved"}}
            ]}]}),
        ] {
            assert!(controls(value).is_err());
        }
        let tree = controls(json!({"root":0,"nodes":[{"control":"label","id":"title","children":[],"props":[
            {"name":"text","value":{"tag":"text","val":"Ready"}}
        ]}]}))
        .unwrap();
        assert_eq!(tree.root["text"], "Ready");
    }
}
