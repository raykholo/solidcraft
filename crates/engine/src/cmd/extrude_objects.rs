//! Explicit bodies and warnings for Extrude's To / From Object point picks.

use cad_values::Vec3;
use serde_json::Value;
use solidcraft_doc::{BodyName, FeatureKind};

use crate::params::bad;
use crate::{Result, Session};

pub(super) fn body_param(p: &Value, key: &str, cmd: &str) -> Result<Option<BodyName>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(name)) => Ok(Some(BodyName(name.clone()))),
        Some(_) => Err(bad(cmd, format!("`{key}` must name a body"))),
    }
}

struct Choice {
    point: Vec3,
    candidates: Vec<String>,
    used: Option<String>,
    key: &'static str,
}

pub(super) struct Choices(Vec<Choice>);

impl Choices {
    pub fn warn(self, mut out: Value) -> Value {
        for choice in self.0 {
            out = super::face::warn_body_choice(
                out,
                choice.point,
                &choice.candidates,
                choice.used.as_deref(),
                "face",
                choice.key,
            );
        }
        out
    }
}

/// Validate named bodies and report only tied, qualifying faces. The feature retains the
/// automatic choice when no body is named; naming the face for this report uses the very same
/// persistent-face lookup as adding the feature, not a second tie-breaking rule.
pub(super) fn choices(s: &Session, kind: &FeatureKind) -> Result<Choices> {
    let mut kind = kind.clone();
    super::component::to_active_frame(s, &mut kind);
    let FeatureKind::Extrude { sketch, extent, .. } = &kind else {
        return Ok(Choices(Vec::new()));
    };
    let st = s.model.state();
    let input = solidcraft_doc::face_point_state(&s.doc, &st, &kind, s.active_component)?;
    solidcraft_doc::check_extrude_object_bodies(&input, extent)
        .map_err(|e| bad("solid.extrude", e.to_string()))?;
    let exact = solidcraft_doc::ModelState {
        bodies: input
            .bodies
            .iter()
            .filter(|b| !b.body.is_mesh())
            .cloned()
            .collect(),
        ..Default::default()
    };
    let names = solidcraft_doc::face_point_names(&s.doc, &st, &kind, s.active_component)?;
    let mut choices = Vec::new();
    for (point, reference, body, key) in [
        (extent.to, &extent.to_ref, &extent.to_body, "to_body"),
        (
            extent.from,
            &extent.from_ref,
            &extent.from_body,
            "from_body",
        ),
    ] {
        let Some(point) = point.filter(|_| reference.is_none() && body.is_none()) else {
            continue;
        };
        let Err(candidates) = super::face::face_at_state(&exact, point.0, None) else {
            continue;
        };
        let body_at = |extent: &solidcraft_doc::Extent| {
            if key == "to_body" {
                solidcraft_doc::to_object_body(
                    &s.doc,
                    &st,
                    s.active_component,
                    sketch.0,
                    extent,
                    &names,
                    false,
                )
            } else {
                solidcraft_doc::from_object_body(
                    &s.doc,
                    &st,
                    s.active_component,
                    sketch.0,
                    extent,
                    &names,
                )
            }
        };
        let candidates: Vec<String> = candidates
            .into_iter()
            .filter(|name| {
                // Qualify each candidate by the extrusion's own face resolver, including its
                // pick reach and the rule for a point off a square face's level.
                let mut on = extent.clone();
                if key == "to_body" {
                    on.to_body = Some(BodyName(name.clone()));
                } else {
                    on.from_body = Some(BodyName(name.clone()));
                }
                body_at(&on).as_deref() == Some(name.as_str())
            })
            .collect();
        if candidates.len() > 1 {
            choices.push(Choice {
                point: point.0,
                candidates,
                used: body_at(extent),
                key,
            });
        }
    }
    Ok(Choices(choices))
}
