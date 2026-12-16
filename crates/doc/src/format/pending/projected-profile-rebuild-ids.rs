//! Repair complete face-outline picks saved from an evaluation that regenerated link IDs
//! without saving the evaluated sketch. Older files keep the complete saved outline, including
//! its role as a hole; partial picks are unchanged. The last release warns about the newer
//! format and preserves fields it cannot read when saving.
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub fn step(v: &mut Value) -> crate::Result<()> {
    let Some(features) = v.get_mut("features").and_then(Value::as_array_mut) else { return Ok(()) };
    let mut outlines = Vec::new();
    for feature in features.iter() {
        if feature.get("type").and_then(Value::as_str) != Some("sketch") {
            continue;
        }
        let (Some(id), Some(sketch)) = (feature.get("id").and_then(Value::as_u64), feature.get("sketch")) else { continue };
        let Some(curves) = sketch.get("curves").and_then(Value::as_array) else { continue };
        if curves.len() > solidcraft_sketch::MAX_LINK_ENTITIES {
            continue;
        }
        let links: Vec<_> = sketch.get("links").and_then(Value::as_array).into_iter().flatten().collect();
        // With several links the order of regeneration is not recorded. Do not guess it.
        if links.len() != 1 {
            continue;
        }
        let link = links[0];
        if link.get("auto_face").and_then(Value::as_bool) != Some(true)
            || link.get("kind").and_then(Value::as_str) != Some("project")
            || link.pointer("/source/type").and_then(Value::as_str) != Some("face")
            || link.get("lost").and_then(Value::as_bool) == Some(true)
        {
            continue;
        }
        let Some(link_id) = link.get("id").and_then(Value::as_str) else { continue };
        let mut counters = BTreeMap::new();
        for prefix in ["a", "l", "s", "c", "e", "n"] {
            counters.insert(prefix, sketch.get("counters").and_then(|c| c.get(prefix)).and_then(Value::as_u64).unwrap_or(0));
        }
        let mut saved = Vec::new();
        let mut rebuilt = Vec::new();
        for curve in curves.iter().filter(|curve| curve.get("link").and_then(Value::as_str) == Some(link_id)) {
            let prefix = match curve.get("type").and_then(Value::as_str) {
                Some("line") => "l",
                Some("arc") => "a",
                Some("spline") => "s",
                Some("circle") => "c",
                _ => { saved.clear(); break; }
            };
            let Some(name) = curve.get("id").and_then(Value::as_str) else { saved.clear(); break };
            let Some(counter) = counters.get_mut(prefix) else { saved.clear(); break };
            let Some(next) = counter.checked_add(1) else { saved.clear(); break };
            *counter = next;
            saved.push(Value::String(name.into()));
            rebuilt.push(Value::String(format!("{prefix}{next}")));
        }
        if saved.is_empty() {
            continue;
        }
        let existing: BTreeSet<_> = curves.iter().filter_map(|curve| curve.get("id").and_then(Value::as_str)).collect();
        if rebuilt.iter().filter_map(Value::as_str).any(|name| existing.contains(name)) {
            continue;
        }
        saved.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
        rebuilt.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
        outlines.push((id, saved, rebuilt));
    }
    for feature in features {
        if feature.get("type").and_then(Value::as_str) != Some("extrude") {
            continue;
        }
        let Some(sketch) = feature.get("sketch").and_then(Value::as_u64) else { continue };
        let Some(selection) = feature.get_mut("profiles") else { continue };
        if selection.get("type").and_then(Value::as_str) != Some("whole_boundaries") {
            continue;
        }
        for profile in selection.get_mut("profiles").and_then(Value::as_array_mut).into_iter().flatten() {
            for (id, saved, rebuilt) in &outlines {
                if *id != sketch { continue; }
                if profile.get("outer").and_then(Value::as_array) == Some(rebuilt) {
                    profile["outer"] = Value::Array(saved.clone());
                }
                for hole in profile.get_mut("holes").and_then(Value::as_array_mut).into_iter().flatten() {
                    if hole.as_array() == Some(rebuilt) {
                        *hole = Value::Array(saved.clone());
                    }
                }
            }
        }
    }
    Ok(())
}
