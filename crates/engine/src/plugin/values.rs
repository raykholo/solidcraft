//! The values a plugin's commands set for its overlay shaders (`shaders@0.3`): a value entry runs
//! with no plugin code, and `shaders.set-value` sets one from anywhere. Both only change what the
//! session's [`craft_plugin::shader::values::ValueStore`] holds: view state, never the design.
use super::*;
use craft_plugin::shader::values::ValueOp;

const SET_VALUE: &str = "shaders.set-value";

/// The installed plugin `plugin`'s manifest, read with the app's authority.
fn declared(session: &Session, plugin: &str) -> Option<Manifest> {
    let folder = match session.plugin_state.packages.get(plugin) {
        Some(folder) => folder.clone(),
        None => import::package_folders(session).remove(plugin)?,
    };
    with_installed(session, &folder, || import::read_manifest(&folder)).ok()
}

/// Whether `plugin` declares a value entry named `name`.
pub(super) fn is_value_entry(session: &Session, plugin: &str, name: &str) -> bool {
    declared(session, plugin).is_some_and(|manifest| manifest.value_entry(name).is_some())
}

/// Runs the value entry `<plugin>.<entry>`, when `id` names one: it needs no grant, runs no plugin
/// code and changes no design. `None`: `id` is not a value entry.
pub fn run_value_entry(session: &Session, id: &str) -> Result<Option<Value>> {
    let Some((plugin, name)) = id.split_once('.') else { return Ok(None) };
    if !valid_id(plugin) || !valid_id(name) {
        return Ok(None);
    }
    // A command of the app is never shadowed, and an unregistered id costs a folder scan only when
    // no command has it.
    if !session.plugin_state.packages.contains_key(plugin) && crate::find_command(id).is_some() {
        return Ok(None);
    }
    let Some(manifest) = declared(session, plugin) else { return Ok(None) };
    let Some(entry) = manifest.value_entry(name) else { return Ok(None) };
    if crate::find_command(id).is_some() {
        return Ok(None);
    }
    if session.disabled_plugins.contains(plugin) {
        return Err(crate::params::bad(id, "the plugin is turned off"));
    }
    let Some(index) = manifest.value_index(&entry.value) else {
        return Err(crate::params::bad(id, format!("the plugin declares no value `{}`", entry.value)));
    };
    let store = &session.plugin_state.shader_values;
    let by = f64::from(entry.by.unwrap_or(0.0));
    let kept = match entry.op {
        ValueOp::Set => store.set(plugin, index, by)?,
        ValueOp::Add => store.add(plugin, index, by)?,
        ValueOp::Time => store.stamp(plugin, index)?,
    };
    Ok(Some(json!({"plugin": plugin, "value": entry.value, "result": kept})))
}

/// `shaders.set-value`: puts `value` in the plugin's declared value `id`; returns what is kept.
pub fn set_value(session: &Session, plugin: &str, id: &str, value: f64) -> Result<f32> {
    if !valid_id(plugin) || !valid_id(id) {
        return Err(crate::params::bad(SET_VALUE, "`plugin` and `id` are lowercase letters, digits, and dashes"));
    }
    // A plugin's own code reaches only its own values.
    if let Some(caller) = &session.plugin_state.ui_caller
        && caller != plugin
    {
        return Err(HostError::PermissionDenied { permission: format!("shaders.set-value: `{caller}` sets only its own values") }.into());
    }
    let manifest = declared(session, plugin).ok_or_else(|| crate::params::bad(SET_VALUE, format!("no installed plugin `{plugin}`")))?;
    if session.disabled_plugins.contains(plugin) {
        return Err(crate::params::bad(SET_VALUE, format!("`{plugin}` is turned off")));
    }
    let index = manifest.value_index(id).ok_or_else(|| crate::params::bad(SET_VALUE, format!("`{plugin}` declares no value `{id}`")))?;
    Ok(session.plugin_state.shader_values.set(plugin, index, value)?)
}
