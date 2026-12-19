//! Older cross-component profile constructors capture their consumer frame at load time,
//! preserving the saved shape when a joint subsequently moves that component (#12040).
//! Existing captures are retained. The last release warns about the newer format and keeps
//! fields it cannot read when saving.

use std::collections::HashMap;

use serde_json::Value;

pub fn step(v: &mut Value) -> crate::Result<()> {
    let mut doc = crate::Document::new("profile frames");
    if let Some(occurrences) = v.get("occurrences") {
        doc.occurrences = serde_json::from_value(occurrences.clone()).map_err(|e| crate::DocError::Invalid(e.to_string()))?;
    }
    let Some(features) = v.get_mut("features").and_then(Value::as_array_mut) else { return Ok(()) };
    let owners: HashMap<u64, u64> = features
        .iter()
        .filter_map(|f| Some((f.get("id")?.as_u64()?, f.get("component").and_then(Value::as_u64).unwrap_or(0))))
        .collect();
    for feature in features {
        if feature.get("profile_frame").is_some_and(|frame| !frame.is_null()) {
            continue;
        }
        if !matches!(feature.get("type").and_then(Value::as_str), Some("extrude" | "revolve" | "surface_extrude" | "surface_revolve")) {
            continue;
        }
        let Some(owner) = feature.get("sketch").and_then(Value::as_u64).and_then(|id| owners.get(&id)).copied() else { continue };
        let consumer = feature.get("component").and_then(Value::as_u64).unwrap_or(0);
        let ancestor = doc.common_ancestor(consumer, owner);
        if owner == consumer || consumer == ancestor {
            continue;
        }
        let frame = doc.component_transform_in(consumer, ancestor);
        if !crate::is_placement(&frame) {
            return Err(crate::DocError::Invalid("profile component placement is invalid; repair its placement".into()));
        }
        if let Some(object) = feature.as_object_mut() {
            object.insert("profile_frame".into(), serde_json::to_value(frame).map_err(|e| crate::DocError::Invalid(e.to_string()))?);
        }
    }
    Ok(())
}
