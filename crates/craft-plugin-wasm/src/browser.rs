//! Browser component preparation and synchronous invocation after preparation.
use crate::RuntimeOptions;
use craft_plugin::{Effect, HostError, Manifest, PluginHost, Result};
use serde_json::Value;
use wasm_bindgen::prelude::*;

mod fuel;
mod state;
mod ui;

#[wasm_bindgen(module = "/src/browser/runtime.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn prepare(bytes: &[u8], memory: u32, background: u32, meter: &js_sys::Function) -> std::result::Result<JsValue, JsValue>;
    #[cfg(all(test, craft_plugin_browser_test_assets))]
    fn configure_test_tool(tools: js_sys::Array, source: &str);
    #[wasm_bindgen(catch)]
    fn check_imports(bytes: &[u8], memory: u32, capabilities: &str) -> std::result::Result<(), JsValue>;
    fn ready(bytes: &[u8], memory: u32) -> bool;
    #[wasm_bindgen(catch)]
    fn invoke(
        bytes: &[u8],
        memory: u32,
        fuel: u64,
        callback: &js_sys::Function,
        kind: &str,
        entry: &str,
        params: &str,
        event: &str,
    ) -> std::result::Result<String, JsValue>;
}
/// Listeners, timers, and on-show entries run in at most 16 MiB (the engine's `invoke_listener`).
const BACKGROUND_PAGES: u32 = 16 * 16;
fn trap(error: impl std::fmt::Debug) -> HostError {
    HostError::Trap { reason: format!("browser component: {error:?}") }
}
fn browser_error(error: JsValue) -> HostError {
    if let Some(payload) = js_sys::Reflect::get(&error, &JsValue::from_str("payload"))
        .ok()
        .filter(|value| !value.is_undefined())
        .or_else(|| Some(error.clone()))
        .and_then(|value| js_sys::JSON::stringify(&value).ok())
        .and_then(|value| value.as_string())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    {
        let text = |name: &str| payload.get("val").and_then(|value| value.get(name)).and_then(Value::as_str).unwrap_or_default().to_owned();
        let value = payload.get("val").and_then(Value::as_str).unwrap_or_default().to_owned();
        match payload.get("tag").and_then(Value::as_str) {
            Some("permission-denied") => return HostError::PermissionDenied { permission: value },
            Some("command-failed") => return HostError::CommandFailed { command: text("command"), reason: text("reason") },
            Some("limit-exceeded") => return HostError::LimitExceeded { limit: value },
            Some("invalid-manifest") => return HostError::InvalidManifest { field: text("field"), reason: text("reason") },
            Some("invalid-input") => return HostError::InvalidInput { field: text("field"), reason: text("reason") },
            Some("trap") => return HostError::Trap { reason: value },
            Some("cancelled") => return HostError::Cancelled,
            Some("unsupported") => return HostError::Unsupported { reason: value },
            _ => {}
        }
    }
    let message = error
        .as_string()
        .or_else(|| js_sys::Reflect::get(&error, &JsValue::from_str("message")).ok().and_then(|value| value.as_string()))
        .unwrap_or_else(|| format!("{error:?}"));
    if let Some(capability) = message.strip_prefix("unsupported component import: ") {
        HostError::UnsupportedCapability { capability: capability.into(), reason: message }
    } else if let Some(reason) = message.strip_prefix("plugin runtime unreachable: ") {
        // Shown as it is: nothing is wrong with the plugin.
        HostError::UnsupportedCapability { capability: "plugin-runtime".into(), reason: reason.into() }
    } else {
        HostError::Trap { reason: message }
    }
}
fn validate_options(options: RuntimeOptions) -> Result<()> {
    if !(64 * 1024..=64 * 1024 * 1024).contains(&options.stack_bytes) {
        return Err(HostError::InvalidInput { field: "stack_bytes".into(), reason: "requires 64 KiB through 64 MiB".into() });
    }
    Ok(())
}
fn memory(manifest: &Manifest) -> Result<u32> {
    let runtime =
        manifest.runtime.as_ref().ok_or_else(|| HostError::InvalidManifest { field: "runtime".into(), reason: "missing runtime".into() })?;
    // The app has already expanded `sketch.*` to its commands, which may pass the 128 a manifest may write.
    runtime.validate_expanded_commands(&runtime.commands)?;
    craft_plugin::check_capabilities(&manifest.capabilities, "the host")?;
    let ui = manifest.capabilities.iter().any(|value| value.split_once('@').is_some_and(|(name, _)| name == "ui"));
    if ui != runtime.ui.is_some() {
        return Err(HostError::InvalidManifest { field: "runtime.ui".into(), reason: "ui capability and declarations must both be present".into() });
    }
    u32::try_from(runtime.limits.memory_mib.saturating_mul(16)).map_err(trap)
}
/// Before code runs, every command it may ask for must be one this host has.
fn check_commands<H: PluginHost>(host: &H, manifest: &Manifest) -> Result<()> {
    let runtime = manifest.runtime.as_ref().ok_or_else(|| trap("missing runtime"))?;
    runtime.validate_expanded_commands(&host.command_catalog().into_iter().map(|command| command.name).collect())
}
fn validate(manifest: &Manifest, bytes: &[u8]) -> Result<u32> {
    let pages = memory(manifest)?;
    let runtime = manifest.runtime.as_ref().ok_or_else(|| trap("missing runtime"))?;
    if bytes.len() > runtime.max_component_bytes() {
        return Err(HostError::LimitExceeded { limit: "component size".into() });
    }
    if !bytes.starts_with(b"\0asm\x0d\0\x01\0") {
        return Err(trap("expected a WebAssembly component"));
    }
    Ok(pages)
}
/// The transpiler drops versions from its import list and takes exports it has no caller for, so a
/// component for another API version, or a live screen that calls no import, would otherwise prepare.
fn check_interfaces(bytes: &[u8]) -> Result<()> {
    let check = |name: &str| {
        let Some(interface) = name.strip_prefix("craft:plugin/") else { return Ok(()) };
        let (interface, version) = interface.split_once('@').unwrap_or((interface, ""));
        if interface == "screen-provider" || !matches!(version, "0.1.0" | "0.2.0") {
            let reason = "the browser host does not provide this interface".into();
            return Err(HostError::UnsupportedCapability { capability: name.into(), reason });
        }
        Ok(())
    };
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        match payload.map_err(trap)? {
            wasmparser::Payload::ComponentImportSection(imports) => {
                for import in imports {
                    check(import.map_err(trap)?.name.name)?;
                }
            }
            wasmparser::Payload::ComponentExportSection(exports) => {
                for export in exports {
                    check(export.map_err(trap)?.name.name)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}
/// Compile every core module asynchronously, including large modules Chrome cannot compile
/// synchronously on the main thread. No guest code is run during this operation.
pub async fn precompile_async(manifest: &Manifest, bytes: &[u8], _options: RuntimeOptions) -> Result<bool> {
    validate_options(_options)?;
    #[cfg(all(test, craft_plugin_browser_test_assets))]
    configure_test_assets();
    let pages = validate(manifest, bytes)?;
    check_interfaces(bytes)?;
    let mut meter = |bytes: Vec<u8>| -> std::result::Result<Vec<u8>, JsValue> { fuel::instrument(&bytes).map_err(|error| JsValue::from_str(&error)) };
    let meter = wasm_bindgen::closure::ScopedClosure::borrow_mut_aborting(&mut meter);
    let cached = prepare(bytes, pages, pages.min(BACKGROUND_PAGES), meter.as_ref().unchecked_ref())
        .await
        .map_err(browser_error)?
        .as_bool()
        .ok_or_else(|| trap("invalid preparation response"))?;
    check_imports(bytes, pages, &serde_json::to_string(&manifest.granted_capabilities()).map_err(trap)?).map_err(browser_error)?;
    Ok(cached)
}
pub fn check_component(manifest: &Manifest, bytes: &[u8]) -> Result<()> {
    let pages = validate(manifest, bytes)?;
    if ready(bytes, pages) {
        check_imports(bytes, pages, &serde_json::to_string(&manifest.granted_capabilities()).map_err(trap)?).map_err(browser_error)
    } else {
        Err(trap("prepare this component with precompile_async before synchronous execution"))
    }
}
pub fn precompile(manifest: &Manifest, bytes: &[u8], _options: RuntimeOptions) -> Result<bool> {
    validate_options(_options)?;
    check_component(manifest, bytes)?;
    Ok(true)
}
#[allow(clippy::too_many_arguments)]
fn call<H: PluginHost + 'static>(
    state: &mut state::State<H>,
    bytes: &[u8],
    pages: u32,
    kind: &str,
    entry: &str,
    params: &Value,
    event: &str,
    runtime: &craft_plugin::RuntimeManifest,
) -> Result<Value> {
    let mut callback = |operation: String, args: String| -> String {
        let dispatched = if operation == "$describe" {
            serde_json::from_str(&args).map_err(trap).and_then(|value| ui::declarations(value, runtime)).and_then(|panels| {
                state.set_panels(panels)?;
                state.enable_authority();
                Ok(Value::Null)
            })
        } else {
            state.dispatch(&operation, &args)
        };
        let reply = match dispatched {
            Ok(value) => serde_json::json!({"ok": true, "value": value}),
            Err(error) if operation == state::POINT_AT => {
                serde_json::json!({"ok": false, "error": {"tag": "refused", "val": error.to_string()}})
            }
            Err(error) => serde_json::json!({"ok": false, "error": wit_error(error)}),
        };
        reply.to_string()
    };
    let callback = wasm_bindgen::closure::ScopedClosure::borrow_mut_aborting(&mut callback);
    let result =
        invoke(bytes, pages, runtime.limits.fuel, callback.as_ref().unchecked_ref(), kind, entry, &params.to_string(), event).map_err(|error| {
            if js_sys::Reflect::get(&error, &JsValue::from_str("craftFuelExhausted")).ok().and_then(|value| value.as_bool()) == Some(true) {
                HostError::Exhausted { limit: "fuel".into(), allowed: runtime.limits.fuel }
            } else {
                browser_error(error)
            }
        })?;
    if result.len() > craft_plugin::MAX_JSON_BYTES {
        return Err(HostError::LimitExceeded { limit: "result JSON size".into() });
    }
    serde_json::from_str(&result).map_err(trap)
}
pub fn run<H: PluginHost + 'static>(
    host: H,
    manifest: &Manifest,
    bytes: &[u8],
    entry: &str,
    params: &Value,
    event: Option<&craft_plugin::ui::UiEvent>,
    _options: RuntimeOptions,
) -> (H, Result<Value>) {
    if let Err(error) = validate_options(_options) {
        return (host, Err(error));
    }
    if let Err(error) = check_commands(&host, manifest).and_then(|()| check_component(manifest, bytes)) {
        return (host, Err(error));
    }
    if params.to_string().len() > craft_plugin::MAX_JSON_BYTES {
        return (host, Err(HostError::LimitExceeded { limit: "parameter JSON size".into() }));
    }
    if let Some(event) = event {
        if let Err(error) = event.validate() {
            return (host, Err(error));
        }
    }
    let effect = match manifest.runtime.as_ref().and_then(|r| r.entries.iter().find(|candidate| candidate.name == entry)) {
        Some(entry) => entry.effect,
        None => return (host, Err(HostError::InvalidInput { field: "entry".into(), reason: "unknown entry".into() })),
    };
    let pages = match memory(manifest) {
        Ok(pages) => pages,
        Err(error) => return (host, Err(error)),
    };
    let runtime = match &manifest.runtime {
        Some(runtime) => runtime,
        None => return (host, Err(trap("missing runtime"))),
    };
    if let Some(action) = event {
        let panels = match runtime.ui.clone().map(|panels| ui::live(&host, panels, runtime)).transpose() {
            Ok(panels) => panels,
            Err(error) => return (host, Err(error)),
        };
        let declared = panels.as_ref().and_then(|panels| panels.panel(&action.panel).map(|panel| (panels, panel))).is_some_and(|(panels, panel)| {
            panel.layout.nodes.iter().enumerate().any(|(node, _)| {
                u32::try_from(node)
                    .ok()
                    .and_then(|node| panels.action_command("panel", node, action).ok())
                    .is_some_and(|command| command == format!("panel.{entry}"))
            })
        });
        if !declared {
            return (
                host,
                Err(HostError::InvalidInput { field: "ui.event".into(), reason: "event does not name this entry's declared panel action".into() }),
            );
        }
    }
    let mut state = state::State::new(host, manifest, runtime, effect, runtime.ui.is_some());
    if runtime.entries.iter().any(|candidate| candidate.name == entry && candidate.job) {
        state.set_job_limits(_options.job_deadline_ms);
    }
    if let Err(error) = state.begin() {
        return state.finish(Err(error), false);
    }
    let result = (|| {
        let event = event.map(ui::event).transpose()?.map(|value| value.to_string()).unwrap_or_default();
        call(&mut state, bytes, pages, "run", entry, params, &event, runtime)
    })();
    state.finish(result, true)
}
pub fn describe_ui<H: PluginHost + 'static>(host: H, manifest: &Manifest, bytes: &[u8]) -> (H, Result<craft_plugin::ui::Declarations>) {
    if let Err(error) = check_commands(&host, manifest).and_then(|()| check_component(manifest, bytes)) {
        return (host, Err(error));
    }
    let pages = match memory(manifest) {
        Ok(pages) => pages,
        Err(error) => return (host, Err(error)),
    };
    let runtime = match &manifest.runtime {
        Some(runtime) => runtime,
        None => return (host, Err(trap("missing runtime"))),
    };
    let mut state = state::State::new(host, manifest, runtime, Effect::Read, true);
    let result = call(&mut state, bytes, pages, "describe", "", &Value::Null, "", runtime);
    let (host, result) = state.finish(result, false);
    let result = result.and_then(|value| ui::declarations(value, manifest.runtime.as_ref().ok_or_else(|| trap("missing runtime"))?));
    (host, result)
}

#[cfg(test)]
mod tests;

fn wit_error(error: HostError) -> Value {
    use serde_json::json;
    let (tag, val) = match error {
        HostError::PermissionDenied { permission } => ("permission-denied", json!(permission)),
        HostError::CommandFailed { command, reason } => ("command-failed", json!({"command":command,"reason":reason})),
        HostError::LimitExceeded { limit } => ("limit-exceeded", json!(limit)),
        HostError::InvalidManifest { field, reason } => ("invalid-manifest", json!({"field":field,"reason":reason})),
        HostError::InvalidInput { field, reason } => ("invalid-input", json!({"field":field,"reason":reason})),
        HostError::UnsupportedCapability { reason, .. } => ("invalid-manifest", json!({"field":"capabilities","reason":reason})),
        HostError::Trap { reason } => ("trap", json!(reason)),
        HostError::Cancelled => return json!({"tag":"cancelled"}),
        HostError::Unsupported { reason } => ("unsupported", json!(reason)),
        error @ HostError::InteractiveRequired { .. } => ("unsupported", json!(error.to_string())),
        error @ (HostError::OverCeiling { .. } | HostError::Exhausted { .. }) => ("limit-exceeded", json!(error.to_string())),
        error @ HostError::StaleRevision { .. } => ("command-failed", json!({"command":"plugin.run","reason":error.to_string()})),
        error @ HostError::UserStorageConflict { .. } => ("command-failed", json!({"command":"user-storage.commit","reason":error.to_string()})),
    };
    json!({"tag":tag,"val":val})
}

#[cfg(all(test, craft_plugin_browser_test_assets))]
include!(concat!(env!("OUT_DIR"), "/browser_test_assets.rs"));
