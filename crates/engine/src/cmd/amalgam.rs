//! Amalgamate. An Amalgam Tag labels bodies of a design Remove, Add or New, which makes
//! the design a tool that other designs place: where it is placed, the Remove bodies are cut
//! first, then the Add bodies are joined, and the New bodies come in as a part of their own.
<<<<<<< HEAD

use super::{CommandSpec, not_in_sketch};
||||||| merged common ancestors
use super::{CommandSpec, not_in_sketch};
=======

use super::{CommandSpec, amalgam_builtin, not_in_sketch};
>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d
use crate::params::bad;
<<<<<<< HEAD
use crate::schema::amalgam::{AmalgamTagParams, AmalgamateParams};
||||||| merged common ancestors
use crate::schema::amalgam::AmalgamTagParams;
=======
use crate::schema::amalgam::{
    AmalgamTagParams, AmalgamateParams, InspectParams, InspectResult, PlacedSeed, PlacedTool, ToolConfiguration, ToolInspection, ToolParameter,
    ToolTag,
};
>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d
use crate::schema::features::FeatureResult;
use crate::schema::{Contract, StringList, TypedContract, output_schema_for};
use crate::{Result, Session};
use serde_json::Value;
use solidcraft_doc::amalgam::{AmalgamSeed, AmalgamTool, check_placement};
use solidcraft_doc::{AlignFrame, BodyName, FeatureKind};

const TAG_CONTRACT: TypedContract<AmalgamTagParams> = TypedContract::new();
<<<<<<< HEAD
const PLACE_CONTRACT: TypedContract<AmalgamateParams> = TypedContract::new();
||||||| merged common ancestors
=======
const PLACE_CONTRACT: TypedContract<AmalgamateParams> = TypedContract::new();
const INSPECT_CONTRACT: TypedContract<InspectParams> = TypedContract::new();
>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d

<<<<<<< HEAD
pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("solid.amalgam_tag", "Amalgam Tag", crate::checked!("solid.amalgam_tag", amalgam_tag))
        .icon("amalgam_tag")
        .contract(&TAG_CONTRACT)
        .output(output_schema_for::<FeatureResult>)
        .enabled(not_in_sketch)
        .params("remove?: body | [body]; add?: body | [body]; new?: body | [body] (at least one body in all, each in one list only); seat?: the tool's origin, a frame as solid.align's from_frame takes one ({sketch, point|curve}, or a joint origin as joint.create takes one: {face | circle | edge | point: [x, y, z]}), on this design (default: the design's origin): makes this design a tool that other designs place with Amalgamate. Where it is placed, the seat goes onto the place (its z on the place's z), the remove bodies are cut from the bodies named for them, then the add bodies are joined into the bodies named for those, and the new bodies come in as a part of their own. Remove and add bodies must be closed solids; no mesh bodies. Changes no geometry. The tag's name is the feature's `name`; a design may hold several tags, each a tool of its own."),
    CommandSpec::new("solid.amalgamate", "Amalgamate", crate::checked!("solid.amalgamate", amalgamate))
        .icon("amalgamate")
        .contract(&PLACE_CONTRACT)
        .output(output_schema_for::<FeatureResult>)
        .enabled(not_in_sketch)
        .params("path: the tool design (.sc); configuration?: its row, by name or id (null or left out: its saved state); parameters?: {name: expression | number} values on top of that row, checked by the tool design's rules and saved with this feature; tag?: the Amalgam Tag to place, by name (default: the last one there); seeds: [place] (1 to 256 sketch points {sketch, point}, circle centres {sketch, curve} or {circle: [x, y, z]}, or saved joint origins by name or id; an inline between-faces joint origin {faces: [pick, pick]} is also allowed; direct face centres, non-circular edges and bare points are refused); turns?: 0-3 quarter turns about each seed's z; flip?: bool (each copy turned over); remove_from?: [body] (required when the tool has Remove bodies, refused when it has none); add_to?: [body] (the same for Add bodies): places the tool, read from the file now and kept in this design, at every seed, its seat on the seed. At every seed the tool's Remove bodies are cut from remove_from first; only then are its Add bodies joined into add_to. Each copy's faces are named after its seed, so removing a seed renames nothing at the others. Not yet: a tool with New bodies."),
];
||||||| merged common ancestors
pub static COMMANDS: &[CommandSpec] = &[CommandSpec::new("solid.amalgam_tag", "Amalgam Tag", crate::checked!("solid.amalgam_tag", amalgam_tag))
    .contract(&TAG_CONTRACT)
    .output(output_schema_for::<FeatureResult>)
    .enabled(not_in_sketch)
    .params("remove?: body | [body]; add?: body | [body]; new?: body | [body] (at least one body in all, each in one list only); seat?: the tool's origin, a frame as solid.align's from_frame takes one ({sketch, point|curve}, or a joint origin as joint.create takes one: {face | circle | edge | point: [x, y, z]}), on this design (default: the design's origin): makes this design a tool that other designs place with Amalgamate. Where it is placed, the seat goes onto the place (its z on the place's z), the remove bodies are cut from the bodies named for them, then the add bodies are joined into the bodies named for those, and the new bodies come in as a part of their own. Remove and add bodies must be closed solids; no mesh bodies. Changes no geometry. The tag's name is the feature's `name`; a design may hold several tags, each a tool of its own.")];
=======
pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("amalgam.inspect", "Inspect Amalgamate Tool", crate::checked!("amalgam.inspect", inspect))
        .noundo()
        .read_only()
        .contract(&INSPECT_CONTRACT)
        .output(output_schema_for::<InspectResult>)
        .params("path?: unplaced tool file or builtin:press-in/{nut,flush-nut,stud,blind-standoff}; tag?, configuration?, parameters?: as solid.amalgamate → tags [{name, remove, add, new}], chosen tag, configurations [{id, name}], parameters [{name, value, limits}] in tool units after row and overrides. path and feature are mutually exclusive. Without path: feature?: Amalgamate feature id or name (default: all) → amalgams: each tool's file, tag, configuration row, parameters, seeds by stable name, targets, New component and occurrences, outdated and link state/reason. A missing file is reported as data. Read-only."),
    CommandSpec::new("solid.amalgam_tag", "Amalgam Tag", crate::checked!("solid.amalgam_tag", amalgam_tag))
        .at("ASSEMBLE", "COMPONENTS")
        .icon("amalgam_tag")
        .contract(&TAG_CONTRACT)
        .output(output_schema_for::<FeatureResult>)
        .enabled(not_in_sketch)
        .params("remove?: body | [body]; add?: body | [body]; new?: body | [body] (at least one body in all, each in one list only); seat?: the tool's origin, a frame as solid.align's from_frame takes one ({sketch, point|curve}, or a joint origin as joint.create takes one: {face | circle | edge | point: [x, y, z]}), on this design (default: the design's origin): makes this design a tool that other designs place with Amalgamate. Where it is placed, the seat goes onto the place (its z on the place's z), the remove bodies are cut from the bodies named for them, then the add bodies are joined into the bodies named for those, and the new bodies come in as a part of their own. Remove and add bodies must be closed solids; no mesh bodies. Changes no geometry. The tag's name is the feature's `name`; a design may hold several tags, each a tool of its own."),
    CommandSpec::new("solid.amalgamate", "Amalgamate", crate::checked!("solid.amalgamate", amalgamate))
        .at("ASSEMBLE", "COMPONENTS")
        .icon("amalgamate")
        .contract(&PLACE_CONTRACT)
        .output(output_schema_for::<FeatureResult>)
        .enabled(not_in_sketch)
        .params("path: the tool design (.sc) or builtin:press-in/{nut,flush-nut,stud,blind-standoff}; configuration?: its row, by name or id (null or left out: its saved state); parameters?: {name: expression | number} values on top of that row, checked by the tool design's rules and saved with this feature; tag?: the Amalgam Tag to place, by name (default: the last one there); seeds: [place] (1 to 256 sketch points {sketch, point}, circle centres {sketch, curve} or {circle: [x, y, z]}, or saved joint origins by name or id; an inline between-faces joint origin {faces: [pick, pick]} is also allowed; direct face centres, non-circular edges and bare points are refused); turns?: 0-3 quarter turns about each seed's z; flip?: bool (each copy turned over); remove_from?: [body] (required when the tool has Remove bodies, refused when it has none); add_to?: [body] (the same for Add bodies): places the tool, read from the file now and kept in this design, at every seed, its seat on the seed. At every seed the tool's Remove bodies are cut from remove_from first; only then are its Add bodies joined into add_to. Each copy's faces are named after its seed, so removing a seed renames nothing at the others. New bodies share one linked component per tool, tag, configuration and parameters, with one occurrence per seed; new?: bool (default true) leaves New bodies out when false."),
];
>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d

fn amalgam_tag(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "solid.amalgam_tag";
    // The contract's own message, whatever the parameter check is set to: it names the key.
    if let Some(first) = TAG_CONTRACT.check(p).first() {
        return Err(bad(cmd, first.message.clone()));
    }
    let args: AmalgamTagParams = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, e.to_string()))?;
    let (remove, add, new) = (names(args.remove), names(args.add), names(args.new));
    if remove.is_empty() && add.is_empty() && new.is_empty() {
        return Err(bad(cmd, "tag at least one body: give `remove`, `add` or `new`"));
    }
    let seat = match args.seat {
        None => None,
        Some(v) => {
<<<<<<< HEAD
            let (frame, _) = super::features_more::frame_param(s, &v, cmd, "seat", false)?;
            seat_on_component(s, &frame, s.active_component, cmd)?;
            frame.placement(&s.doc, &s.model.state()).map_err(|e| bad(cmd, format!("`seat`: {e}")))?;
||||||| merged common ancestors
            let (frame, on) = super::features_more::frame_param(s, &v, cmd, "seat")?;
            if on != s.active_component {
                return Err(bad(cmd, "not supported yet: a `seat` on another component than the tag's"));
            }
            frame.resolve(&s.doc, &s.model.state()).map_err(|e| bad(cmd, format!("`seat`: {e}")))?;
=======
            let (frame, _) = super::features_more::frame_param(s, &v, cmd, "seat", false)?;
            seat_on_component(s, &frame, s.active_component, cmd)?;
            frame.resolve(&s.doc, &s.model.state()).map_err(|e| bad(cmd, format!("`seat`: {e}")))?;
>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d
            Some(frame)
        }
    };
    solidcraft_doc::amalgam::check_tag(&s.doc, &s.model.state(), &remove, &add, &new, seat.as_ref()).map_err(|e| bad(cmd, e.to_string()))?;
    super::features::add_feature(s, p, FeatureKind::AmalgamTag { remove, add, new, seat })
}

<<<<<<< HEAD
/// Refuses a seat that lies on another component than the tag's own, `component`.
pub(super) fn seat_on_component(s: &Session, seat: &AlignFrame, component: u64, cmd: &str) -> Result<()> {
    let on = match seat {
        AlignFrame::Origin { origin } => super::joints::component_of(s, origin.occurrence),
        AlignFrame::SketchPoint { sketch, .. } | AlignFrame::SketchCurve { sketch, .. } => s.doc.feature(sketch.0).map_or(0, |f| f.component),
    };
    if on != component {
        return Err(bad(cmd, "not supported yet: a `seat` on another component than the tag's"));
    }
    Ok(())
}

fn names(list: Option<StringList>) -> Vec<BodyName> {
    list.map(|l| l.0.into_iter().map(BodyName).collect()).unwrap_or_default()
}

fn amalgamate(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "solid.amalgamate";
    if let Some(first) = PLACE_CONTRACT.check(p).first() {
        return Err(bad(cmd, first.message.clone()));
    }
    let args: AmalgamateParams = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, e.to_string()))?;
    let given = args.path.as_deref().ok_or_else(|| bad(cmd, "`path` is required"))?;
    let (remove_from, add_to) = (names(args.remove_from), names(args.add_to));
    let st = s.model.state();
    // Refuse unsupported targets before even opening and rebuilding the source tool.
    // Rebuild also checks resolved targets, including names an earlier Combine absorbed.
    for targets in [&remove_from, &add_to] {
        let all = targets.len() == 1 && targets.first().is_some_and(|name| name.0 == "*");
        for body in st.bodies.iter().filter(|body| (all && !body.envelope) || targets.iter().any(|name| name.0 == body.name)) {
            solidcraft_doc::amalgam::check_target(&st, body).map_err(|e| bad(cmd, e.to_string()))?;
        }
    }
    let tool = read_tool(s, p, given, args.tag.as_deref(), cmd)?;
    // The seeds, each found on this design now and named by what it is found by.
    let mut seeds = Vec::with_capacity(args.seeds.len());
    let mut keys: Vec<String> = Vec::with_capacity(args.seeds.len());
    for (i, v) in args.seeds.iter().enumerate() {
        let at = format!("seeds[{i}]");
        let seed = if let Some(named) = s.doc.assembly.origins.iter().find(|o| v.as_u64() == Some(o.id) || v.as_str() == Some(o.name.as_str())) {
            AmalgamSeed::SavedOrigin { origin: named.id, name: String::new() }
        } else if v.is_u64() || v.is_string() {
            return Err(bad(cmd, format!("`{at}`: no joint origin {v}; pick a sketch point, a circle centre or a saved joint origin")));
        } else {
            let (frame, _) = super::features_more::frame_param(s, v, cmd, &at, true)?;
            AmalgamSeed::Frame { frame, name: String::new() }
        };
        let key = seed.key().map_err(|e| bad(cmd, format!("`{at}`: {e}")))?;
        if keys.contains(&key) {
            return Err(bad(cmd, format!("`{at}` is at the same place as an earlier seed")));
        }
        seed.placement(&s.doc, &st).map_err(|e| bad(cmd, format!("`{at}`: {e}")))?;
        keys.push(key);
        seeds.push(seed);
    }
    let turns = args.turns.unwrap_or(0);
    check_placement(&tool, seeds.len(), turns, &remove_from, &add_to).map_err(|e| bad(cmd, e.to_string()))?;
    let kind = FeatureKind::Amalgamate { tool: Box::new(tool), seeds, turns, flip: args.flip.unwrap_or(false), remove_from, add_to };
    super::features::add_feature(s, p, kind)
}

/// The tool the tag `tag` (default: the last one) labels in the design at `given`, as the
/// design's configuration row in `p` builds it: the tagged bodies at the end of its timeline,
/// moved so the tag's seat is the origin, as B-rep records, with the design's names for their
/// faces.
fn read_tool(s: &Session, p: &Value, given: &str, tag: Option<&str>, cmd: &str) -> Result<AmalgamTool> {
    let (part, source) = super::component_link::open_amalgam_tool(s, p, given, cmd)?;
    let shown = given;
    let tags: Vec<&solidcraft_doc::Feature> = part
        .doc
        .features
        .iter()
        .filter(|f| !f.suppressed && matches!(f.kind, FeatureKind::AmalgamTag { .. }) && part.model.result(f.id).is_some_and(|r| !r.skipped))
        .collect();
    let feature = match tag {
        Some(name) => tags.iter().rev().find(|f| f.name == name).copied().ok_or_else(|| {
            let known: Vec<String> = tags.iter().map(|f| format!("`{}`", f.name)).collect();
            bad(
                cmd,
                format!("{shown} has no Amalgam Tag named `{name}` (it has {})", if known.is_empty() { "none".into() } else { known.join(", ") }),
            )
        })?,
        None => tags.last().copied().ok_or_else(|| bad(cmd, format!("{shown} has no Amalgam Tag: tag the tool's bodies there first")))?,
    };
    let FeatureKind::AmalgamTag { remove, add, new, seat } = &feature.kind else {
        return Err(bad(cmd, "the tag is not an Amalgam Tag"));
    };
    if !new.is_empty() {
        return Err(bad(
            cmd,
            format!("not supported yet: `{}` has New bodies, which come in as a part of their own in a later change", feature.name),
        ));
    }
    let st = part.model.state();
    let seat_frame = match seat {
        Some(seat) => {
            let local = seat.placement(&part.doc, &st).map_err(|e| bad(cmd, format!("{shown}: the tag's seat: {e}")))?;
            solidcraft_doc::mat_mul(&part.doc.component_transform(feature.component), &local)
        }
        None => solidcraft_doc::IDENTITY,
    };
    let into_seat = solidcraft_doc::mat_inverse(&seat_frame).ok_or_else(|| bad(cmd, format!("{shown}: the tag's seat is not a frame")))?;
    solidcraft_doc::amalgam::check_tag(&part.doc, &st, remove, add, new, seat.as_ref()).map_err(|e| bad(cmd, format!("{shown}: {e}")))?;
    let (mut bodies, mut roles, mut faces) = (Vec::new(), Vec::new(), Vec::new());
    for (name, role) in solidcraft_doc::amalgam::roles(remove, add, new) {
        let b = st.body(name).ok_or_else(|| bad(cmd, format!("{shown}: the tagged body `{name}` is not there at the end of the tool design")))?;
        let body_frame = part.doc.body_frame_at(b, &[]).map_err(|e| bad(cmd, format!("{shown}: `{name}`: {e}")))?;
        let moved = solidcraft_kernel::transform_matrix(&b.body, solidcraft_doc::mat_mul(&into_seat, &body_frame))
            .map_err(|e| bad(cmd, format!("{shown}: `{name}`: {e}")))?;
        let brep = solidcraft_kernel::brep_record(&moved).map_err(|e| bad(cmd, format!("{shown}: `{name}`: {e}")))?;
        let count = brep.faces.len();
        let mut carried: Vec<String> = solidcraft_doc::naming::face_names(b).iter().cloned().collect();
        carried.resize(count, String::new());
        faces.push(carried);
        roles.push(role);
        bodies.push(solidcraft_kernel::RecordBody {
            name: name.to_string(),
            path: Vec::new(),
            instance: None,
            color: None,
            paint: None,
            hidden: false,
            placement: None,
            face_origin: (0..count as u64).collect(),
            brep: Some(brep),
            sheet: false,
            copy_of: None,
            mesh: None,
            unchecked_faces: Vec::new(),
        });
    }
    let tree = vec![solidcraft_kernel::StepNode {
        name: feature.name.clone(),
        occurrence: None,
        metadata: Default::default(),
        transform: solidcraft_doc::IDENTITY,
        bodies: (0..bodies.len()).collect(),
        items: Vec::new(),
        left_out: Vec::new(),
        children: Vec::new(),
    }];
    let mut records = solidcraft_kernel::ImportRecords::new(bodies, tree, Vec::new(), "SolidCraft".into());
    records.native = true;
    Ok(AmalgamTool { source, tag: feature.name.clone(), records: records.into(), roles, faces })
}

/// Parameter edits re-read the source atomically. An ordinary rebuild never does.
pub(super) fn edit_parameters(s: &Session, feature: &solidcraft_doc::Feature, set: &mut Value, cmd: &str) -> Result<bool> {
    let FeatureKind::Amalgamate { tool, .. } = &feature.kind else { return Ok(false) };
    let Some(fields) = set.as_object_mut() else { return Ok(false) };
    // A stored field may be spelled with dots at any level: the two that end in the whole map.
    for (outer, inner) in [("tool.source", "parameters"), ("tool", "source.parameters")] {
        let Some(map) = fields.get_mut(outer).and_then(Value::as_object_mut).filter(|map| map.len() == 1) else { continue };
        let Some(value) = map.remove(inner) else { continue };
        fields.remove(outer);
        if fields.insert("tool.source.parameters".into(), value).is_some() {
            return Err(bad(cmd, "give tool parameters once"));
        }
    }
    let mut supplied = fields.remove("parameters");
    if let Some(value) = fields.remove("tool.source.parameters") {
        if supplied.is_some() {
            return Err(bad(cmd, "give tool parameters once"));
        }
        supplied = Some(value);
    }
    if let Some(value) = fields.get("tool").and_then(|t| t.get("source")).and_then(|t| t.get("parameters")) {
        if supplied.is_some() {
            return Err(bad(cmd, "give tool parameters once"));
        }
        supplied = Some(value.clone());
    }
    let individual: Vec<String> = fields.keys().filter(|k| k.starts_with("tool.source.parameters.")).cloned().collect();
    if !individual.is_empty() {
        if supplied.is_some() {
            return Err(bad(cmd, "give a parameter map or individual parameters, not both"));
        }
        let mut values = serde_json::to_value(&tool.source.parameters).map_err(|e| bad(cmd, e.to_string()))?;
        for key in individual {
            if let Some(value) = fields.remove(&key) {
                let name = key.trim_start_matches("tool.source.parameters.");
                if let Some(map) = values.as_object_mut() {
                    map.insert(name.into(), value);
                }
            }
        }
        supplied = Some(values);
    }
    let Some(values) = supplied else { return Ok(false) };
    // A parameter edit never changes the source path, row, tag or embedded records by hand.
    if fields.contains_key("tool") {
        let expected = serde_json::to_value(tool).map_err(|e| bad(cmd, e.to_string()))?;
        let mut given = fields.get("tool").cloned().unwrap_or(Value::Null);
        if let Some(source) = given.get_mut("source").and_then(Value::as_object_mut) {
            source.remove("parameters");
        }
        let mut kept = expected;
        if let Some(source) = kept.get_mut("source").and_then(Value::as_object_mut) {
            source.remove("parameters");
        }
        // `timeline.edit` also accepts the partial nested source object.
        if given != kept && given != serde_json::json!({"source": {}}) {
            return Err(bad(cmd, "a tool parameter edit keeps its source and tag"));
        }
    }
    if fields.keys().any(|k| k.starts_with("tool.")) {
        return Err(bad(cmd, "a tool parameter edit keeps its source and tag"));
    }
    let mut params = serde_json::json!({"configuration": tool.source.configuration, "parameters": values});
    if tool.source.configuration.is_some() {
        params["configuration_identity"] = serde_json::json!(tool.source.configuration_identity);
    }
    let file = super::design_link::resolve(s.path.as_deref(), &tool.source.path);
    let next = read_tool(s, &params, &file.to_string_lossy(), Some(&tool.tag), cmd)?;
    fields.insert("tool".into(), serde_json::to_value(next).map_err(|e| bad(cmd, e.to_string()))?);
    Ok(true)
}

||||||| merged common ancestors
=======
/// Refuses a seat that lies on another component than the tag's own, `component`.
pub(super) fn seat_on_component(s: &Session, seat: &AlignFrame, component: u64, cmd: &str) -> Result<()> {
    let on = match seat {
        AlignFrame::Origin { origin } => super::joints::component_of(s, origin.occurrence),
        AlignFrame::SketchPoint { sketch, .. } | AlignFrame::SketchCurve { sketch, .. } => s.doc.feature(sketch.0).map_or(0, |f| f.component),
    };
    if on != component {
        return Err(bad(cmd, "not supported yet: a `seat` on another component than the tag's"));
    }
    Ok(())
}

fn names(list: Option<StringList>) -> Vec<BodyName> {
    list.map(|l| l.0.into_iter().map(BodyName).collect()).unwrap_or_default()
}

fn amalgamate(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "solid.amalgamate";
    if let Some(first) = PLACE_CONTRACT.check(p).first() {
        return Err(bad(cmd, first.message.clone()));
    }
    let args: AmalgamateParams = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, e.to_string()))?;
    let given = args.path.as_deref().ok_or_else(|| bad(cmd, "`path` is required"))?;
    let (remove_from, add_to) = (names(args.remove_from), names(args.add_to));
    let st = s.model.state();
    // Refuse unsupported targets before even opening and rebuilding the source tool.
    // Rebuild also checks resolved targets, including names an earlier Combine absorbed.
    for targets in [&remove_from, &add_to] {
        let all = targets.len() == 1 && targets.first().is_some_and(|name| name.0 == "*");
        for body in st.bodies.iter().filter(|body| (all && !body.envelope) || targets.iter().any(|name| name.0 == body.name)) {
            solidcraft_doc::amalgam::check_target(body).map_err(|e| bad(cmd, e.to_string()))?;
        }
    }
    let mut tool = super::amalgam_new::frozen_tool(s, read_tool(s, p, given, args.tag.as_deref(), cmd)?);
    tool.new = args.new.unwrap_or(true);
    // The seeds, each found on this design now and named by what it is found by.
    let mut seeds = Vec::with_capacity(args.seeds.len());
    let mut keys: Vec<String> = Vec::with_capacity(args.seeds.len());
    for (i, v) in args.seeds.iter().enumerate() {
        let at = format!("seeds[{i}]");
        let seed = if let Some(named) = s.doc.assembly.origins.iter().find(|o| v.as_u64() == Some(o.id) || v.as_str() == Some(o.name.as_str())) {
            AmalgamSeed::SavedOrigin { origin: named.id }
        } else if v.is_u64() || v.is_string() {
            return Err(bad(cmd, format!("`{at}`: no joint origin {v}; pick a sketch point, a circle centre or a saved joint origin")));
        } else {
            let (frame, _) = super::features_more::frame_param(s, v, cmd, &at, true)?;
            AmalgamSeed::Frame { frame }
        };
        let key = seed.key().map_err(|e| bad(cmd, format!("`{at}`: {e}")))?;
        if keys.contains(&key) {
            return Err(bad(cmd, format!("`{at}` is at the same place as an earlier seed")));
        }
        seed.placement(&s.doc, &st).map_err(|e| bad(cmd, format!("`{at}`: {e}")))?;
        keys.push(key);
        seeds.push(seed);
    }
    let turns = args.turns.unwrap_or(0);
    check_placement(&tool, seeds.len(), turns, &remove_from, &add_to).map_err(|e| bad(cmd, e.to_string()))?;
    let kind = FeatureKind::Amalgamate { tool: Box::new(tool), seeds, turns, flip: args.flip.unwrap_or(false), remove_from, add_to };
    super::features::add_feature(s, p, kind)
}

/// The tool the tag `tag` (default: the last one) labels in the design at `given`, as the
/// design's configuration row in `p` builds it: the tagged bodies at the end of its timeline,
/// moved so the tag's seat is the origin, as B-rep records, with the design's names for their
/// faces.
pub(super) fn read_tool(s: &Session, p: &Value, given: &str, tag: Option<&str>, cmd: &str) -> Result<AmalgamTool> {
    read_tool_design(s, p, given, tag, cmd).map(|(tool, _)| tool)
}

/// Both inspection and placement read, rebuild, select and validate exactly the same tool.
fn read_tool_design(s: &Session, p: &Value, given: &str, tag: Option<&str>, cmd: &str) -> Result<(AmalgamTool, Session)> {
    let (part, mut source) = super::component_link::open_amalgam_tool(s, p, given, cmd)?;
    // Definitions compare whole paths in memory; Save As files them relative to the design.
    if !amalgam_builtin::is_builtin(&source.path) {
        source.path = super::design_link::resolve(s.path.as_deref(), &source.path).to_string_lossy().into_owned();
    }
    if let Some(kind) = amalgam_builtin::kind(given) {
        let rows = part.doc.param_rows();
        let sheet_thickness = rows
            .iter()
            .find(|row| row.name == "SheetThickness")
            .and_then(|row| row.value)
            .ok_or_else(|| bad(cmd, "the built-in tool has no evaluated SheetThickness"))?;
        let thread = part.doc.configs.active_row().map(|row| row.name.clone()).ok_or_else(|| bad(cmd, "the built-in tool has no active size"))?;
        source.press_in = Some(solidcraft_doc::amalgam::PressInTool { kind, thread, sheet_thickness });
    }
    let shown = given;
    let tags = tool_tags(&part);
    let feature = match tag {
        Some(name) => tags.iter().rev().find(|f| f.name == name).copied().ok_or_else(|| {
            let known: Vec<String> = tags.iter().map(|f| format!("`{}`", f.name)).collect();
            bad(
                cmd,
                format!("{shown} has no Amalgam Tag named `{name}` (it has {})", if known.is_empty() { "none".into() } else { known.join(", ") }),
            )
        })?,
        None => tags.last().copied().ok_or_else(|| bad(cmd, format!("{shown} has no Amalgam Tag: tag the tool's bodies there first")))?,
    };
    let FeatureKind::AmalgamTag { remove, add, new, seat } = &feature.kind else {
        return Err(bad(cmd, "the tag is not an Amalgam Tag"));
    };
    let st = part.model.state();
    let seat_frame = match seat {
        Some(seat) => {
            let local = seat.placement(&part.doc, &st).map_err(|e| bad(cmd, format!("{shown}: the tag's seat: {e}")))?;
            solidcraft_doc::mat_mul(&part.doc.component_transform(feature.component), &local)
        }
        None => solidcraft_doc::IDENTITY,
    };
    let into_seat = solidcraft_doc::mat_inverse(&seat_frame).ok_or_else(|| bad(cmd, format!("{shown}: the tag's seat is not a frame")))?;
    solidcraft_doc::amalgam::check_tag(&part.doc, &st, remove, add, new, seat.as_ref()).map_err(|e| bad(cmd, format!("{shown}: {e}")))?;
    let (mut bodies, mut roles, mut faces) = (Vec::new(), Vec::new(), Vec::new());
    for (name, role) in solidcraft_doc::amalgam::roles(remove, add, new) {
        let b = st.body(name).ok_or_else(|| bad(cmd, format!("{shown}: the tagged body `{name}` is not there at the end of the tool design")))?;
        let body_frame = part.doc.body_frame_at(b, &[]).map_err(|e| bad(cmd, format!("{shown}: `{name}`: {e}")))?;
        let moved = solidcraft_kernel::transform_matrix(&b.body, solidcraft_doc::mat_mul(&into_seat, &body_frame))
            .map_err(|e| bad(cmd, format!("{shown}: `{name}`: {e}")))?;
        let brep = solidcraft_kernel::brep_record(&moved).map_err(|e| bad(cmd, format!("{shown}: `{name}`: {e}")))?;
        let count = brep.faces.len();
        let mut carried: Vec<String> = solidcraft_doc::naming::face_names(b).iter().cloned().collect();
        carried.resize(count, String::new());
        faces.push(carried);
        roles.push(role);
        bodies.push(solidcraft_kernel::RecordBody {
            name: name.to_string(),
            path: Vec::new(),
            instance: None,
            color: None,
            paint: None,
            hidden: false,
            placement: None,
            face_origin: (0..count as u64).collect(),
            brep: Some(brep),
            sheet: !b.is_closed(),
            copy_of: None,
            mesh: None,
            unchecked_faces: Vec::new(),
        });
    }
    let tree = vec![solidcraft_kernel::StepNode {
        name: feature.name.clone(),
        occurrence: None,
        metadata: Default::default(),
        transform: solidcraft_doc::IDENTITY,
        bodies: (0..bodies.len()).collect(),
        items: Vec::new(),
        left_out: Vec::new(),
        children: Vec::new(),
    }];
    let mut records = solidcraft_kernel::ImportRecords::new(bodies, tree, Vec::new(), "SolidCraft".into());
    records.native = true;
    let tool = AmalgamTool { new: true, source, tag: feature.name.clone(), records: records.into(), roles, faces };
    Ok((tool, part))
}

fn tool_tags(part: &Session) -> Vec<&solidcraft_doc::Feature> {
    part.doc
        .features
        .iter()
        .filter(|f| !f.suppressed && matches!(f.kind, FeatureKind::AmalgamTag { .. }) && part.model.result(f.id).is_some_and(|r| !r.skipped))
        .collect()
}

/// Parameter edits re-read the source atomically. An ordinary rebuild never does.
pub(super) fn edit_parameters(s: &Session, feature: &solidcraft_doc::Feature, set: &mut Value, cmd: &str) -> Result<bool> {
    let FeatureKind::Amalgamate { tool, .. } = &feature.kind else { return Ok(false) };
    let Some(fields) = set.as_object_mut() else { return Ok(false) };
    let changed_new = fields.contains_key("new");
    if let Some(value) = fields.remove("new") {
        let enabled = value.as_bool().ok_or_else(|| bad(cmd, "`new` must be true or false"))?;
        fields.insert("tool.new".into(), Value::Bool(enabled));
    }
    let mut supplied = fields.remove("parameters");
    if let Some(value) = fields.remove("tool.source.parameters") {
        if supplied.is_some() {
            return Err(bad(cmd, "give tool parameters once"));
        }
        supplied = Some(value);
    }
    if let Some(value) = fields.get("tool").and_then(|t| t.get("source")).and_then(|t| t.get("parameters")) {
        if supplied.is_some() {
            return Err(bad(cmd, "give tool parameters once"));
        }
        supplied = Some(value.clone());
    }
    let individual: Vec<String> = fields.keys().filter(|k| k.starts_with("tool.source.parameters.")).cloned().collect();
    if !individual.is_empty() {
        if supplied.is_some() {
            return Err(bad(cmd, "give a parameter map or individual parameters, not both"));
        }
        let mut values = serde_json::to_value(&tool.source.parameters).map_err(|e| bad(cmd, e.to_string()))?;
        for key in individual {
            if let Some(value) = fields.remove(&key) {
                let name = key.trim_start_matches("tool.source.parameters.");
                if let Some(map) = values.as_object_mut() {
                    map.insert(name.into(), value);
                }
            }
        }
        supplied = Some(values);
    }
    let Some(values) = supplied else {
        if changed_new && (fields.contains_key("tool") || fields.keys().any(|key| key.starts_with("tool.") && key != "tool.new")) {
            return Err(bad(cmd, "changing `new` keeps the embedded tool"));
        }
        return Ok(changed_new);
    };
    // A parameter edit never changes the source path, row, tag or embedded records by hand.
    if fields.contains_key("tool") {
        let expected = serde_json::to_value(tool).map_err(|e| bad(cmd, e.to_string()))?;
        let mut given = fields.get("tool").cloned().unwrap_or(Value::Null);
        if let Some(source) = given.get_mut("source").and_then(Value::as_object_mut) {
            source.remove("parameters");
        }
        let mut kept = expected;
        if let Some(source) = kept.get_mut("source").and_then(Value::as_object_mut) {
            source.remove("parameters");
        }
        // `timeline.edit` also accepts the partial nested source object.
        if given != kept && given != serde_json::json!({"source": {}}) {
            return Err(bad(cmd, "a tool parameter edit keeps its source and tag"));
        }
    }
    if fields.keys().any(|k| k.starts_with("tool.") && k != "tool.new") {
        return Err(bad(cmd, "a tool parameter edit keeps its source and tag"));
    }
    let mut params = serde_json::json!({"configuration": tool.source.configuration, "parameters": values});
    if tool.source.configuration.is_some() {
        params["configuration_identity"] = serde_json::json!(tool.source.configuration_identity);
    }
    let file = super::design_link::resolve(s.path.as_deref(), &tool.source.path);
    let mut next = read_tool(s, &params, &file.to_string_lossy(), Some(&tool.tag), cmd)?;
    next.new = fields.remove("tool.new").and_then(|v| v.as_bool()).unwrap_or(tool.new);
    fields.insert("tool".into(), serde_json::to_value(next).map_err(|e| bad(cmd, e.to_string()))?);
    Ok(true)
}

fn inspect(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(first) = INSPECT_CONTRACT.check(p).first() {
        return Err(bad("amalgam.inspect", first.message.clone()));
    }
    let args: InspectParams = serde_json::from_value(p.clone()).map_err(|e| bad("amalgam.inspect", e.to_string()))?;
    let cmd = "amalgam.inspect";
    let result = if let Some(path) = args.path.as_deref() {
        if p.get("feature").is_some() {
            return Err(bad(cmd, "give `path` or `feature`, not both"));
        }
        let (tool, part) = read_tool_design(s, p, path, args.tag.as_deref(), cmd)?;
        let tags = tool_tags(&part)
            .into_iter()
            .filter_map(|f| match &f.kind {
                FeatureKind::AmalgamTag { remove, add, new, .. } => Some(ToolTag {
                    name: f.name.clone(),
                    remove: remove.iter().map(ToString::to_string).collect(),
                    add: add.iter().map(ToString::to_string).collect(),
                    new: new.iter().map(ToString::to_string).collect(),
                }),
                _ => None,
            })
            .collect();
        let configurations = part.doc.configs.rows.iter().map(|r| ToolConfiguration { id: r.id, name: r.name.clone() }).collect();
        let live = part.model.state().driven_params();
        let limits = part.doc.parameter_limit_text();
        let parameters = part
            .doc
            .param_completion_rows_with(Some(&live))
            .into_iter()
            .filter(|p| !p.read_only)
            .map(|p| {
                let value = p.text.unwrap_or_else(|| match p.display_value {
                    Some(value) if p.unit.is_empty() => value.to_string(),
                    Some(value) => format!("{value} {}", p.unit),
                    None => p.expression,
                });
                ToolParameter { limits: limits.get(&p.name).cloned().unwrap_or_default(), name: p.name, value }
            })
            .collect();
        InspectResult::File(ToolInspection { tags, tag: tool.tag, configurations, parameters })
    } else {
        if ["tag", "configuration", "parameters"].iter().any(|key| p.get(key).is_some()) {
            return Err(bad(cmd, "`tag`, `configuration` and `parameters` require `path`"));
        }
        let feature = args.feature.as_ref().map(|key| super::edit::feature_id(s, Some(&key.0), cmd)).transpose()?;
        InspectResult::Placed { amalgams: inspect_tools(s, feature)? }
    };
    serde_json::to_value(result).map_err(|e| bad(cmd, e.to_string()))
}

/// Shared with component.links, so polling links also checks tools with no New component.
pub(super) fn inspect_tools(s: &Session, feature: Option<u64>) -> Result<Vec<PlacedTool>> {
    use super::design_link::{LinkState, link_stat, resolve};
    if let Some(id) = feature
        && !s.doc.feature(id).is_some_and(|f| matches!(f.kind, FeatureKind::Amalgamate { .. }))
    {
        return Err(bad("amalgam.inspect", format!("feature {id} is not an Amalgamate")));
    }
    let mut tools = Vec::new();
    for f in s.doc.features.iter().filter(|f| feature.is_none_or(|id| f.id == id)) {
        let FeatureKind::Amalgamate { tool, seeds, remove_from, add_to, .. } = &f.kind else { continue };
        let definition = s.doc.amalgam_new.iter().find(|(_, link)| super::amalgam_new::same_tool(&link.tool, tool));
        let occurrences = definition.and_then(|(_, link)| link.occurrences.get(&f.id));
        let seeds = seeds
            .iter()
            .map(|seed| {
                let name = seed.key()?;
                let occurrence = occurrences.and_then(|places| places.get(&name)).copied();
                let placed = occurrence.and_then(|id| s.doc.occurrences.iter().find(|o| o.id == id));
                Ok(PlacedSeed {
                    name,
                    seed: serde_json::to_value(seed).map_err(|e| bad("amalgam.inspect", e.to_string()))?,
                    occurrence,
                    occurrence_name: placed.map(|o| o.name.clone()),
                    visible: occurrence.map(|id| !s.visibility.hidden_occurrences.contains(&vec![id])),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let file = resolve(s.path.as_deref(), &tool.source.path);
        let (outdated, state, reason) = if amalgam_builtin::is_builtin(&tool.source.path) {
            let current = amalgam_builtin::digest(&tool.source.path);
            let outdated = current.as_ref().zip(tool.source.file_sha256.as_ref()).map(|(now, kept)| now != kept);
            let state = Some(if current.is_none() {
                LinkState::Unreadable
            } else if outdated == Some(true) {
                LinkState::OutOfDate
            } else {
                LinkState::UpToDate
            });
            let reason = current.is_none().then(|| "this build has no such built-in tool; its saved snapshot is kept".to_string());
            (outdated, state, reason)
        } else {
            let (found, problem, _) = link_stat(&file, s.path.as_deref());
            let outdated = tool
                .source
                .file_sha256
                .as_ref()
                .filter(|_| found == Some(true))
                .and_then(|kept| super::component_link::file_sha256_against(&file, s.path.as_deref(), false, kept).map(|now| now != *kept));
            let (state, reason) = match problem {
                Some(problem) => (Some(problem.state), Some(problem.reason)),
                None => (outdated.map(|old| if old { LinkState::OutOfDate } else { LinkState::UpToDate }), None),
            };
            (outdated, state, reason)
        };
        tools.push(PlacedTool {
            feature: f.id,
            name: f.name.clone(),
            file: file.to_string_lossy().into_owned(),
            tag: tool.tag.clone(),
            configuration: tool.source.configuration,
            configuration_name: tool.source.configuration_name.clone(),
            parameters: tool.source.parameters.clone(),
            seeds,
            remove_from: remove_from.iter().map(ToString::to_string).collect(),
            add_to: add_to.iter().map(ToString::to_string).collect(),
            new: tool.new,
            component: definition.map(|(id, _)| *id),
            component_name: definition.and_then(|(id, _)| s.doc.components.iter().find(|c| c.id == *id).map(|c| c.name.clone())),
            outdated,
            state,
            reason,
        });
    }
    Ok(tools)
}

#[cfg(test)]
#[path = "amalgam_press_tests.rs"]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod press_tests;

>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d
#[cfg(test)]
#[path = "amalgam_tests.rs"]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests;
