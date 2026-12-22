//! Authority and transaction state for one browser invocation.
use craft_plugin::{CommandSchema, Effect, HostError, MAX_JSON_BYTES, Manifest, PluginHost, Result};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = "export function craftGuestClock() { return performance.now(); }")]
extern "C" {
    #[wasm_bindgen(js_name = craftGuestClock)]
    fn now() -> f64;
}

/// The host call that marks a control. Its WIT error type is its own, not the plugin API's.
pub(super) const POINT_AT: &str = "guidance.point-at";

pub(super) struct State<H> {
    pub(super) host: H,
    effect: Effect,
    runtime: craft_plugin::RuntimeManifest,
    commands: BTreeMap<String, CommandSchema>,
    groups: BTreeSet<String>,
    capabilities: Vec<String>,
    panels: Option<craft_plugin::ui::Declarations>,
    describe_only: bool,
    clock: bool,
    calls: u64,
    max_calls: u64,
    deadline_ms: u64,
    fuel: u64,
    started: f64,
    host_ms: f64,
    log_bytes: usize,
    failed: Option<HostError>,
}

fn invalid(field: &str, reason: impl Into<String>) -> HostError {
    HostError::InvalidInput { field: field.into(), reason: reason.into() }
}
fn denied(permission: impl Into<String>) -> HostError {
    HostError::PermissionDenied { permission: permission.into() }
}
fn text(args: &[Value], index: usize) -> Result<&str> {
    args.get(index).and_then(Value::as_str).ok_or_else(|| invalid("host arguments", "expected a string"))
}
fn json_text(value: &Value) -> Result<String> {
    let text = serde_json::to_string(value).map_err(|error| invalid("JSON", error.to_string()))?;
    if text.len() > MAX_JSON_BYTES {
        return Err(HostError::LimitExceeded { limit: "JSON size (1048576 bytes)".into() });
    }
    Ok(text)
}

impl<H: PluginHost> State<H> {
    pub(super) fn new(host: H, manifest: &Manifest, runtime: &craft_plugin::RuntimeManifest, effect: Effect, describe_only: bool) -> Self {
        let commands = host
            .command_catalog()
            .into_iter()
            .filter(|schema| runtime.commands.contains(&schema.name))
            .map(|schema| (schema.name.clone(), schema))
            .collect();
        let groups = runtime.permissions.command_groups.intersection(&host.granted_command_groups()).cloned().collect();
        Self {
            host,
            runtime: runtime.clone(),
            effect,
            commands,
            groups,
            capabilities: manifest.granted_capabilities(),
            panels: None,
            describe_only,
            clock: runtime.permissions.clock,
            calls: 0,
            max_calls: runtime.limits.host_calls,
            deadline_ms: runtime.limits.deadline_ms,
            fuel: runtime.limits.fuel,
            started: now(),
            host_ms: 0.0,
            log_bytes: 0,
            failed: None,
        }
    }
    /// The plugin is loaded and has described itself: its own time starts now. A browser prepares
    /// a plugin's code on its first run, which alone can take longer than a short limit.
    pub(super) fn enable_authority(&mut self) {
        self.describe_only = false;
        self.started = now();
        self.host_ms = 0.0;
    }
    pub(super) fn set_job_limits(&mut self, deadline_ms: u64) {
        self.deadline_ms = deadline_ms;
        self.max_calls = self.max_calls.max(craft_plugin::MAX_JOB_CALLS as u64);
    }
    pub(super) fn set_panels(&mut self, panels: craft_plugin::ui::Declarations) -> Result<()> {
        self.panels = Some(super::ui::live(&self.host, panels, &self.runtime)?);
        Ok(())
    }
    pub(super) fn begin(&mut self) -> Result<()> {
        self.host.begin_transaction()?;
        self.started = now();
        Ok(())
    }
    fn elapsed(&self) -> f64 {
        (now() - self.started - self.host_ms).max(0.0)
    }
    fn check(&mut self) -> Result<()> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        if self.host.is_cancelled() {
            return Err(HostError::Cancelled);
        }
        if self.elapsed() >= self.deadline_ms as f64 {
            return Err(HostError::Exhausted { limit: "deadline_ms".into(), allowed: self.deadline_ms });
        }
        if self.calls >= self.max_calls {
            return Err(HostError::Exhausted { limit: "host_calls".into(), allowed: self.max_calls });
        }
        self.calls = self.calls.saturating_add(1);
        Ok(())
    }
    fn capability(&self, name: &str) -> Result<()> {
        if self.capabilities.iter().any(|capability| capability == name) { Ok(()) } else { Err(denied(format!("{name} is not requested"))) }
    }
    fn storage(&self, key: Option<&str>, write: Option<&str>) -> Result<()> {
        self.capability("user-storage@0.1")?;
        if self.describe_only {
            return Err(denied("user-storage during describe"));
        }
        if let Some(write) = write.filter(|_| self.effect == Effect::Read) {
            return Err(craft_plugin::read_entry_refusal(write));
        }
        if let Some(key) = key {
            craft_plugin::check_user_storage_key(key)?;
        }
        Ok(())
    }
    fn panel(&self, panel: &str) -> Result<()> {
        if self.describe_only || self.panels.as_ref().and_then(|panels| panels.panel(panel)).is_none() {
            return Err(invalid("ui.panel", "unknown panel or declarations are not loaded"));
        }
        Ok(())
    }
    /// An error is sticky: a caught WIT error still prevents commit. Two are not, as on the desktop:
    /// a refused marker, which the plugin carries on without, and a command's own error, which is an
    /// answer the plugin can act on (#25682).
    pub(super) fn dispatch(&mut self, operation: &str, encoded: &str) -> Result<Value> {
        let entered = now();
        let result = (|| {
            if !matches!(operation, "control.usage" | "control.cancelled") && !(operation == "clock.now" && !self.clock) {
                self.check()?;
            }
            if encoded.len() > MAX_JSON_BYTES.saturating_mul(8) {
                return Err(HostError::LimitExceeded { limit: "host argument JSON (8388608 bytes)".into() });
            }
            let args: Vec<Value> = serde_json::from_str(encoded).map_err(|error| invalid("host arguments", error.to_string()))?;
            self.call(operation, &args)
        })();
        self.host_ms += (now() - entered).max(0.0);
        if let Err(error) = &result {
            let ends_run = matches!(error, HostError::Cancelled | HostError::Exhausted { .. });
            let answer = operation == POINT_AT || matches!((operation, error), ("commands.run" | "command.run", HostError::CommandFailed { .. }));
            if ends_run || !answer {
                self.failed.get_or_insert_with(|| error.clone());
            }
        }
        result
    }
    fn call(&mut self, operation: &str, args: &[Value]) -> Result<Value> {
        match operation {
            "commands.run" | "command.run" => {
                if self.describe_only {
                    return Err(denied("commands during describe"));
                }
                let name = text(args, 0)?;
                let input = text(args, 1)?;
                if input.len() > MAX_JSON_BYTES {
                    return Err(invalid("command JSON", "exceeds 1 MiB"));
                }
                let schema = self.commands.get(name).ok_or_else(|| denied(format!("command {name} is not granted")))?;
                if schema.group.as_ref().is_some_and(|group| !self.groups.contains(group)) {
                    return Err(denied(format!("command {name} needs its command group granted")));
                }
                if self.effect == Effect::Read && schema.effect != Effect::Read {
                    return Err(denied(format!("edit command {name} from read entry")));
                }
                let input = serde_json::from_str(input).map_err(|error| invalid(name, error.to_string()))?;
                let output = self.host.run_command(name, &input)?;
                Ok(Value::String(json_text(&output)?))
            }
            "user-storage.get" => {
                let key = text(args, 0)?;
                self.storage(Some(key), None)?;
                let value = self.host.user_storage_get(key)?;
                let value = value.as_ref().map(json_text).transpose()?;
                if value.as_ref().is_some_and(|text| text.len() > craft_plugin::MAX_USER_STORAGE_BYTES) {
                    return Err(HostError::LimitExceeded { limit: "user-storage total bytes (65536)".into() });
                }
                Ok(value.map(Value::String).unwrap_or(Value::Null))
            }
            "user-storage.set" => {
                let key = text(args, 0)?;
                self.storage(Some(key), Some("user-storage.set"))?;
                let encoded = text(args, 1)?;
                if encoded.len() > MAX_JSON_BYTES {
                    return Err(invalid("user-storage.value", "exceeds 1 MiB"));
                }
                let value = serde_json::from_str(encoded).map_err(|error| invalid("user-storage.value", error.to_string()))?;
                self.host.user_storage_set(key, &value)?;
                Ok(Value::Null)
            }
            "user-storage.remove" => {
                let key = text(args, 0)?;
                self.storage(Some(key), Some("user-storage.remove"))?;
                Ok(Value::Bool(self.host.user_storage_remove(key)?))
            }
            "user-storage.list" => {
                self.storage(None, None)?;
                let keys = self.host.user_storage_list()?;
                if keys.len() > craft_plugin::MAX_USER_STORAGE_KEYS {
                    return Err(HostError::LimitExceeded { limit: "user-storage keys (128)".into() });
                }
                for key in &keys {
                    craft_plugin::check_user_storage_key(key)?;
                }
                Ok(json!(keys))
            }
            "design-state.get-token" => {
                self.capability("design@0.1")?;
                if self.describe_only {
                    return Err(denied("design during describe"));
                }
                Ok(Value::String(json_text(
                    &serde_json::to_value(self.host.design_token()?).map_err(|error| invalid("design token", error.to_string()))?,
                )?))
            }
            "grants.get" => {
                self.capability("host@0.1")?;
                Ok(Value::String(json_text(&self.host.own_grants()?)?))
            }
            "ui.set-controls" => {
                self.capability("ui-controls@0.1")?;
                let panel = text(args, 0)?;
                self.panel(panel)?;
                let tree = super::ui::controls(args.get(1).cloned().unwrap_or(Value::Null))?;
                let mut candidate = self.panels.clone().ok_or_else(|| invalid("ui.panel", "missing declarations"))?;
                candidate.set_controls(panel, tree.clone(), &self.runtime)?;
                self.host.ui_set_controls(panel, &tree, &self.runtime)?;
                self.panels = Some(candidate);
                Ok(Value::Null)
            }
            "ui.set-data" => {
                let panel = text(args, 0)?;
                self.panel(panel)?;
                let updates = args.get(1).and_then(Value::as_array).ok_or_else(|| invalid("ui.data", "expected list"))?;
                let updates: Vec<craft_plugin::ui::Datum> = super::ui::data(Value::Array(updates.clone()))?;
                craft_plugin::ui::PanelData::default().set_data(&updates)?;
                self.host.ui_set_data(panel, &updates)?;
                Ok(Value::Null)
            }
            "ui.clear-data" => {
                let panel = text(args, 0)?;
                self.panel(panel)?;
                self.host.ui_clear_data(panel)?;
                Ok(Value::Null)
            }
            "ui.show-panel" => {
                let panel = text(args, 0)?;
                self.panel(panel)?;
                let visible = args.get(1).and_then(Value::as_bool).ok_or_else(|| invalid("ui.visible", "expected boolean"))?;
                self.host.ui_show_panel(panel, visible)?;
                Ok(Value::Null)
            }
            POINT_AT => {
                self.capability("point-at@0.1")?;
                let panel = text(args, 0)?;
                self.panel(panel)?;
                self.host.ui_point_at(panel, args.get(1).and_then(Value::as_str))?;
                Ok(Value::Null)
            }
            "timer.after" | "timer.every" => {
                self.capability("timer@0.1")?;
                if self.describe_only || self.panels.is_none() {
                    return Err(denied("timers need a running panel plugin"));
                }
                // A 64-bit integer crosses as text.
                let ms = text(args, 0)?.parse::<u64>().map_err(|error| invalid("timer.ms", error.to_string()))?;
                let entry = text(args, 1)?;
                if ms < 250 || !craft_plugin::valid_id(entry) {
                    return Err(invalid("timer", "timers need at least 250 ms and a valid read entry"));
                }
                self.host.schedule_timer(ms, entry, operation == "timer.every")?;
                Ok(Value::Null)
            }
            "log.log" => {
                let level = text(args, 0)?;
                let message = text(args, 1)?;
                self.log_bytes = self.log_bytes.saturating_add(message.len());
                if message.len() > 1024 || self.log_bytes > 65536 {
                    return Err(HostError::LimitExceeded { limit: "log bytes".into() });
                }
                let level = match level {
                    "debug" => craft_plugin::LogLevel::Debug,
                    "info" => craft_plugin::LogLevel::Info,
                    "warn" => craft_plugin::LogLevel::Warn,
                    "error" => craft_plugin::LogLevel::Error,
                    _ => return Err(invalid("log.level", "unknown level")),
                };
                self.host.log_level(level, &message.chars().filter(|c| !c.is_control()).collect::<String>());
                Ok(Value::Null)
            }
            "control.progress" => {
                let fraction = args.first().and_then(Value::as_f64).ok_or_else(|| invalid("progress", "expected fraction"))?;
                let message = text(args, 1)?;
                if !fraction.is_finite() || !(0.0..=1.0).contains(&fraction) || message.len() > 1024 {
                    return Err(invalid("progress", "fraction in 0..1, message at most 1024 bytes"));
                }
                self.host.progress(fraction as f32, &message.chars().filter(|c| !c.is_control()).collect::<String>());
                Ok(Value::Null)
            }
            "control.cancelled" => {
                let cancelled = self.host.is_cancelled();
                if cancelled {
                    self.failed.get_or_insert(HostError::Cancelled);
                }
                Ok(Value::Bool(cancelled))
            }
            "control.usage" => Ok(
                json!({"fuelUsed":"0","fuelLimit":self.fuel.to_string(),"hostCallsUsed":self.calls.to_string(),"hostCallsLimit":self.max_calls.to_string(),"elapsedMs":(self.elapsed() as u64).to_string(),"deadlineMs":self.deadline_ms.to_string()}),
            ),
            "clock.now" => Ok(Value::String(if self.clock { (js_sys::Date::now() / 1000.0) as u64 } else { 0 }.to_string())),
            _ => Err(HostError::UnsupportedCapability {
                capability: operation.into(),
                reason: "browser command, panel, design, and user-storage interfaces only".into(),
            }),
        }
    }
    pub(super) fn finish(mut self, mut result: Result<Value>, transaction: bool) -> (H, Result<Value>) {
        if let Some(error) = self.failed.take() {
            result = Err(error);
        } else if result.is_ok() && self.elapsed() >= self.deadline_ms as f64 {
            result = Err(HostError::Exhausted { limit: "deadline_ms".into(), allowed: self.deadline_ms });
        }
        if transaction {
            result = match result {
                Ok(value) => match self.host.commit_transaction() {
                    Ok(()) => self.host.publish_committed().map(|()| value),
                    Err(error) => {
                        let _ = self.host.rollback_transaction();
                        Err(error)
                    }
                },
                Err(error) => match self.host.rollback_transaction() {
                    Ok(()) => Err(error),
                    Err(rollback) => Err(rollback),
                },
            };
        }
        (self.host, result)
    }
}
