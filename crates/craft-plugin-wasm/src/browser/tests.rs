//! The same original components used by the native runtime, executed in a browser.
use super::*;
use craft_plugin::{CommandSchema, FileGrant};
use serde_json::json;
use std::collections::BTreeMap;
use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

#[derive(Default)]
struct Host {
    value: usize,
    saved: Option<(usize, BTreeMap<String, Value>)>,
    settings: BTreeMap<String, Value>,
    commits: usize,
    rollbacks: usize,
    data: craft_plugin::ui::PanelData,
    catalog: Option<Vec<CommandSchema>>,
    panel_visible: bool,
}
impl PluginHost for Host {
    fn command_catalog(&self) -> Vec<CommandSchema> {
        if let Some(catalog) = &self.catalog {
            return catalog.clone();
        }
        vec![CommandSchema {
            name: "app.write".into(),
            input_schema: json!({"type":"object"}),
            output_schema: json!({"type":"object"}),
            effect: Effect::Edit,
            group: None,
        }]
    }
    fn run_command(&mut self, name: &str, _: &Value) -> Result<Value> {
        if name == "document.inspect" {
            return Ok(json!({"bodies":[],"features":[],"parameters":[],"sketches":[],"timeline":[]}));
        }
        self.value += 1;
        Ok(json!({"value": self.value}))
    }
    fn begin_transaction(&mut self) -> Result<()> {
        self.saved = Some((self.value, self.settings.clone()));
        Ok(())
    }
    fn commit_transaction(&mut self) -> Result<()> {
        self.saved = None;
        self.commits += 1;
        Ok(())
    }
    fn rollback_transaction(&mut self) -> Result<()> {
        if let Some((value, settings)) = self.saved.take() {
            self.value = value;
            self.settings = settings;
        }
        self.rollbacks += 1;
        Ok(())
    }
    fn design_token(&self) -> Result<Option<craft_plugin::DesignToken>> {
        Ok(Some(craft_plugin::DesignToken { document_id: "browser-test-design".into(), revision: "1".into() }))
    }
    fn granted_folders(&self) -> Vec<FileGrant> {
        Vec::new()
    }
    fn log(&mut self, _: &str) {}
    fn progress(&mut self, _: f32, _: &str) {}
    fn user_storage_get(&mut self, key: &str) -> Result<Option<Value>> {
        Ok(self.settings.get(key).cloned())
    }
    fn user_storage_set(&mut self, key: &str, value: &Value) -> Result<()> {
        let mut settings = self.settings.clone();
        settings.insert(key.into(), value.clone());
        craft_plugin::check_user_storage(&settings)?;
        self.settings = settings;
        Ok(())
    }
    fn user_storage_remove(&mut self, key: &str) -> Result<bool> {
        Ok(self.settings.remove(key).is_some())
    }
    fn user_storage_list(&mut self) -> Result<Vec<String>> {
        Ok(self.settings.keys().cloned().collect())
    }
    fn ui_set_data(&mut self, _: &str, updates: &[craft_plugin::ui::Datum]) -> Result<()> {
        self.data.set_data(updates)
    }
    fn ui_show_panel(&mut self, _: &str, visible: bool) -> Result<()> {
        self.panel_visible = visible;
        Ok(())
    }
    fn ui_clear_data(&mut self, _: &str) -> Result<()> {
        Ok(())
    }
}
fn manifest() -> Manifest {
    craft_plugin::parse_manifest(
        json!({"id":"sample","name":"Sample","version":"1","capabilities":["commands@0.2"],"runtime":{
            "module":"plugin.wasm","entries":[{"name":"make","effect":"edit","input_schema":{"type":"object"}}],
            "commands":["app.write"],"limits":{"fuel":100000,"memory_mib":1,"deadline_ms":5000}
        }})
        .to_string()
        .as_bytes(),
        "sample",
    )
    .unwrap()
}
fn fixture(version: &str) -> Vec<u8> {
    wat::parse_str(include_str!("../fixture.wat").replace("__PACKAGE__", "craft:plugin").replace("__VERSION__", version)).unwrap()
}
async fn prepare_fixture(manifest: &Manifest, bytes: &[u8]) {
    precompile_async(manifest, bytes, RuntimeOptions::default()).await.unwrap();
    check_component(manifest, bytes).unwrap();
}
#[wasm_bindgen_test(async)]
async fn command_fixture_commits_and_fresh_instances_repeat() {
    let manifest = manifest();
    let bytes = fixture("0.2.0");
    prepare_fixture(&manifest, &bytes).await;
    let (host, result) = crate::run(Host::default(), &manifest, &bytes, "make", &json!({}));
    assert_eq!(result.unwrap(), json!({}));
    assert_eq!((host.value, host.commits, host.rollbacks), (2, 1, 0));
    let (host, result) = crate::run(host, &manifest, &bytes, "make", &json!({}));
    result.unwrap();
    assert_eq!((host.value, host.commits), (4, 2));
}
#[wasm_bindgen_test(async)]
async fn read_entry_cannot_call_edit_command_and_rolls_back() {
    let mut manifest = manifest();
    manifest.runtime.as_mut().unwrap().entries[0].effect = Effect::Read;
    let bytes = fixture("0.2.0");
    prepare_fixture(&manifest, &bytes).await;
    let (host, result) = crate::run(Host::default(), &manifest, &bytes, "make", &json!({}));
    assert!(matches!(result, Err(HostError::PermissionDenied { .. })));
    assert_eq!((host.value, host.commits, host.rollbacks), (0, 0, 1));
}
#[wasm_bindgen_test(async)]
async fn user_storage_fixture_uses_the_host_transaction() {
    let mut manifest = manifest();
    manifest.capabilities.push("user-storage@0.1".into());
    let bytes = wat::parse_str(
        include_str!("../user_storage_fixture.wat")
            .replace("__CODE__", "i32.const 512 i32.const 5 i32.const 2048 i32.const 2 i32.const 128 call $set"),
    )
    .unwrap();
    prepare_fixture(&manifest, &bytes).await;
    let (host, result) = crate::run(Host::default(), &manifest, &bytes, "make", &json!({}));
    result.unwrap();
    assert_eq!(host.settings.get("hinge"), Some(&json!(42)));
    assert_eq!(host.commits, 1);
    manifest.runtime.as_mut().unwrap().entries[0].effect = Effect::Read;
    let (host, result) = crate::run(host, &manifest, &bytes, "make", &json!({}));
    assert!(result.is_err());
    assert_eq!(host.rollbacks, 1);
}
#[wasm_bindgen_test(async)]
async fn panel_fixture_describes_and_forwards_data() {
    let mut manifest = manifest();
    manifest.capabilities.push("ui@0.1".into());
    manifest.runtime.as_mut().unwrap().ui = Some(
        serde_json::from_value(json!({
            "ui_version":1,"panels":[{"id":"jobs","title":"Jobs","zones":["bottom"],"layout":{"root":0,"nodes":[{"widget":{"table":{
                "bind":"/jobs","row_id":"id","columns":[{"key":"state","label":"state","unit":null}],
                "select":"single","on_select":"make","on_edit":"make"
            }}}]}}],"workspaces":[]
        }))
        .unwrap(),
    );
    let bytes = wat::parse_str(
        include_str!("../ui_fixture.wat")
            .replace("__PACKAGE__", "craft:plugin")
            .replace("__VERSION__", "0.2.0")
            .replace("__COMMAND__", "app.write")
            .replace("__COMMAND_LEN__", "9")
            .replace("__ARGS__", "{}")
            .replace("__ARGS_LEN__", "2"),
    )
    .unwrap();
    let looping = wat::parse_str(
        include_str!("../ui_fixture.wat")
            .replace("__PACKAGE__", "craft:plugin")
            .replace("__VERSION__", "0.2.0")
            .replace("__COMMAND__", "app.write")
            .replace("__COMMAND_LEN__", "9")
            .replace("__ARGS__", "{}")
            .replace("__ARGS_LEN__", "2")
            .replace("(result i32) i32.const 3000)", "(result i32) (loop $forever br $forever) i32.const 3000)"),
    )
    .unwrap();
    prepare_fixture(&manifest, &looping).await;
    let (_, result) = crate::describe_ui(Host::default(), &manifest, &looping);
    assert!(matches!(result, Err(HostError::Exhausted { limit, .. }) if limit == "fuel"));
    prepare_fixture(&manifest, &bytes).await;
    // jco's import inventory omits package versions. Capability checks must still apply.
    assert!(check_imports(&bytes, memory(&manifest).unwrap(), "[]").is_err());
    let (host, declarations) = crate::describe_ui(Host::default(), &manifest, &bytes);
    assert_eq!(declarations.unwrap(), manifest.runtime.as_ref().unwrap().ui.clone().unwrap());
    let (mut host, result) = crate::run(host, &manifest, &bytes, "make", &json!({}));
    result.unwrap();
    host.data.merge_frame();
    assert_eq!(host.data.get("/jobs/0/state"), Some(&craft_plugin::ui::UiValue::Text("ready".into())));
}
#[wasm_bindgen_test(async)]
async fn network_and_wrong_interface_versions_are_refused() {
    let manifest = manifest();
    let template = include_str!("../fixture.wat").replace("__PACKAGE__", "craft:plugin").replace("__VERSION__", "0.2.0");
    for source in [template.replace("craft:plugin/commands@0.2.0", "wasi:http/outgoing-handler@0.2.0"), template.replace("@0.2.0", "@0.3.0")] {
        let bytes = wat::parse_str(source).unwrap();
        assert!(precompile_async(&manifest, &bytes, RuntimeOptions::default()).await.is_err());
    }
}
#[wasm_bindgen_test(async)]
async fn live_screen_fixture_is_explicitly_unsupported() {
    let manifest = manifest();
    let bytes = wat::parse_str(include_str!("../screen_fixture.wat").replace("__TICK__", "")).unwrap();
    assert!(precompile_async(&manifest, &bytes, RuntimeOptions::default()).await.is_err());
}

#[cfg(craft_plugin_learn_test)]
mod learn {
    use super::*;
    include!(concat!(env!("OUT_DIR"), "/learn_fixture.rs"));

    // The external Learn package requires host 0.68. This explicit test version exercises the
    // runtime without weakening the application's normal 0.67.1 installation refusal.
    #[wasm_bindgen_test(async)]
    async fn learn_package_describes_starts_from_panel_and_checks_read_only() {
        let manifest =
            craft_plugin::parse_manifest_for_version(LEARN_MANIFEST.as_bytes(), "learn", "the test host", "0.68.0").expect("Learn manifest");
        let runtime = manifest.runtime.as_ref().expect("Learn runtime");
        let catalog = runtime
            .commands
            .iter()
            .map(|name| CommandSchema {
                name: name.clone(),
                input_schema: json!({"type":"object"}),
                output_schema: json!({"type":"object"}),
                effect: if name == "document.inspect" || name == "sketch.inspect" { Effect::Read } else { Effect::Edit },
                group: None,
            })
            .collect();
        let host = Host { catalog: Some(catalog), ..Host::default() };
        prepare_fixture(&manifest, LEARN_COMPONENT).await;
        let (host, described) = crate::describe_ui(host, &manifest, LEARN_COMPONENT);
        assert_eq!(described.expect("Learn describe"), runtime.ui.clone().expect("Learn panel declarations"));
        let event = craft_plugin::ui::UiEvent {
            panel: "learn".into(),
            event: craft_plugin::ui::EventKind::Press,
            path: "start".into(),
            row: None,
            value: None,
        };
        let (mut host, started) = crate::run_ui_event(host, &manifest, LEARN_COMPONENT, "start", &json!({}), &event);
        started.expect("Learn Start panel event");
        host.data.merge_frame();
        assert!(host.panel_visible, "Start shows the Learn panel");
        assert!(!host.data.values().is_empty(), "Start supplies lesson panel data");
        assert_eq!(host.commits, 1);
        let edits = host.value;
        let (host, checked) = crate::run(host, &manifest, LEARN_COMPONENT, "check", &json!({}));
        checked.expect("Learn read check");
        assert_eq!(host.value, edits, "check does not invoke an edit command");
        assert_eq!(host.commits, 2);
        assert_eq!(host.rollbacks, 0);
    }
}

// Exercise the exact JS conversion functions used by imports and exports, before serde sees them.
#[wasm_bindgen(module = "/src/browser/runtime.js")]
extern "C" {
    fn encode_wit(value: &JsValue) -> String;
    fn decode_event(encoded: &str) -> JsValue;
    #[wasm_bindgen(catch)]
    fn host_value(iface: &str, method: &str, encoded: &str) -> std::result::Result<JsValue, JsValue>;
}

#[wasm_bindgen_test]
fn jco_numeric_lists_and_bigints_cross_json_without_loss() {
    let values = js_sys::Array::new();
    values.push(&js_sys::Uint32Array::from(&[0_u32, u32::MAX][..]));
    values.push(&js_sys::Uint8Array::from(&[0_u8, 255][..]));
    assert_eq!(encode_wit(values.as_ref()), "[[0,4294967295],[0,255]]");
    let usage = host_value("control", "usage", r#"{"ok":true,"value":{"fuelLimit":"18446744073709551615"}}"#).unwrap();
    assert_eq!(encode_wit(&usage), r#"{"fuelLimit":"18446744073709551615"}"#);
    let clock = host_value("clock", "now", r#"{"ok":true,"value":"18446744073709551615"}"#).unwrap();
    assert_eq!(encode_wit(&clock), r#""18446744073709551615""#);
}

#[wasm_bindgen_test]
fn jco_options_units_bytes_and_opaque_json_have_distinct_shapes() {
    for (iface, method) in [("user-storage", "get"), ("user-storage", "set"), ("ui", "setData")] {
        assert!(host_value(iface, method, r#"{"ok":true,"value":null}"#).unwrap().is_undefined());
    }
    let text = host_value("user-storage", "get", r#"{"ok":true,"value":"null"}"#).unwrap();
    assert_eq!(text.as_string().as_deref(), Some("null"));
    let bytes = host_value("files", "readFile", r#"{"ok":true,"value":[0,255]}"#).unwrap();
    assert!(bytes.is_instance_of::<js_sys::Uint8Array>());
    assert_eq!(encode_wit(&bytes), "[0,255]");
    let event = decode_event(r#"{"row":null,"value":null}"#);
    for key in ["row", "value"] {
        assert!(js_sys::Reflect::get(&event, &JsValue::from_str(key)).unwrap().is_undefined());
    }
    let event = decode_event(r#"{"row":"r","value":{"tag":"integer","val":"-9223372036854775808"}}"#);
    assert_eq!(encode_wit(&event), r#"{"row":"r","value":{"tag":"integer","val":"-9223372036854775808"}}"#);
    let none = decode_event(r#"{"value":{"tag":"none"}}"#);
    assert_eq!(encode_wit(&none), r#"{"value":{"tag":"none"}}"#);
}

#[wasm_bindgen_test]
fn jco_errors_preserve_variants_in_both_directions() {
    for error in [
        HostError::Cancelled,
        HostError::PermissionDenied { permission: "commands".into() },
        HostError::InvalidInput { field: "x".into(), reason: "bad".into() },
        HostError::Unsupported { reason: "format".into() },
    ] {
        let reply = json!({"ok":false,"error":wit_error(error.clone())}).to_string();
        let thrown = host_value("commands", "run", &reply).unwrap_err();
        assert_eq!(browser_error(thrown.clone()).to_string(), error.to_string());
        let wrapper = js_sys::Object::new();
        js_sys::Reflect::set(&wrapper, &JsValue::from_str("payload"), &thrown).unwrap();
        assert_eq!(browser_error(wrapper.into()).to_string(), error.to_string());
    }
}

#[wasm_bindgen_test]
fn jco_declarations_preserve_camel_case_records_and_kebab_tags() {
    let mut manifest = manifest();
    manifest.capabilities.push("ui@0.1".into());
    manifest.runtime.as_mut().unwrap().ui = Some(
        serde_json::from_value(json!({
            "ui_version":1,"panels":[{"id":"jobs","title":"Jobs","zones":["bottom"],
                "layout":{"root":0,"nodes":[{"widget":{"button":{"label":"Make","entry":"make"}}}]}}],
            "workspaces":[]
        }))
        .unwrap(),
    );
    let runtime = manifest.runtime.as_ref().unwrap();
    let wire = json!({"uiVersion":1,"panels":[{"id":"jobs","title":"Jobs","zones":["bottom"],
        "layout":{"root":0,"nodes":[{"widget":{"tag":"button","val":{"label":"Make","entry":"make"}}}]}}],
        "workspaces":[]});
    assert_eq!(ui::declarations(wire, runtime).unwrap(), *runtime.ui.as_ref().unwrap());
    let values = ui::data(json!([
        {"path":"/ref","value":{"tag":"geometry-ref","val":"face-1"}},
        {"path":"/empty","value":{"tag":"none"}}
    ]))
    .unwrap();
    assert_eq!(values[0].value, craft_plugin::ui::UiValue::GeometryRef("face-1".into()));
    assert_eq!(values[1].value, craft_plugin::ui::UiValue::None);
}
