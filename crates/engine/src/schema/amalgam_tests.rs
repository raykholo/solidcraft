use serde_json::json;

use super::{AmalgamTagParams, AmalgamateParams};
use crate::Session;
use crate::schema::features::FeatureResult;
use crate::schema::tests::{assert_keys, conforms};
use crate::schema::{ParamCheck, input_schema_for, output_schema_for};

#[test]
fn schemas_and_the_key_check_agree() {
    assert_keys(input_schema_for::<AmalgamTagParams>(), &["add", "name", "new", "participants", "remove", "seat"]);
    assert!(input_schema_for::<AmalgamTagParams>().as_value().get("required").is_none());
}

<<<<<<< HEAD
#[test]
fn the_amalgamate_schema_and_the_key_check_agree() {
    assert_keys(
        input_schema_for::<AmalgamateParams>(),
        &["add_to", "configuration", "flip", "name", "parameters", "participants", "path", "remove_from", "seeds", "tag", "turns"],
    );
    let schema = input_schema_for::<AmalgamateParams>();
    let mut required: Vec<&str> = schema.as_value()["required"].as_array().unwrap().iter().filter_map(serde_json::Value::as_str).collect();
    required.sort_unstable();
    assert_eq!(required, ["path", "seeds"]);
}

/// Calls to `solid.amalgamate` that fail before any file is read get the same message in strict.
#[test]
fn amalgamate_strict_keeps_todays_errors() {
    let at = json!([{"sketch": "S", "point": "p"}]);
    let cases = [
        json!({}),
        json!({"seeds": at}),
        json!({"path": "tool.sc"}),
        json!({"path": "", "seeds": at}),
        json!({"path": "tool.sc", "seeds": []}),
        json!({"path": "tool.sc", "seeds": 5}),
        json!({"path": "tool.sc", "seeds": [{"sketch": "S"}]}),
        json!({"path": "tool.sc", "seeds": [{"face": [1, 2]}]}),
        json!({"path": "tool.sc", "seeds": at, "turns": 4}),
        json!({"path": "tool.sc", "seeds": at, "turns": -1}),
        json!({"path": "tool.sc", "seeds": at, "flip": "yes"}),
        json!({"path": "tool.sc", "seeds": at, "configuration": true}),
        json!({"path": "tool.sc", "seeds": at, "tag": ""}),
        json!({"path": "tool.sc", "seeds": at, "remove_from": 5}),
        json!({"path": "tool.sc", "seeds": at, "add_to": [true]}),
        json!({"path": "tool.sc", "seeds": at, "nope": 1}),
    ];
    for p in &cases {
        let error = |level: ParamCheck| scene(level).execute("solid.amalgamate", p).err().map(|e| e.to_string());
        let off = error(ParamCheck::Off);
        assert!(off.is_some(), "{p} should fail today");
        assert_eq!(error(ParamCheck::Strict), off, "{p}");
    }
}

||||||| merged common ancestors
=======
#[test]
fn the_amalgamate_schema_and_the_key_check_agree() {
    assert_keys(
        input_schema_for::<AmalgamateParams>(),
        &["add_to", "configuration", "flip", "name", "new", "parameters", "participants", "path", "remove_from", "seeds", "tag", "turns"],
    );
    let schema = input_schema_for::<AmalgamateParams>();
    let mut required: Vec<&str> = schema.as_value()["required"].as_array().unwrap().iter().filter_map(serde_json::Value::as_str).collect();
    required.sort_unstable();
    assert_eq!(required, ["path", "seeds"]);
}

/// Calls to `solid.amalgamate` that fail before any file is read get the same message in strict.
#[test]
fn amalgamate_strict_keeps_todays_errors() {
    let at = json!([{"sketch": "S", "point": "p"}]);
    let cases = [
        json!({}),
        json!({"seeds": at}),
        json!({"path": "tool.sc"}),
        json!({"path": "", "seeds": at}),
        json!({"path": "tool.sc", "seeds": []}),
        json!({"path": "tool.sc", "seeds": 5}),
        json!({"path": "tool.sc", "seeds": [{"sketch": "S"}]}),
        json!({"path": "tool.sc", "seeds": [{"face": [1, 2]}]}),
        json!({"path": "tool.sc", "seeds": at, "turns": 4}),
        json!({"path": "tool.sc", "seeds": at, "turns": -1}),
        json!({"path": "tool.sc", "seeds": at, "flip": "yes"}),
        json!({"path": "tool.sc", "seeds": at, "configuration": true}),
        json!({"path": "tool.sc", "seeds": at, "tag": ""}),
        json!({"path": "tool.sc", "seeds": at, "remove_from": 5}),
        json!({"path": "tool.sc", "seeds": at, "add_to": [true]}),
        json!({"path": "tool.sc", "seeds": at, "nope": 1}),
    ];
    for p in &cases {
        let error = |level: ParamCheck| scene(level).execute("solid.amalgamate", p).err().map(|e| e.to_string());
        let off = error(ParamCheck::Off);
        assert!(off.is_some(), "{p} should fail today");
        assert_eq!(error(ParamCheck::Strict), off, "{p}");
    }
}

>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d
/// A box `Pocket` to tag.
fn scene(level: ParamCheck) -> Session {
    let mut s = Session { param_check: level, ..Session::default() };
    s.execute("solid.box", &json!({"length": 10, "width": 10, "height": 10, "body_name": "Pocket"})).unwrap();
    s
}

/// Calls that fail today get the same message in strict.
#[test]
fn strict_keeps_todays_errors() {
    let cases = [
        json!({}),
        json!({"remove": 5}),
        json!({"remove": ["Pocket", 5]}),
        json!({"add": true}),
        json!({"new": {"body": "Pocket"}}),
        json!({"remove": null, "add": null, "new": null}),
        json!({"remove": "Pocket", "sea": 1}),
        json!({"remove": "Pocket", "seat": 5}),
        json!({"remove": "Pocket", "seat": "Origin"}),
        json!({"remove": "Pocket", "seat": {"sketch": "S"}}),
        json!({"remove": "Pocket", "seat": {"sketch": "Nope", "point": "p"}}),
        json!({"remove": "Pocket", "seat": {"face": [1, 2]}}),
        json!({"remove": "Pocket", "name": 7}),
        json!({"remove": "Pocket", "participants": 5}),
        json!({"remove": "Pocket", "body_name": "X"}),
    ];
    for p in &cases {
        let error = |level: ParamCheck| scene(level).execute("solid.amalgam_tag", p).err().map(|e| e.to_string());
        let off = error(ParamCheck::Off);
        assert!(off.is_some(), "{p} should fail today");
        assert_eq!(error(ParamCheck::Strict), off, "{p}");
    }
}

#[test]
fn the_reply_is_a_feature_result() {
    let mut s = scene(ParamCheck::Off);
    let reply = s.execute("solid.amalgam_tag", &json!({"remove": "Pocket"})).unwrap();
    let schema = output_schema_for::<FeatureResult>();
    assert!(conforms(schema.as_value(), schema.as_value(), &reply), "{reply}");
}
<<<<<<< HEAD

/// Direct face/edge picks have no allowed identity; saved and between-faces joint origins
/// remain places. Sketch curve geometry is checked by the model.
#[test]
fn amalgamate_seed_contract_only_advertises_points_circles_and_joint_origins() {
    let schema = input_schema_for::<AmalgamateParams>();
    for seed in [
        json!({"face": [1,2,3]}),
        json!({"edge": [1,2,3]}),
        json!({"point": [1,2,3]}),
        json!({"origin": [1,2,3]}),
        json!({"sketch": "Seeds", "point": "p1", "edge": [1,2,3]}),
    ] {
        let params = json!({"path": "tool.sc", "seeds": [seed]});
        assert!(!conforms(schema.as_value(), schema.as_value(), &params), "{params}");
        let error = serde_json::from_value::<AmalgamateParams>(params).unwrap_err().to_string();
        assert!(error.contains("sketch point") && error.contains("circle centre") && error.contains("joint origin"), "{error}");
    }
    for seed in [
        json!({"sketch": "Seeds", "point": "p1"}),
        json!({"sketch": "Seeds", "curve": "c1"}),
        json!({"circle": [1,2,3]}),
        json!({"faces": [[1,2,0], [1,2,10]]}),
        json!("Seat"),
        json!(27),
    ] {
        let params = json!({"path": "tool.sc", "seeds": [seed]});
        assert!(conforms(schema.as_value(), schema.as_value(), &params), "{params}");
        assert!(serde_json::from_value::<AmalgamateParams>(params).is_ok());
    }
}
||||||| merged common ancestors
=======

/// Saved origin names were already accepted by the handler and documented as seeds; the
/// contract must let them reach that lookup. New is optional and strictly boolean.
#[test]
fn named_origin_seeds_and_the_optional_new_boolean_reach_the_handler() {
    for new in [None, Some(true), Some(false)] {
        let mut params = json!({"path": "nut.sc", "seeds": ["Seat"]});
        if let Some(new) = new {
            params["new"] = json!(new);
        }
        let parsed: AmalgamateParams = serde_json::from_value(params).unwrap();
        assert_eq!(parsed.new, new);
    }
    assert!(serde_json::from_value::<AmalgamateParams>(json!({"path": "nut.sc", "seeds": ["Seat"], "new": "false"})).is_err());
}

#[test]
fn inspection_has_a_read_only_contract_and_reports_the_published_reply_shape() {
    use super::{InspectParams, InspectResult};
    assert_keys(input_schema_for::<InspectParams>(), &["configuration", "feature", "parameters", "path", "tag"]);
    let mut s = scene(ParamCheck::Strict);
    let before = s.doc.clone();
    let undo = s.undo.len();
    let reply = s.execute("amalgam.inspect", &json!({})).unwrap();
    let schema = output_schema_for::<InspectResult>();
    assert!(conforms(schema.as_value(), schema.as_value(), &reply));
    assert_eq!(reply, json!({"amalgams": []}));
    assert_eq!(s.doc, before);
    assert_eq!(s.undo.len(), undo);
    for p in [json!({"feature": true}), json!({"feature": []}), json!({"unknown": 1}), json!({"feature": "missing"})] {
        assert!(s.execute("amalgam.inspect", &p).is_err(), "{p}");
    }
}

#[test]
fn inspection_file_and_feature_forms_are_exclusive_and_selection_requires_a_path() {
    let cases = [
        json!({"path": "tool.sc", "feature": 1}),
        json!({"tag": "Tool"}),
        json!({"configuration": "Deep"}),
        json!({"parameters": {"Depth": "4 mm"}}),
        json!({"path": ""}),
        json!({"path": "tool.sc", "tag": ""}),
        json!({"path": "tool.sc", "configuration": true}),
    ];
    for params in cases {
        let error = |level| scene(level).execute("amalgam.inspect", &params).unwrap_err().to_string();
        assert_eq!(error(ParamCheck::Strict), error(ParamCheck::Off), "{params}");
    }
}

/// Direct face/edge picks have no allowed identity; saved and between-faces joint origins
/// remain places. Sketch curve geometry is checked by the model.
#[test]
fn amalgamate_seed_contract_only_advertises_points_circles_and_joint_origins() {
    let schema = input_schema_for::<AmalgamateParams>();
    for seed in [
        json!({"face": [1,2,3]}),
        json!({"edge": [1,2,3]}),
        json!({"point": [1,2,3]}),
        json!({"origin": [1,2,3]}),
        json!({"sketch": "Seeds", "point": "p1", "edge": [1,2,3]}),
    ] {
        let params = json!({"path": "tool.sc", "seeds": [seed]});
        assert!(!conforms(schema.as_value(), schema.as_value(), &params), "{params}");
        let error = serde_json::from_value::<AmalgamateParams>(params).unwrap_err().to_string();
        assert!(error.contains("sketch point") && error.contains("circle centre") && error.contains("joint origin"), "{error}");
    }
    for seed in [
        json!({"sketch": "Seeds", "point": "p1"}),
        json!({"sketch": "Seeds", "curve": "c1"}),
        json!({"circle": [1,2,3]}),
        json!({"faces": [[1,2,0], [1,2,10]]}),
        json!("Seat"),
        json!(27),
    ] {
        let params = json!({"path": "tool.sc", "seeds": [seed]});
        assert!(conforms(schema.as_value(), schema.as_value(), &params), "{params}");
        assert!(serde_json::from_value::<AmalgamateParams>(params).is_ok());
    }
}
>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d
