//! New bodies use Insert Design's linked definitions and component-pattern placement helpers.
//! The definition is frozen with the boolean tool. Only ownership and poses are reconciled.
use std::collections::{BTreeMap, BTreeSet};

use solidcraft_doc::amalgam::{AmalgamNewLink, AmalgamTool, Role, seed_motion};
use solidcraft_doc::{DesignLink, Document, FeatureKind, ModelState, OccurrenceBatch};

use crate::params::bad;
use crate::{Result, Session};
use serde_json::Value;

pub(super) fn same_tool(a: &AmalgamTool, b: &AmalgamTool) -> bool {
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
/// survivors by seed name, including their ids, names, appearance and visibility paths.
pub(crate) fn reconcile(doc: &mut Document, st: &ModelState) -> solidcraft_doc::Result<()> {
    reconcile_tools(doc, st, None)
}

fn reconcile_tools(doc: &mut Document, st: &ModelState, only: Option<&AmalgamTool>) -> solidcraft_doc::Result<()> {
    doc.amalgam_new.retain(|component, _| doc.links.contains_key(component) && doc.components.iter().any(|c| c.id == *component));
    let marker = doc.marker.unwrap_or(doc.features.len());
    let plans: Vec<_> = doc
        .features
        .iter()
        .enumerate()
        .filter_map(|(index, f)| {
            let FeatureKind::Amalgamate { tool, seeds, turns, flip, .. } = &f.kind else { return None };
            if index >= marker || f.suppressed || !tool.new || !tool.has(Role::New) || only.is_some_and(|selected| !same_tool(selected, tool)) {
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
            .map(|seed| Ok((seed.copy_name()?, seed_motion(doc, st, seed, parent, turns, flip)?)))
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
                let base = super::file::import::file_stem_name(std::path::Path::new(&tool.source.path)).unwrap_or_else(|| tool.tag.clone());
                let name = tool.source.configuration_name.as_ref().map_or(base.clone(), |row| format!("{base} ({row})"));
                let component = doc.add_component_unplaced(Some(&name), 0)?;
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
    for copy in doc.amalgam_pattern_copies(st)? {
        let Some(FeatureKind::Amalgamate { tool, .. }) = doc.feature(copy.source).map(|f| &f.kind) else { continue };
        if only.is_some_and(|selected| !same_tool(selected, tool)) {
            continue;
        }
        let component = doc
            .amalgam_new
            .iter()
            .find_map(|(id, link)| same_tool(&link.tool, tool).then_some(*id))
            .ok_or_else(|| solidcraft_doc::DocError::Invalid("the patterned Amalgamate's New definition is missing".into()))?;
        wanted.entry(component).or_default().entry(copy.owner).or_default().insert(copy.key, copy.transform);
    }
    let definitions: Vec<_> =
        doc.amalgam_new.iter().filter_map(|(id, link)| only.is_none_or(|tool| same_tool(tool, &link.tool)).then_some(*id)).collect();
    let mut names: BTreeSet<String> = doc.occurrences.iter().map(|o| o.name.clone()).collect();
    for component in definitions {
        let component_name = doc.components.iter().find(|c| c.id == component).map(|c| c.name.clone()).unwrap_or_default();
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
                    let batch = batch.get_or_insert_with(|| OccurrenceBatch::new(doc));
                    let id = batch.add(doc, component, parent, transform)?;
                    // A place names its copy. The owner's identity distinguishes two uses
                    // of the same tool at the same seed without relying on list order.
                    let base = format!("{component_name}@F{owner}:{key}");
                    let name = if names.contains(&base) { solidcraft_doc::copy_name(&base, |name| names.contains(name)) } else { base };
                    names.insert(name.clone());
                    if let Some(o) = doc.occurrences.iter_mut().find(|o| o.id == id) {
                        let previous = std::mem::replace(&mut o.name, name);
                        batch.rename(&previous, &o.name);
                    }
                    id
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
        "component.relink" | "component.set_link_parameters" | "component.link_mode" | "component.break_link" | "component.replace_with_link"
    );
    if !changes_link {
        return Ok(());
    }
    let selected = |component: u64| {
        let matches = |v: &Value| v.as_u64() == Some(component) || v.as_str().is_some_and(|name| s.doc.find_component(name) == Some(component));
        p.get("component").is_some_and(matches) || p.get("components").and_then(Value::as_array).is_some_and(|list| list.iter().any(matches))
    };
    if let Some(link) = s.doc.amalgam_new.iter().find_map(|(id, link)| selected(*id).then_some(link)) {
        return Err(bad(
            cmd,
            format!(
                "{}: this component holds an Amalgamate's New bodies; changing its link alone would split them from its Remove and Add snapshot. Use component.update_links to refresh the whole tool, or timeline.edit on its Amalgamate feature to change its parameters",
                link.tool.tag
            ),
        ));
    }
    Ok(())
}

/// Update all owners of each selected tool as one transaction per selection. Failures are
/// data, including for a single component; an unreadable tool never blocks another link.
pub(super) fn update_links(s: &mut Session, p: &Value, components: Option<&[u64]>) -> Result<crate::schema::component_link::UpdateLinksResult> {
    use crate::schema::component_link::{LinkFailure, UpdateLinksResult};
    let cmd = "component.update_links";
    let selected = p
        .get("amalgams")
        .map(|value| {
            let list = value
                .as_array()
                .filter(|list| !list.is_empty() && list.len() <= 10_000)
                .ok_or_else(|| bad(cmd, "`amalgams` must be a list of 1 to 10000 Amalgamate feature ids or names"))?;
            list.iter()
                .map(|key| {
                    let id = super::edit::feature_id(s, Some(key), cmd)?;
                    if !s.doc.feature(id).is_some_and(|f| matches!(f.kind, FeatureKind::Amalgamate { .. })) {
                        return Err(bad(cmd, format!("feature {id} is not an Amalgamate")));
                    }
                    Ok(id)
                })
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    let all = components.is_none() && selected.is_none();
    let mut tools: Vec<AmalgamTool> = Vec::new();
    for feature in &s.doc.features {
        let FeatureKind::Amalgamate { tool, .. } = &feature.kind else { continue };
        let by_component =
            components.is_some_and(|ids| ids.iter().any(|id| s.doc.amalgam_new.get(id).is_some_and(|link| same_tool(&link.tool, tool))));
        if (all || by_component || selected.as_ref().is_some_and(|ids| ids.contains(&feature.id)))
            && !tools.iter().any(|previous| same_tool(previous, tool))
        {
            tools.push((**tool).clone());
        }
    }
    let mut out =
        UpdateLinksResult { updated: Vec::new(), unchanged: Vec::new(), warnings: Vec::new(), failed: Vec::new(), param_warnings: Vec::new() };
    for tool in tools {
        let component = s.doc.amalgam_new.iter().find_map(|(id, link)| same_tool(&link.tool, &tool).then_some(*id));
        let owner = s.doc.features.iter().find(|f| matches!(&f.kind, FeatureKind::Amalgamate { tool: t, .. } if same_tool(t, &tool)));
        let name = component
            .and_then(|id| s.doc.components.iter().find(|c| c.id == id).map(|c| c.name.clone()))
            .or_else(|| owner.map(|f| f.name.clone()))
            .unwrap_or_else(|| tool.tag.clone());
        let owner_id = owner.map(|f| f.id);
        match update_tool(s, &tool) {
            Ok(true) => out.updated.push(name),
            Ok(false) => out.unchanged.push(name),
            Err(error) => {
                let cycle = match &error {
                    crate::EngineError::LinkCycle { paths } => Some(paths.clone()),
                    _ => None,
                };
                out.warnings.push(format!("{name}: {error}"));
                out.failed.push(LinkFailure { component: component.unwrap_or(0), feature: owner_id, name, error: error.to_string(), cycle });
            }
        }
    }
    Ok(out)
}

fn update_tool(s: &mut Session, previous: &AmalgamTool) -> Result<bool> {
    let cmd = "component.update_links";
    if super::amalgam_builtin::is_builtin(&previous.source.path)
        && super::amalgam_builtin::digest(&previous.source.path).is_some_and(|digest| Some(&digest) == previous.source.file_sha256.as_ref())
    {
        return Ok(false);
    }
    let mut params = serde_json::json!({"configuration": previous.source.configuration, "parameters": previous.source.parameters});
    if previous.source.configuration.is_some() {
        params["configuration_identity"] = serde_json::json!(previous.source.configuration_identity);
    }
    let file = super::design_link::resolve(s.path.as_deref(), &previous.source.path);
    let mut tool = super::amalgam::read_tool(s, &params, &file.to_string_lossy(), Some(&previous.tag), cmd)?;
    tool.new = previous.new;
    if &tool == previous {
        return Ok(false);
    }
    let mut trial = s.scratch();
    let mut doc = (*s.doc).clone();
    let mut owners = Vec::new();
    for feature in &mut doc.features {
        if let FeatureKind::Amalgamate { tool: old, seeds, turns, remove_from, add_to, .. } = &mut feature.kind
            && same_tool(old, previous)
        {
            solidcraft_doc::amalgam::check_placement(&tool, seeds.len(), *turns, remove_from, add_to)?;
            let include = old.new;
            **old = tool.clone();
            old.new = include;
            owners.push(feature.id);
        }
    }
    let definitions: Vec<_> = doc.amalgam_new.iter().filter_map(|(id, link)| same_tool(&link.tool, previous).then_some(*id)).collect();
    for component in definitions {
        let link = doc.links.get(&component).cloned().ok_or_else(|| bad(cmd, "the New component's link is missing"))?;
        let records = new_records(&tool);
        let source_names: Vec<_> = records.bodies.iter().map(|b| b.name.clone()).collect();
        if let Some(f) = doc.feature_mut(link.feature) {
            let previous_names = f.body_names.clone();
            f.suppressed = source_names.is_empty();
            f.body_names = source_names
                .iter()
                .map(|name| link.source_names.iter().position(|old| old == name).and_then(|i| previous_names.get(i)).unwrap_or(name).clone())
                .collect();
            f.link_faces = tool.faces.iter().zip(&tool.roles).filter(|(_, role)| **role == Role::New).map(|(faces, _)| faces.clone()).collect();
            f.kind = FeatureKind::Import {
                file: tool.source.path.clone(),
                step: "".into(),
                components: Vec::new(),
                skip: Vec::new(),
                records: Some(records),
                body_index: None,
            };
        } else {
            return Err(bad(cmd, "the New component's definition is missing"));
        }
        if let Some(link) = doc.links.get_mut(&component) {
            link.source_names = source_names;
            link.file_sha256 = tool.source.file_sha256.clone();
        }
        if let Some(link) = doc.amalgam_new.get_mut(&component) {
            *link.tool = tool.clone();
        }
    }
    trial.set_doc(doc);
    trial.refresh();
    // Refresh tolerates reconciliation errors. Check this group explicitly: a lost seed
    // in another tool must not refuse an otherwise placeable update.
    let mut placed = (*trial.doc).clone();
    reconcile_tools(&mut placed, &trial.model.state(), Some(&tool))?;
    if placed != *trial.doc {
        trial.set_doc(placed);
        trial.refresh();
    }
    for id in owners {
        if let Some(error) = trial.model.result(id).and_then(|r| r.error.as_ref()) {
            return Err(bad(cmd, error.clone()));
        }
    }
    s.set_doc((*trial.doc).clone());
    s.refresh();
    Ok(true)
}
