//! Values a plugin's commands set and its overlay shaders read (`shaders@0.3`, RFC 0015
//! amendment 6): up to sixteen named numbers per plugin, declared in the manifest, all 0 at the
//! start of a session. A value entry (`"kind": "value"`) changes one without any plugin code, and
//! the host command `shaders.set-value` changes one from anywhere.
//!
//! The values are view state: never part of a design, never in undo, never given to plugin code.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Effect, Entry, EntryKind, ExportOutput, HostError, Result, UiSlot, invalid, plain, valid_id};

/// The most values one plugin declares.
pub const MAX_VALUES: usize = 16;
/// A value is kept within plus or minus this.
pub const VALUE_LIMIT: f32 = 1_000_000.0;
/// The most value entries one plugin declares.
pub const MAX_VALUE_ENTRIES: usize = 32;

/// One value a plugin declares: the shader reads it as `sc_value(i)`, `i` being its place in the
/// manifest's list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShaderValue {
    pub id: String,
}

/// The only kind of entry that needs no runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ValueKind {
    Value,
}

/// What a value entry does to its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ValueOp {
    /// Puts `by` in the value.
    Set,
    /// Adds `by` to the value.
    Add,
    /// Puts the app's clock (what `sc.time` reads) in the value.
    Time,
}

/// A command that sets one of the plugin's values. It runs no plugin code and needs no grant.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValueEntry {
    /// The command's name: `<plugin id>.<name>`. Distinct from every runtime entry's.
    pub name: String,
    pub kind: ValueKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The id of one of the plugin's declared values.
    pub value: String,
    pub op: ValueOp,
    /// Needed by `set` and `add`, refused for `time`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<f32>,
    /// Only for the icon and a description: a value entry takes no inputs.
    #[serde(default = "no_inputs")]
    pub input_schema: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<UiSlot>,
}

fn no_inputs() -> Value {
    json!({"type": "object", "properties": {}})
}

impl ValueEntry {
    /// The entry as every other command entry is listed (menus, ribbon, tools): a read command.
    pub fn to_entry(&self) -> Entry {
        Entry {
            name: self.name.clone(),
            title: None,
            description: None,
            kind: EntryKind::Command,
            extensions: Vec::new(),
            label: self.label.trim().to_string(),
            needs_plugin_data: false,
            file_first: false,
            output: ExportOutput::File,
            effect: Effect::Read,
            input_schema: self.input_schema.clone(),
            input_property_order: BTreeMap::new(),
            dialog_hook: false,
            slots: self.slots.clone(),
            job: false,
            model_group: None,
            host_ui: None,
        }
    }
}

/// Checks a manifest's `values` and value `entries`; `runtime_names` are the runtime's entry names.
pub fn validate<'a>(values: &[ShaderValue], entries: &[ValueEntry], runtime_names: impl Iterator<Item = &'a str>) -> Result<()> {
    if values.len() > MAX_VALUES {
        return Err(invalid("values", format!("at most {MAX_VALUES} values")));
    }
    let mut ids = BTreeSet::new();
    for value in values {
        if !valid_id(&value.id) || !ids.insert(value.id.as_str()) {
            return Err(invalid("values", "each value needs a distinct lowercase id: letters, digits, and dashes"));
        }
    }
    let mut names: BTreeSet<&str> = runtime_names.collect();
    let runtime = names.len();
    if runtime + entries.len() > 32 {
        return Err(invalid("entries", "a plugin has at most 32 entries, runtime, and value entries together"));
    }
    if entries.len() > MAX_VALUE_ENTRIES {
        return Err(invalid("entries", format!("at most {MAX_VALUE_ENTRIES} value entries")));
    }
    for entry in entries {
        let field = format!("entries.{}", entry.name);
        if !valid_id(&entry.name) || !names.insert(entry.name.as_str()) {
            return Err(invalid("entries", "each entry needs a distinct name: 1 to 64 lowercase letters, digits, and dashes"));
        }
        if !entry.label.is_empty() && !plain(entry.label.trim(), 80) {
            return Err(invalid(format!("{field}.label"), "a label is 1..80 printable characters"));
        }
        if !ids.contains(entry.value.as_str()) {
            return Err(invalid(format!("{field}.value"), format!("names `{}`, which is not one of the plugin's declared values", entry.value)));
        }
        match (entry.op, entry.by) {
            (ValueOp::Time, Some(_)) => {
                return Err(invalid(format!("{field}.by"), "a time entry takes no `by`: it puts the app's clock in the value"));
            }
            (ValueOp::Set | ValueOp::Add, None) => return Err(invalid(format!("{field}.by"), "a set or add entry needs `by`")),
            (ValueOp::Set | ValueOp::Add, Some(by)) if !by.is_finite() || by.abs() > VALUE_LIMIT => {
                return Err(invalid(format!("{field}.by"), "must be a finite number within plus or minus a million"));
            }
            _ => {}
        }
        let schema = entry.input_schema.as_object();
        let no_properties = schema.is_some_and(|s| s.get("properties").is_none_or(|p| p.as_object().is_some_and(|p| p.is_empty())));
        let no_required = schema.is_some_and(|s| s.get("required").is_none_or(|r| r.as_array().is_some_and(|r| r.is_empty())));
        if schema.and_then(|s| s.get("type")).and_then(Value::as_str) != Some("object") || !no_properties || !no_required {
            return Err(invalid(format!("{field}.input_schema"), "a value entry takes no inputs: an object schema without properties"));
        }
        if entry.slots.len() > 16
            || entry.slots.iter().any(|slot| match slot {
                UiSlot::Menu { name, label } | UiSlot::Ribbon { name, label, .. } => {
                    !plain(name, 80) || label.as_ref().is_some_and(|l| !plain(l, 80))
                }
            })
        {
            return Err(invalid(format!("{field}.slots"), "requires at most 16 named menu or ribbon slots"));
        }
    }
    Ok(())
}

/// Keeps a finite number within plus or minus [`VALUE_LIMIT`]; refuses the rest.
pub fn keep(value: f64) -> Result<f32> {
    if !value.is_finite() {
        return Err(HostError::InvalidInput { field: "value".into(), reason: "must be a finite number".into() });
    }
    Ok(value.clamp(-f64::from(VALUE_LIMIT), f64::from(VALUE_LIMIT)) as f32)
}

#[derive(Default)]
struct Inner {
    values: BTreeMap<String, [f32; MAX_VALUES]>,
    clock: f32,
}

/// The values of every plugin in one session, and the app's clock. A copy shares the same values,
/// so a command run on a copy of the session still changes what the window draws; a new session
/// starts with all of them 0. Never saved, never in undo.
#[derive(Clone, Default)]
pub struct ValueStore(Arc<Mutex<Inner>>);

impl std::fmt::Debug for ValueStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ValueStore").finish_non_exhaustive()
    }
}

/// The store is view state, not part of what makes two sessions the same.
impl PartialEq for ValueStore {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl ValueStore {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The plugin's values, 0 for any it never set.
    pub fn get(&self, plugin: &str) -> [f32; MAX_VALUES] {
        self.inner().values.get(plugin).copied().unwrap_or_default()
    }

    /// Puts `value` in the plugin's `index`-th value; returns what is kept. A non-finite number
    /// is refused and changes nothing.
    pub fn set(&self, plugin: &str, index: usize, value: f64) -> Result<f32> {
        let kept = keep(value)?;
        self.write(plugin, index, |_| kept)
    }

    /// Adds `by` to the value, clamped; returns what is kept.
    pub fn add(&self, plugin: &str, index: usize, by: f64) -> Result<f32> {
        let by = keep(by)?;
        self.write(plugin, index, |now| (now + by).clamp(-VALUE_LIMIT, VALUE_LIMIT))
    }

    /// Puts the app's clock in the value; returns what is kept.
    pub fn stamp(&self, plugin: &str, index: usize) -> Result<f32> {
        let clock = self.inner().clock;
        self.write(plugin, index, |_| clock.clamp(0.0, VALUE_LIMIT))
    }

    fn write(&self, plugin: &str, index: usize, change: impl FnOnce(f32) -> f32) -> Result<f32> {
        if index >= MAX_VALUES {
            return Err(HostError::InvalidInput { field: "value".into(), reason: format!("at most {MAX_VALUES} values") });
        }
        let mut inner = self.inner();
        let slot = &mut inner.values.entry(plugin.to_string()).or_default()[index];
        *slot = change(*slot);
        Ok(*slot)
    }

    /// The app's clock in seconds, as `sc.time` counts: the window sets it each frame; a run with
    /// no window has 0.
    pub fn set_clock(&self, seconds: f32) {
        self.inner().clock = if seconds.is_finite() { seconds } else { 0.0 };
    }

    /// Takes back all of a plugin's values to 0 (it was turned off or removed).
    pub fn clear(&self, plugin: &str) {
        self.inner().values.remove(plugin);
    }

    /// Whether any value of the plugin is not 0.
    pub fn any(&self, plugin: &str) -> bool {
        self.get(plugin).iter().any(|v| *v != 0.0)
    }
}
