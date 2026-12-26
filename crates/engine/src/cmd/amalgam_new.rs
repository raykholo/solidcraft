//! New bodies use Insert Design's linked definitions and component-pattern placement helpers.
//! The definition is frozen with the boolean tool. Only ownership and poses are reconciled.
use std::collections::{BTreeMap, BTreeSet};

use solidcraft_doc::amalgam::{AmalgamNewLink, AmalgamTool, Role, seed_motion};
use solidcraft_doc::{DesignLink, Document, FeatureKind, ModelState, OccurrenceBatch};

use crate::params::bad;
use crate::{Result, Session};
use serde_json::Value;

fn same_tool(a: &AmalgamTool, b: &AmalgamTool) -> bool {
    a.source.path == b.source.path
        && a.source.configuration == b.source.configuration
        && a.source.configuration_identity == b.source.configuration_identity
        && a.source.parameters == b.source.parameters
        && a.tag == b.tag
}

/// A second placement of a definition uses its existing snapshot, even if the file changed.
pub(super) fn frozen_tool(s: &Session, tool: AmalgamTool) -> AmalgamTool {
    match s.doc.amalgam_new.values().find(|link| same_tool(&link.tool, &tool)) {
        Some(link) => (*link.tool).clone(),
        None => s
            .doc
            .features
            .iter()
            .find_map(|feature| {
                let FeatureKind::Amalgamate { tool: previous, .. } = &feature.kind else { return None };
                if previous.has(Role::New) && same_tool(previous, &tool) { Some((**previous).clone()) } else { None }
            })
            .unwrap_or(tool),
    }
}

fn new_records(tool: &AmalgamTool) -> solidcraft_kernel::SharedRecords {
    let bodies = tool.records.bodies.iter().zip(&tool.roles).filter(|(_, role)| **role == Role::New).map(|(body, _)| body.clone()).collect();
    let mut records = solidcraft_kernel::ImportRecords::new(bodies, Vec::new(), Vec::new(), "SolidCraft".into());
    records.native = true;
    records.into()
}

/// Place definitions through the same batch and removal helpers as component patterns. Keep
/// survivors by seed key, including their ids, names, appearance and visibility paths.
pub(crate) fn reconcile(doc: &mut Document, st: &ModelState) -> solidcraft_doc::Result<()> {
    doc.amalgam_new.retain(|component, _| doc.links.contains_key(component) && doc.components.iter().any(|c| c.id == *component));
    let marker = doc.marker.unwrap_or(doc.features.len());
    let plans: Vec<_> = doc
        .features
        .iter()
        .enumerate()
        .filter_map(|(index, f)| {
            let FeatureKind::Amalgamate { tool, seeds, turns, flip, .. } = &f.kind else { return None };
            if index >= marker || f.suppressed || !tool.new || !tool.has(Role::New) {
                return None;
            }
            Some((f.id, f.component, tool.clone(), seeds.clone(), *turns, *flip))
        })
        .collect();
    // The caller reconciles a document copy. A failed seed keeps the live document, just as
    // a failed component pattern does.
    let mut wanted: BTreeMap<u64, BTreeMap<u64, BTreeMap<String, solidcraft_doc::Mat>>> = BTreeMap::new();
    for (owner, parent, tool, seeds, turns, flip) in plans {
        let poses = seeds
            .iter()
            .map(|seed| Ok((seed.key()?, seed_motion(doc, st, seed, parent, turns, flip)?)))
            .collect::<solidcraft_doc::Result<BTreeMap<_, _>>>()?;
        let component = match doc.amalgam_new.iter().find(|(id, link)| doc.links.contains_key(*id) && same_tool(&link.tool, &tool)).map(|(id, _)| *id)
        {
            Some(id) => {
                if let Some(link) = doc.amalgam_new.get(&id)
                    && (link.tool.records != tool.records || link.tool.roles != tool.roles || link.tool.faces != tool.faces)
                {
                    return Err(solidcraft_doc::DocError::Invalid(
                        "this tool selection already has a frozen New definition; replacing only its Remove/Add snapshot would split the Amalgamate"
                            .into(),
                    ));
                }
                id
            }
            None => {
                let component = doc.add_component_unplaced(Some(&tool.tag), 0)?;
                let records = new_records(&tool);
                let body_names = records.bodies.iter().map(|body| body.name.clone()).collect();
                let kind = FeatureKind::Import {
                    file: tool.source.path.clone(),
                    step: "".into(),
                    components: Vec::new(),
                    skip: Vec::new(),
                    records: Some(records),
                    body_index: None,
                };
                let feature = doc.add_feature_in(kind, Some(&tool.tag), component)?;
                let faces = tool.faces.iter().zip(&tool.roles).filter(|(_, role)| **role == Role::New).map(|(faces, _)| faces.clone()).collect();
                if let Some(f) = doc.feature_mut(feature) {
                    f.body_names = body_names;
                    f.link_faces = faces;
                }
                // Definition precedes its first owner, including when the history marker moves.
                if let Some(at) = doc.features.iter().position(|f| f.id == feature) {
                    let f = doc.features.remove(at);
                    let before = doc.features.iter().position(|f| f.id == owner).unwrap_or(doc.features.len());
                    doc.features.insert(before, f);
                }
                doc.links.insert(
                    component,
                    DesignLink {
                        path: tool.source.path.clone(),
                        feature,
                        configuration: tool.source.configuration,
                        configuration_identity: tool.source.configuration_identity,
                        parameters: tool.source.parameters.clone(),
                        source_names: tool
                            .records
                            .bodies
                            .iter()
                            .zip(&tool.roles)
                            .filter(|(_, role)| **role == Role::New)
                            .map(|(body, _)| body.name.clone())
                            .collect(),
                        file_sha256: tool.source.file_sha256.clone(),
                        ..Default::default()
                    },
                );
                doc.amalgam_new.insert(component, AmalgamNewLink { tool, occurrences: BTreeMap::new() });
                component
            }
        };
        wanted.entry(component).or_default().insert(owner, poses);
    }
    let definitions: Vec<_> = doc.amalgam_new.keys().copied().collect();
    for component in definitions {
        let previous = doc.amalgam_new.get(&component).map(|link| link.occurrences.clone()).unwrap_or_default();
        let mut leftover: BTreeSet<u64> = previous.values().flat_map(|seeds| seeds.values().copied()).collect();
        let mut made = BTreeMap::new();
        let mut batch = None;
        for (owner, poses) in wanted.remove(&component).unwrap_or_default() {
            let parent = doc.feature(owner).map_or(0, |f| f.component);
            let mut placed = BTreeMap::new();
            for (key, transform) in poses {
                let kept = previous.get(&owner).and_then(|seeds| seeds.get(&key)).copied();
                let id = if let Some(o) = kept.and_then(|id| doc.occurrences.iter_mut().find(|o| o.id == id && o.component == component)) {
                    o.parent = parent;
                    o.transform = transform;
                    // Updating a kept occurrence invalidates the batch's placement tree.
                    batch = None;
                    o.id
                } else {
                    batch.get_or_insert_with(|| OccurrenceBatch::new(doc)).add(doc, component, parent, transform)?
                };
                leftover.remove(&id);
                placed.insert(key, id);
            }
            made.insert(owner, placed);
        }
        if !leftover.is_empty() {
            doc.remove_occurrences(&leftover);
        }
        let inactive = made.is_empty();
        if let Some(link) = doc.amalgam_new.get_mut(&component) {
            link.occurrences = made;
        }
        if let Some(feature) = doc.links.get(&component).map(|link| link.feature)
            && let Some(f) = doc.feature_mut(feature)
        {
            f.suppressed = inactive;
        }
    }
    Ok(())
}

/// Report reconciliation refusals through the command's normal atomic rollback path.
pub(crate) fn sync(s: &mut Session) -> Result<()> {
    if s.doc.amalgam_new.is_empty()
        && !s.doc.features.iter().any(|f| matches!(&f.kind, FeatureKind::Amalgamate { tool, .. } if tool.new && tool.has(Role::New)))
    {
        return Ok(());
    }
    let mut doc = (*s.doc).clone();
    reconcile(&mut doc, &s.model.state())?;
    if doc != *s.doc {
        s.set_doc(doc);
        s.refresh();
    }
    Ok(())
}

/// Updating a partial definition through Insert Design would import the whole tool and leave
/// its Remove/Add snapshot behind. No link-mutating command may split that shared snapshot.
pub(crate) fn guard_link_command(s: &Session, cmd: &str, p: &Value) -> Result<()> {
    if s.doc.amalgam_new.is_empty() {
        return Ok(());
    }
    let changes_link = matches!(
        cmd,
        "component.update_links"
            | "component.relink"
            | "component.set_link_parameters"
            | "component.link_mode"
            | "component.break_link"
            | "component.replace_with_link"
    );
    if !changes_link {
        return Ok(());
    }
    let selected = |component: u64| {
        let matches = |v: &Value| v.as_u64() == Some(component) || v.as_str().is_some_and(|name| s.doc.find_component(name) == Some(component));
        p.get("component").is_some_and(matches)
            || p.get("components").and_then(Value::as_array).is_some_and(|list| list.iter().any(matches))
            || (cmd == "component.update_links" && p.get("component").is_none() && p.get("components").is_none())
    };
    if let Some(link) = s.doc.amalgam_new.iter().find_map(|(id, link)| selected(*id).then_some(link)) {
        return Err(bad(
            cmd,
            format!(
                "{}: this component holds an Amalgamate's New bodies; changing its link alone would split them from its Remove and Add snapshot. Shared Amalgamate Update Links is not supported yet",
                link.tool.tag
            ),
        ));
    }
    Ok(())
}
