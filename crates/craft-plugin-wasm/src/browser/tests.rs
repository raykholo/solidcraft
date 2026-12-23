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
    panel_controls: Option<craft_plugin::ui::ControlsSpec>,
    own_grants: Option<Value>,
    timers: Vec<(u64, String, bool)>,
    marker: Option<(String, Option<String>)>,
    refuse_next: Option<HostError>,
}
impl PluginHost for Host {
    fn own_grants(&mut self) -> Result<Value> {
        self.own_grants.clone().ok_or_else(|| HostError::PermissionDenied { permission: "grant query requires a running plugin".into() })
    }
    fn ui_set_controls(&mut self, _: &str, tree: &craft_plugin::ui::ControlsSpec, _: &craft_plugin::RuntimeManifest) -> Result<()> {
        self.panel_controls = Some(tree.clone());
        Ok(())
    }
    fn ui_controls(&self, _: &str) -> Option<craft_plugin::ui::ControlsSpec> {
        self.panel_controls.clone()
    }
    fn ui_point_at(&mut self, panel: &str, target: Option<&str>) -> Result<()> {
        if target == Some("nowhere") {
            return Err(HostError::InvalidInput { field: "target".into(), reason: "unknown control".into() });
        }
        self.marker = Some((panel.into(), target.map(str::to_owned)));
        Ok(())
    }
    fn schedule_timer(&mut self, ms: u64, entry: &str, repeating: bool) -> Result<()> {
        self.timers.push((ms, entry.into(), repeating));
        Ok(())
    }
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
        if let Some(refusal) = self.refuse_next.take() {
            return Err(refusal);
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
    assert_eq!(result.unwrap(), json!({"value":2}), "the entry answers with its last command's result");
    assert_eq!((host.value, host.commits, host.rollbacks), (2, 1, 0));
    let (host, result) = crate::run(host, &manifest, &bytes, "make", &json!({}));
    result.unwrap();
    assert_eq!((host.value, host.commits), (4, 2));
}
/// As on the desktop (#25682): the plugin gets a command's own error back and its run goes on and
/// commits; a refused permission, a limit, or a cancel from the host still ends the run.
#[wasm_bindgen_test(async)]
async fn a_commands_own_error_comes_back_and_only_host_refusals_end_the_run() {
    let manifest = manifest();
    let bytes = fixture("0.2.0");
    prepare_fixture(&manifest, &bytes).await;
    let failed = HostError::CommandFailed { command: "app.write".into(), reason: "no body `Nope`".into() };
    let host = Host { value: 7, refuse_next: Some(failed), ..Host::default() };
    let (host, result) = crate::run(host, &manifest, &bytes, "make", &json!({}));
    result.unwrap();
    assert_eq!((host.value, host.commits, host.rollbacks), (8, 1, 0), "the second call ran after the first was refused");
    for refusal in [
        HostError::PermissionDenied { permission: "command app.write: outside the folders this agent may use".into() },
        HostError::LimitExceeded { limit: "command JSON size".into() },
        HostError::Cancelled,
    ] {
        let host = Host { value: 7, refuse_next: Some(refusal.clone()), ..Host::default() };
        let (host, result) = crate::run(host, &manifest, &bytes, "make", &json!({}));
        assert_eq!(result.unwrap_err(), refusal);
        assert_eq!((host.value, host.commits, host.rollbacks), (7, 0, 1), "{refusal}");
    }
}
/// `sketch.constraint.*` and 121 names is a valid manifest that expands past 128 commands.
#[wasm_bindgen_test(async)]
async fn an_expanded_command_list_may_pass_the_written_limit_but_not_the_catalogue() {
    let mut manifest = manifest();
    let commands = &mut manifest.runtime.as_mut().unwrap().commands;
    commands.extend((0..140).map(|n| format!("app.extra{n}")));
    let catalog: Vec<_> = commands.iter().map(|name| CommandSchema { name: name.clone(), ..Host::default().command_catalog().remove(0) }).collect();
    let bytes = fixture("0.2.0");
    prepare_fixture(&manifest, &bytes).await;
    let host = Host { catalog: Some(catalog), ..Host::default() };
    let (host, result) = crate::run(host, &manifest, &bytes, "make", &json!({}));
    assert_eq!(result.unwrap(), json!({"value":2}));
    assert_eq!(host.commits, 1);
    let (host, result) = crate::run(Host::default(), &manifest, &bytes, "make", &json!({}));
    assert!(matches!(result, Err(HostError::InvalidManifest { field, .. }) if field == "runtime.commands"));
    assert_eq!(host.value, 0, "nothing ran");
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
        let mut manifest =
            craft_plugin::parse_manifest_for_version(LEARN_MANIFEST.as_bytes(), "learn", "the test host", "0.68.0").expect("Learn manifest");
        // The app resolves command groups before a run; this test names each command itself.
        manifest.runtime.as_mut().expect("Learn runtime").commands.retain(|name| !name.ends_with(".*"));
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
        if let Some(shown) = &host.panel_controls {
            // Start replaced the buttons: Next is one the package need not declare up front.
            assert!(shown.root.to_string().contains(r#""next""#), "the lesson shows Next");
            let next = craft_plugin::ui::UiEvent { path: "next".into(), ..event.clone() };
            let (after, pressed) = crate::run_ui_event(host, &manifest, LEARN_COMPONENT, "next", &json!({}), &next);
            pressed.expect("Learn Next panel event");
            host = after;
            assert_eq!(host.commits, 2);
            host.commits = 1;
        }
        let edits = host.value;
        let (host, checked) = crate::run(host, &manifest, LEARN_COMPONENT, "check", &json!({}));
        checked.expect("Learn read check");
        assert_eq!(host.value, edits, "check does not invoke an edit command");
        assert_eq!(host.commits, 2);
        assert_eq!(host.rollbacks, 0);
    }
}

#[wasm_bindgen_test]
fn own_grants_requires_host_capability_and_propagates_host_refusal() {
    let mut manifest = manifest();
    let runtime = manifest.runtime.as_ref().unwrap().clone();
    let mut denied = state::State::new(Host::default(), &manifest, &runtime, Effect::Read, false);
    assert!(matches!(denied.dispatch("grants.get", "[]"), Err(HostError::PermissionDenied { .. })));
    manifest.capabilities.push("host@0.1".into());
    let mut refused = state::State::new(Host::default(), &manifest, &runtime, Effect::Read, false);
    assert!(refused.dispatch("grants.get", "[]").is_err());
}

#[wasm_bindgen_test(async)]
async fn controls_component_describes_receives_events_and_replaces_its_tree() {
    let mut manifest = browser_panel_manifest();
    manifest.capabilities.push("ui-controls@0.1".into());
    let root = json!({"control":"column","id":"root","children":[
        {"control":"label","id":"title","text":"Initial","role":"heading"},
        {"control":"slider","id":"depth","label":"Depth","min":0.0,"max":10.0,"value":3.0,"on_change":"make"},
        {"control":"button","id":"make","label":"Make","on_press":"make"}
    ]});
    let declarations = manifest.runtime.as_mut().unwrap().ui.as_mut().unwrap();
    declarations.ui_version = 2;
    declarations.panels[0].layout = serde_json::from_value(json!({"root":0,"nodes":[{"widget":{"controls":{"root":root}}}]})).unwrap();
    let (package, version) = "craft:plugin@0.2.0".split_once('@').unwrap();
    let source = include_str!("../controls_fixture.wat")
        .replace("__PACKAGE__", package)
        .replace("__VERSION__", version)
        .replace("__COMMAND__", "app.write")
        .replace("__COMMAND_LEN__", "9")
        .replace("__ARGS__", "{}")
        .replace("__ARGS_LEN__", "2");
    let component = wat::parse_str(source).unwrap();
    prepare_fixture(&manifest, &component).await;
    let mut undeclared = manifest.clone();
    undeclared.capabilities.retain(|cap| cap != "ui-controls@0.1");
    assert!(matches!(check_component(&undeclared, &component), Err(HostError::PermissionDenied { .. })));
    let mut newer = manifest.clone();
    newer.capabilities.retain(|cap| cap != "ui-controls@0.1");
    newer.capabilities.push("ui-controls@0.2".into());
    assert!(matches!(check_component(&newer, &component), Err(HostError::UnsupportedCapability { .. })));
    let (_, described) = crate::describe_ui(Host::default(), &manifest, &component);
    assert_eq!(described.unwrap(), manifest.runtime.as_ref().unwrap().ui.clone().unwrap());
    for (kind, path, value) in [
        (craft_plugin::ui::EventKind::Press, "make", None),
        (craft_plugin::ui::EventKind::Change, "depth", Some(craft_plugin::ui::UiValue::Number(5.0))),
    ] {
        let event = craft_plugin::ui::UiEvent { panel: "jobs".into(), event: kind, path: path.into(), row: None, value };
        let (app, result) = crate::run_ui_event(Host::default(), &manifest, &component, "make", &json!({}), &event);
        result.unwrap();
        assert_eq!(app.panel_controls.unwrap().root["children"][0]["text"], "Updated");
        assert_eq!((app.value, app.commits), (1, 1));
    }
    // A button the plugin added later works, and only while its tree is on screen.
    let later: craft_plugin::ui::ControlsSpec = serde_json::from_value(json!({"root":{"control":"column","id":"root","children":[
        {"control":"button","id":"later","label":"Next","on_press":"make"}
    ]}}))
    .unwrap();
    let press = |path: &str| craft_plugin::ui::UiEvent {
        panel: "jobs".into(),
        event: craft_plugin::ui::EventKind::Press,
        path: path.into(),
        row: None,
        value: None,
    };
    let shown = Host { panel_controls: Some(later.clone()), ..Default::default() };
    let (app, result) = crate::run_ui_event(shown, &manifest, &component, "make", &json!({}), &press("later"));
    result.unwrap();
    assert_eq!((app.value, app.commits), (1, 1));
    let shown = Host { panel_controls: Some(later), ..Default::default() };
    assert!(crate::run_ui_event(shown, &manifest, &component, "make", &json!({}), &press("make")).1.is_err());
    assert!(crate::run_ui_event(Host::default(), &manifest, &component, "make", &json!({}), &press("later")).1.is_err());
}

#[wasm_bindgen_test]
fn timers_reach_the_host_only_with_the_capability_and_a_real_delay() {
    let mut manifest = browser_panel_manifest();
    let state = |manifest: &Manifest| {
        let runtime = manifest.runtime.as_ref().unwrap();
        let mut state = state::State::new(Host::default(), manifest, runtime, Effect::Read, false);
        state.set_panels(runtime.ui.clone().unwrap()).unwrap();
        state
    };
    assert!(state(&manifest).dispatch("timer.after", r#"["250","make"]"#).is_err(), "not declared");
    manifest.capabilities.push("timer@0.1".into());
    let mut granted = state(&manifest);
    granted.dispatch("timer.after", r#"["250","make"]"#).unwrap();
    granted.dispatch("timer.every", r#"["60000","make"]"#).unwrap();
    assert_eq!(granted.host.timers, [(250, "make".into(), false), (60000, "make".into(), true)]);
    for refused in [r#"["249","make"]"#, r#"["1000","Not An Id"]"#, r#"["soon","make"]"#] {
        assert!(state(&manifest).dispatch("timer.after", refused).is_err(), "{refused}");
    }
}

#[wasm_bindgen_test]
fn a_marker_needs_the_capability_and_a_refused_one_does_not_end_the_run() {
    let mut manifest = browser_panel_manifest();
    let state = |manifest: &Manifest| {
        let runtime = manifest.runtime.as_ref().unwrap();
        let mut state = state::State::new(Host::default(), manifest, runtime, Effect::Read, false);
        state.set_panels(runtime.ui.clone().unwrap()).unwrap();
        state
    };
    assert!(state(&manifest).dispatch("guidance.point-at", r#"["jobs","browser"]"#).is_err(), "not declared");
    manifest.capabilities.push("point-at@0.1".into());
    let mut granted = state(&manifest);
    granted.dispatch("guidance.point-at", r#"["jobs","sketch.create"]"#).unwrap();
    assert_eq!(granted.host.marker, Some(("jobs".into(), Some("sketch.create".into()))));
    for refused in [r#"["other","browser"]"#, r#"["jobs","nowhere"]"#] {
        assert!(granted.dispatch("guidance.point-at", refused).is_err(), "{refused}");
    }
    granted.dispatch("guidance.point-at", r#"["jobs",null]"#).unwrap();
    assert_eq!(granted.host.marker, Some(("jobs".into(), None)));
    let (_, result) = granted.finish(Ok(Value::Null), false);
    result.unwrap();
}

/// The marker's error is a type of its own, so the component has to read it back as one.
#[wasm_bindgen_test(async)]
async fn a_component_reads_a_refused_marker_and_carries_on() {
    let source = include_str!("../fixture.wat").replace("__PACKAGE__", "craft:plugin").replace("__VERSION__", "0.2.0");
    let marker = r#"
  (import "craft:host/guidance@0.1.0" (instance $guidance
    (type $reasons (variant (case "unsupported" string) (case "refused" string)))
    (export "guidance-error" (type $guidance-error (eq $reasons)))
    (export "point-at" (func (param "panel" string) (param "target" (option string))
      (result (result (error $guidance-error)))))))
  (alias export $guidance "point-at" (func $point-at))
  (core func $point-at-lowered (canon lower (func $point-at)
    (memory $memory) (realloc __REALLOC__) string-encoding=utf8))
  (core module $marker-probe
    (import "guidance" "point-at" (func $point (param i32 i32 i32 i32 i32 i32)))
    (import "guidance" "memory" (memory 1))
    (func $check
      i32.const 0 i32.const 0 i32.const 0 i32.const 0 i32.const 0 i32.const 128 call $point
      ;; err, refused
      i32.const 128 i32.load8_u i32.const 1 i32.ne if unreachable end
      i32.const 132 i32.load8_u i32.const 1 i32.ne if unreachable end)
    (start $check))
  (core instance $marker-imports (export "point-at" (func $point-at-lowered)) (export "memory" (memory $memory)))
  (core instance $marker-probe (instantiate $marker-probe (with "guidance" (instance $marker-imports))))
"#;
    let realloc = if source.contains("(core func $cabi_realloc") { "$cabi_realloc" } else { "$realloc" };
    let end = source.rfind(')').unwrap();
    let bytes = wat::parse_str(format!("{}{}\n)", &source[..end], marker.replace("__REALLOC__", realloc))).unwrap();
    let mut manifest = manifest();
    manifest.capabilities.push("point-at@0.1".into());
    prepare_fixture(&manifest, &bytes).await;
    let (host, result) = crate::run(Host::default(), &manifest, &bytes, "make", &json!({}));
    result.unwrap();
    assert_eq!((host.commits, host.marker), (1, None));
    manifest.capabilities.retain(|cap| cap != "point-at@0.1");
    assert!(matches!(check_component(&manifest, &bytes), Err(HostError::PermissionDenied { .. })));
}

/// The app lowers a background run to 16 MiB, so that size must be ready as well.
#[wasm_bindgen_test(async)]
async fn preparing_a_large_plugin_also_prepares_its_background_runs() {
    let mut manifest = manifest();
    manifest.runtime.as_mut().unwrap().limits.memory_mib = 64;
    let bytes = fixture("0.2.0");
    prepare_fixture(&manifest, &bytes).await;
    manifest.runtime.as_mut().unwrap().limits.memory_mib = 16;
    check_component(&manifest, &bytes).unwrap();
    let (host, result) = crate::run(Host::default(), &manifest, &bytes, "make", &json!({}));
    result.unwrap();
    assert_eq!(host.commits, 1);
}

fn browser_panel_manifest() -> Manifest {
    let mut manifest = manifest();
    manifest.capabilities.push("ui@0.1".into());
    manifest.runtime.as_mut().unwrap().ui = Some(
        serde_json::from_value(json!({
            "ui_version":1,"panels":[{"id":"jobs","title":"Jobs","zones":["bottom"],
            "layout":{"root":0,"nodes":[{"widget":{"button":{"label":"Make","entry":"make"}}}]}}]
        }))
        .unwrap(),
    );
    manifest
}

#[wasm_bindgen_test(async)]
async fn own_grants_import_is_linked_only_with_host_capability() {
    let source = include_str!("../fixture.wat");
    let query = r#"
  (import "craft:host/grants@0.1.0" (instance $grants-query
    (export "get" (func (result string)))))
  (alias export $grants-query "get" (func $get-grants))
  (core func $get-grants-lowered (canon lower (func $get-grants)
    (memory $memory) (realloc __REALLOC__) string-encoding=utf8))
  (core module $grant-probe
    (import "query" "get" (func $get (param i32)))
    (func $check i32.const 128 call $get)
    (start $check))
  (core instance $grant-imports (export "get" (func $get-grants-lowered)))
  (core instance $grant-probe (instantiate $grant-probe
    (with "query" (instance $grant-imports))))
"#;
    let (package, version) = "craft:plugin@0.2.0".split_once('@').unwrap();
    let source = source.replace("__PACKAGE__", package).replace("__VERSION__", version);
    let realloc = if source.contains("(core func $cabi_realloc") { "$cabi_realloc" } else { "$realloc" };
    let end = source.rfind(')').unwrap();
    let bytes = wat::parse_str(format!("{}{}\n)", &source[..end], query.replace("__REALLOC__", realloc))).unwrap();
    let mut manifest = manifest();
    assert!(precompile_async(&manifest, &bytes, RuntimeOptions::default()).await.is_err());
    manifest.capabilities.push("host@0.1".into());
    prepare_fixture(&manifest, &bytes).await;
    // Existing hosts can refuse this additive query without exposing any ambient authority.
    let (_, result) = crate::run(Host::default(), &manifest, &bytes, "make", &json!({}));
    assert!(result.is_err());
    let host = Host { own_grants: Some(json!({"clock":false,"command_groups":[],"folders":[],"capabilities":["host@0.1"]})), ..Host::default() };
    let (host, result) = crate::run(host, &manifest, &bytes, "make", &json!({}));
    result.unwrap();
    assert_eq!((host.value, host.commits), (2, 1));
}

#[wasm_bindgen_test]
fn rich_text_declarations_require_ui_version_four_and_preserve_package_paths() {
    let mut manifest = browser_panel_manifest();
    manifest.capabilities.retain(|cap| !cap.starts_with("ui@"));
    manifest.capabilities.push("ui@0.4".into());
    let root = json!({"control":"column","id":"root","children":[
        {"control":"heading","id":"title","text":"Make a bracket"},
        {"control":"paragraph","id":"instructions","text":"Choose the dimensions."},
        {"control":"image","id":"diagram","file":"pictures/bracket.png","alt":"Two mounting holes"}
    ]});
    let runtime = manifest.runtime.as_mut().unwrap();
    let panels = runtime.ui.as_mut().unwrap();
    panels.ui_version = 4;
    panels.panels[0].layout = serde_json::from_value(json!({"root":0,"nodes":[{"widget":{"controls":{"root":root}}}]})).unwrap();
    assert!(memory(&manifest).is_ok());
    let runtime = manifest.runtime.as_ref().unwrap();
    let approved = runtime.ui.as_ref().unwrap();
    let nodes = json!([
        {"control":"column","id":"root","props":[],"children":[1,2,3]},
        {"control":"heading","id":"title","children":[],"props":[{"name":"text","value":{"tag":"text","val":"Make a bracket"}}]},
        {"control":"paragraph","id":"instructions","children":[],"props":[{"name":"text","value":{"tag":"text","val":"Choose the dimensions."}}]},
        {"control":"image","id":"diagram","children":[],"props":[
            {"name":"file","value":{"tag":"text","val":"pictures/bracket.png"}},
            {"name":"alt","value":{"tag":"text","val":"Two mounting holes"}}
        ]}
    ]);
    let wire = json!({"uiVersion":4,"panels":[{"id":"jobs","title":"Jobs","zones":["bottom"],
        "layout":{"root":0,"nodes":[{"widget":{"tag":"controls","val":{"root":0,"nodes":nodes}}}]}}]});
    assert_eq!(ui::declarations(wire.clone(), runtime).unwrap(), *approved);
    assert_eq!(approved.panel_images(), vec!["pictures/bracket.png"]);
    let mut older = runtime.clone();
    older.ui.as_mut().unwrap().ui_version = 3;
    let mut wire = wire;
    wire["uiVersion"] = json!(3);
    assert!(ui::declarations(wire, &older).is_err());
}

#[wasm_bindgen_test]
fn command_namespace_snapshot_refuses_new_commands_and_read_entry_edits() {
    let mut manifest = manifest();
    manifest.capabilities.push("command-namespaces@0.1".into());
    let runtime = manifest.runtime.as_mut().unwrap();
    runtime.command_patterns.insert("app.*".into(), ["app.write".to_owned()].into());
    // The engine resolves patterns at install and intersects the run with the approved snapshot.
    runtime.commands.clear();
    let runtime = runtime.clone();
    let mut denied = state::State::new(Host::default(), &manifest, &runtime, Effect::Edit, false);
    assert!(matches!(denied.dispatch("command.run", r#"["app.write","{}"]"#), Err(HostError::PermissionDenied { .. })));
    let mut approved = runtime;
    approved.commands.insert("app.write".into());
    let mut read = state::State::new(Host::default(), &manifest, &approved, Effect::Read, false);
    assert!(matches!(read.dispatch("command.run", r#"["app.write","{}"]"#), Err(HostError::PermissionDenied { .. })));
    let mut edit = state::State::new(Host::default(), &manifest, &approved, Effect::Edit, false);
    edit.dispatch("command.run", r#"["app.write","{}"]"#).unwrap();
    assert_eq!(edit.host.value, 1);
}

#[wasm_bindgen_test(async)]
async fn panel_on_show_describes_and_populates_initial_data() {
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
    manifest.capabilities.push("panel-on-show@0.1".into());
    let runtime = manifest.runtime.as_mut().unwrap();
    runtime.ui.as_mut().unwrap().panels[0].on_show = Some("make".into());
    runtime.entries[0].effect = Effect::Read;
    let mut host = Host::default();
    let mut read_command = host.command_catalog().remove(0);
    read_command.effect = Effect::Read;
    host.catalog = Some(vec![read_command]);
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
    let (host, declarations) = crate::describe_ui(host, &manifest, &bytes);
    assert_eq!(declarations.unwrap(), manifest.runtime.as_ref().unwrap().ui.clone().unwrap());
    let (mut host, result) = crate::run(host, &manifest, &bytes, "make", &json!({"panel":"jobs"}));
    result.unwrap();
    host.data.merge_frame();
    assert_eq!(host.data.get("/jobs/0/state"), Some(&craft_plugin::ui::UiValue::Text("ready".into())));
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
    let manifest = browser_panel_manifest();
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

#[wasm_bindgen_test]
fn a_commands_own_error_is_an_answer_and_a_refused_permission_ends_the_run() {
    let manifest = manifest();
    let runtime = manifest.runtime.as_ref().unwrap();
    let state = |refusal: HostError| {
        let host = Host { value: 7, refuse_next: Some(refusal), ..Host::default() };
        let mut state = state::State::new(host, &manifest, runtime, Effect::Edit, false);
        state.begin().unwrap();
        state
    };
    let write = r#"["app.write","{}"]"#;

    let failed = HostError::CommandFailed { command: "app.write".into(), reason: "no body `Nope`".into() };
    let mut answered = state(failed.clone());
    assert_eq!(answered.dispatch("commands.run", write).unwrap_err(), failed);
    answered.dispatch("commands.run", write).unwrap();
    let (host, result) = answered.finish(Ok(Value::Null), true);
    result.unwrap();
    assert_eq!((host.value, host.commits, host.rollbacks), (8, 1, 0));

    let refused = HostError::PermissionDenied { permission: "command app.write".into() };
    let mut ended = state(refused.clone());
    assert_eq!(ended.dispatch("commands.run", write).unwrap_err(), refused);
    assert_eq!(ended.dispatch("commands.run", write).unwrap_err(), refused);
    let (host, result) = ended.finish(Ok(Value::Null), true);
    assert_eq!(result.unwrap_err(), refused);
    assert_eq!((host.value, host.commits, host.rollbacks), (7, 0, 1));
}
