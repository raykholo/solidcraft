//! Amalgam Tag: labeling a tool design's bodies, and what the tag refuses.
use crate::Session;
use serde_json::{Value, json};
use solidcraft_doc::{AlignFrame, BodyName, FeatureKind};
use std::f64::consts::PI;

fn run(s: &mut Session, command: &str, p: Value) -> Value {
    s.execute(command, &p).unwrap_or_else(|e| panic!("{command} {p}: {e}"))
}

fn refused(s: &mut Session, p: Value) -> String {
    let features = s.doc.features.len();
    let e = match s.execute("solid.amalgam_tag", &p) {
        Ok(v) => panic!("{p} was accepted: {v}"),
        Err(e) => e.to_string(),
    };
    assert_eq!(s.doc.features.len(), features, "a refused tag leaves the timeline as it was ({p})");
    e
}

fn volume(s: &Session, body: &str) -> f64 {
    let b = s.model.state().body(body).map(|b| b.body.clone()).unwrap_or_else(|| panic!("no body {body}"));
    solidcraft_kernel::measure(&b).unwrap().volume
}

fn names(list: &[&str]) -> Vec<BodyName> {
    list.iter().map(|n| BodyName::from(*n)).collect()
}

/// A tool design: `Pocket` (20 x 20 x 6) to cut, `Boss` (10 x 10 x 12) to join, `Insert`
/// (8 x 8 x 8) to come in on its own, apart from each other.
fn tool() -> Session {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 6, "body_name": "Pocket"}));
    run(&mut s, "solid.box", json!({"length": 10, "width": 10, "height": 12, "corner": [40, 0, 0], "body_name": "Boss", "operation": "new"}));
    run(&mut s, "solid.box", json!({"length": 8, "width": 8, "height": 8, "corner": [80, 0, 0], "body_name": "Insert", "operation": "new"}));
    s
}

fn tag_of(s: &Session, id: u64) -> (Vec<BodyName>, Vec<BodyName>, Vec<BodyName>) {
    match &s.doc.feature(id).unwrap().kind {
        FeatureKind::AmalgamTag { remove, add, new, .. } => (remove.clone(), add.clone(), new.clone()),
        k => panic!("not a tag: {k:?}"),
    }
}

/// The tag records each body under its role, takes the feature's name as its own, and leaves
/// every body as it was: the same bodies, the same volumes (2,400, 1,200 and 512 mm³).
#[test]
fn a_tag_labels_bodies_and_changes_no_geometry() {
    let mut s = tool();
    let r = run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket", "add": ["Boss"], "new": ["Insert"], "name": "Hinge cup"}));
    let id = r["feature"].as_u64().unwrap();
    assert_eq!(tag_of(&s, id), (names(&["Pocket"]), names(&["Boss"]), names(&["Insert"])));
    assert_eq!(s.doc.feature(id).unwrap().name, "Hinge cup");
    assert!(s.model.result(id).unwrap().error.is_none());
    assert_eq!(s.model.state().bodies.len(), 3);
    for (body, v) in [("Pocket", 2400.0), ("Boss", 1200.0), ("Insert", 512.0)] {
        assert!((volume(&s, body) - v).abs() < 1e-6, "{body}: {} != {v}", volume(&s, body));
    }
    // A tag may use any of the roles alone, and a design may hold several tags.
    run(&mut s, "solid.amalgam_tag", json!({"new": "Insert", "name": "Insert only"}));
    assert_eq!(s.doc.features.iter().filter(|f| matches!(f.kind, FeatureKind::AmalgamTag { .. })).count(), 2);
}

/// What a tag can't use is refused, naming it, and the timeline is left as it was.
#[test]
fn a_tag_refuses_what_it_cannot_use() {
    let mut s = tool();
    assert!(refused(&mut s, json!({})).contains("tag at least one body"));
    assert!(refused(&mut s, json!({"remove": []})).contains("tag at least one body"));
    assert!(refused(&mut s, json!({"remove": "Ghost"})).contains("`Ghost`"));
    let both = refused(&mut s, json!({"remove": "Pocket", "add": "Pocket"}));
    assert!(both.contains("`Pocket` is tagged both Remove and Add"), "{both}");
    let twice = refused(&mut s, json!({"new": ["Insert", "Insert"]}));
    assert!(twice.contains("`Insert` is tagged New twice"), "{twice}");
    assert!(refused(&mut s, json!({"new": "Insert", "sea": 1})).contains("`sea`"));
    // A surface body (an open tube) can't be cut or joined, but it can come in on its own.
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Square"}));
    run(&mut s, "sketch.rectangle.two_point", json!({"p0": [120, 0], "p1": [130, 10]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.extrude", json!({"sketch": "Square", "distance": "10 mm", "name": "Tube", "body_name": "Tube"}));
    let open = refused(&mut s, json!({"remove": "Tube"}));
    assert!(open.contains("`Tube` does not enclose a volume: Remove bodies are cut"), "{open}");
    assert!(refused(&mut s, json!({"add": "Tube"})).contains("Add bodies are joined"));
    run(&mut s, "solid.amalgam_tag", json!({"new": "Tube"}));
}

/// A tagged body that is renamed keeps its role under its new name.
#[test]
fn a_tag_follows_a_renamed_body() {
    let mut s = tool();
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket", "add": "Boss"}))["feature"].as_u64().unwrap();
    run(&mut s, "body.rename", json!({"body": "Pocket", "name": "Cup bore"}));
    assert_eq!(tag_of(&s, id).0, names(&["Cup bore"]));
    assert!(s.model.result(id).unwrap().error.is_none());
}

/// A tag is saved with the design and comes back as it was.
#[test]
fn a_tag_is_saved_and_read_back() {
    let mut s = tool();
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket", "add": "Boss", "new": "Insert", "name": "Hinge cup"}))["feature"]
        .as_u64()
        .unwrap();
    let bytes = solidcraft_io::write_design(&s.doc).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("\"type\":\"amalgam_tag\"") || text.contains("\"type\": \"amalgam_tag\""), "{text}");
    let back = solidcraft_io::read_design(&bytes).unwrap();
    let f = back.feature(id).unwrap();
    assert_eq!(f.name, "Hinge cup");
    assert!(matches!(&f.kind, FeatureKind::AmalgamTag { remove, add, new, seat: None }
        if *remove == names(&["Pocket"]) && *add == names(&["Boss"]) && *new == names(&["Insert"])));
}

/// The seat is the tool's origin, a frame found on the tool design: a sketch point, or a joint
/// origin picked on a body (here the center of `Boss`'s top, at (45, 5, 12)). A seat that isn't
/// there is refused, naming it.
#[test]
fn a_tag_takes_a_seat() {
    let mut s = tool();
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Seat"}));
    run(&mut s, "sketch.point", json!({"point": [10, 10], "id": "o"}));
    run(&mut s, "sketch.finish", json!({}));
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket", "seat": {"sketch": "Seat", "point": "o"}}))["feature"].as_u64().unwrap();
    assert!(
        matches!(&s.doc.feature(id).unwrap().kind, FeatureKind::AmalgamTag { seat: Some(AlignFrame::SketchPoint { point, .. }), .. } if point == "o")
    );
    let on_face = run(&mut s, "solid.amalgam_tag", json!({"add": "Boss", "seat": {"face": [45, 5, 12]}}))["feature"].as_u64().unwrap();
    assert!(matches!(&s.doc.feature(on_face).unwrap().kind, FeatureKind::AmalgamTag { seat: Some(AlignFrame::Origin { .. }), .. }));
    assert!(s.model.result(on_face).unwrap().error.is_none());
    let missing = refused(&mut s, json!({"remove": "Pocket", "seat": {"sketch": "Seat", "point": "nowhere"}}));
    assert!(missing.contains("nowhere"), "{missing}");
}

/// Editing uses the same role and seat checks as creating a tag, before it changes the
/// timeline. A valid role edit leaves the box volumes 20*20*6 and 10*10*12 unchanged.
#[test]
fn a_tag_edit_checks_roles_and_seat_before_it_changes_the_timeline() {
    let mut s = tool();
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket"}))["feature"].as_u64().unwrap();
    for (set, reason) in [
        (json!({"remove": []}), "tags no body"),
        (json!({"add": ["Pocket"]}), "both Remove and Add"),
        (json!({"remove": ["Ghost"]}), "Ghost"),
        (json!({"seat": {"type": "sketch_point", "sketch": 999999, "point": "missing"}}), "seat"),
    ] {
        let before = s.doc.to_json();
        let error = s.execute("timeline.edit", &json!({"feature": id, "set": set})).unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
        assert_eq!(s.doc.to_json(), before, "a refused edit changes nothing");
    }
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"remove": [], "add": ["Boss"]}}));
    assert_eq!(tag_of(&s, id), (Vec::new(), names(&["Boss"]), Vec::new()));
    assert!(s.model.result(id).unwrap().error.is_none());
    assert!((volume(&s, "Pocket") - 2400.0).abs() < 1e-6);
    assert!((volume(&s, "Boss") - 1200.0).abs() < 1e-6);
}

<<<<<<< HEAD
/// A seat on another component is refused in an edit as it is in a new tag, for a sketch point
/// and for a joint origin.
#[test]
fn a_tag_edit_refuses_a_seat_on_another_component() {
    let mut s = tool();
    run(&mut s, "component.create", json!({"name": "Other"}));
    let occurrence = s.doc.occurrences.last().unwrap().id;
    let sketch = run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Away"}))["sketch"].as_u64().unwrap();
    run(&mut s, "sketch.point", json!({"point": [10, 10], "id": "o"}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "component.activate", json!({"component": "root"}));
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket"}))["feature"].as_u64().unwrap();
    let snap = solidcraft_doc::joints::Snap::Point { slot_faces: None, point: cad_values::Vec3::ZERO, z: None, x: None };
    let origin = Box::new(solidcraft_doc::joints::JointOrigin::new(occurrence, snap));
    for seat in [AlignFrame::SketchPoint { sketch: solidcraft_doc::SketchId(sketch), point: "o".into() }, AlignFrame::Origin { origin }] {
        let before = s.doc.to_json();
        let error = s.execute("timeline.edit", &json!({"feature": id, "set": {"seat": seat}})).unwrap_err().to_string();
        assert!(error.contains("another component"), "{error}");
        assert_eq!(s.doc.to_json(), before, "a refused edit changes nothing");
    }
}

/// A body name with spaces around it is found, as in every command that names bodies.
#[test]
fn a_tag_finds_a_body_named_with_spaces_around_it() {
    let mut s = tool();
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": " Pocket", "add": ["Boss "], "new": " Insert "}))["feature"].as_u64().unwrap();
    assert_eq!(tag_of(&s, id), (names(&["Pocket"]), names(&["Boss"]), names(&["Insert"])));
}

||||||| merged common ancestors
=======
/// A seat on another component is refused in an edit as it is in a new tag, for a sketch point
/// and for a joint origin.
#[test]
fn a_tag_edit_refuses_a_seat_on_another_component() {
    let mut s = tool();
    run(&mut s, "component.create", json!({"name": "Other"}));
    let occurrence = s.doc.occurrences.last().unwrap().id;
    let sketch = run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Away"}))["sketch"].as_u64().unwrap();
    run(&mut s, "sketch.point", json!({"point": [10, 10], "id": "o"}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "component.activate", json!({"component": "root"}));
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket"}))["feature"].as_u64().unwrap();
    let snap = solidcraft_doc::joints::Snap::Point { point: cad_values::Vec3::ZERO, z: None, x: None };
    let origin = Box::new(solidcraft_doc::joints::JointOrigin::new(occurrence, snap));
    for seat in [AlignFrame::SketchPoint { sketch: solidcraft_doc::SketchId(sketch), point: "o".into() }, AlignFrame::Origin { origin }] {
        let before = s.doc.to_json();
        let error = s.execute("timeline.edit", &json!({"feature": id, "set": {"seat": seat}})).unwrap_err().to_string();
        assert!(error.contains("another component"), "{error}");
        assert_eq!(s.doc.to_json(), before, "a refused edit changes nothing");
    }
}

/// A body name with spaces around it is found, as in every command that names bodies.
#[test]
fn a_tag_finds_a_body_named_with_spaces_around_it() {
    let mut s = tool();
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": " Pocket", "add": ["Boss "], "new": " Insert "}))["feature"].as_u64().unwrap();
    assert_eq!(tag_of(&s, id), (names(&["Pocket"]), names(&["Boss"]), names(&["Insert"])));
}

>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d
/// A file whose tagged body has gone still loads, and its tag names the missing body when
/// rebuilt. Loading a broken reference never silently tags another body.
#[test]
fn a_tag_reports_a_body_missing_from_a_saved_design() {
    let mut s = tool();
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket"}))["feature"].as_u64().unwrap();
    let mut saved: Value = serde_json::from_str(&s.doc.to_json()).unwrap();
    let tag = saved["features"].as_array_mut().unwrap().iter_mut().find(|f| f["id"] == id).unwrap();
    tag["remove"] = json!(["Lost pocket"]);
    *s.doc_mut() = solidcraft_doc::Document::from_json(&serde_json::to_string(&saved).unwrap()).unwrap();
    s.refresh();
    let error = s.model.result(id).unwrap().error.as_ref().unwrap().to_string();
    assert!(error.contains("Lost pocket"), "{error}");
}

/// The additive tag format does not change an existing design's feature definitions. The
/// independent 7*11*3 mm box still encloses 231 mm³ after writing and opening it.
#[test]
fn a_design_without_a_tag_keeps_its_features_when_saved_and_opened() {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 7, "width": 11, "height": 3, "body_name": "Plate"}));
    let before: Value = serde_json::from_str(&s.doc.to_json()).unwrap();
    let bytes = solidcraft_io::write_design(&s.doc).unwrap();
    let doc = solidcraft_io::read_design(&bytes).unwrap();
    let after: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(before["features"], after["features"]);
    assert!(!doc.features.iter().any(|f| matches!(f.kind, FeatureKind::AmalgamTag { .. })));
    *s.doc_mut() = doc;
    s.refresh();
    assert!((volume(&s, "Plate") - 231.0).abs() < 1e-6);
}
<<<<<<< HEAD

// ---- Placing a tool (solid.amalgamate) ----

/// A tool design saved at `path`: `Pocket`, a cylinder r6 from z -4 to 0 (cut), and `Boss`, a
/// cylinder r3 from z -4 to 6 standing in it (joined), tagged `Cup`; `Post`, a cylinder r2 from
/// z 2 to 7 (joined, clear of the surface), tagged `Stud`; and `Notch`, a 4 mm cube at
/// x 10..14, y -2..2, z -4..0, tagged `Notch` (cut only, off to one side, so turns show).
fn tool_design(path: &str) {
    let mut s = Session::default();
    run(&mut s, "solid.cylinder", json!({"base": [0, 0, -4], "radius": 6, "height": 4, "body_name": "Pocket"}));
    run(&mut s, "solid.cylinder", json!({"base": [0, 0, -4], "radius": 3, "height": 10, "body_name": "Boss", "operation": "new"}));
    run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket", "add": "Boss", "name": "Cup"}));
    run(&mut s, "solid.cylinder", json!({"base": [30, 0, 2], "radius": 2, "height": 5, "body_name": "Post", "operation": "new"}));
    run(&mut s, "solid.amalgam_tag", json!({"add": "Post", "name": "Stud"}));
    run(&mut s, "solid.box", json!({"length": 4, "width": 4, "height": 4, "corner": [10, -2, -4], "body_name": "Notch", "operation": "new"}));
    run(&mut s, "solid.amalgam_tag", json!({"remove": "Notch", "name": "Notch"}));
    run(&mut s, "file.save", json!({"path": path}));
}

/// Sketch `Seeds` on the plane z = 10 with a point at each of `points` (id, x, y).
fn seeds(s: &mut Session, points: &[(&str, f64, f64)]) {
    run(s, "sketch.create", json!({"plane": {"origin": [0, 0, 10], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "Seeds"}));
    for (id, x, y) in points {
        run(s, "sketch.point", json!({"point": [x, y], "id": id}));
    }
    run(s, "sketch.finish", json!({}));
}

/// A 100 x 100 x 10 `Plate` and seed points `a` at (25, 25) and `b` at (75, 75) on its top.
fn target() -> Session {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 100, "width": 100, "height": 10, "body_name": "Plate"}));
    seeds(&mut s, &[("a", 25.0, 25.0), ("b", 75.0, 75.0)]);
    s
}

fn seed(point: &str) -> Value {
    json!({"sketch": "Seeds", "point": point})
}

fn bodies(s: &Session) -> Vec<String> {
    s.model.state().bodies.iter().map(|b| b.name.clone()).collect()
}

/// At each seed the pocket (r6, 4 deep: 144π) is cut first, then the boss (r3, 10 tall: 90π)
/// joined standing on the pocket's floor: the plate loses 54π a seed and stays one body. Joined
/// first, the boss's foot would be cut away with the pocket and the rest float free.
#[test]
fn amalgamate_cuts_then_joins_at_every_seed() {
    let dir = crate::tests::Folder::new("amalgamate-cup");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let p = json!({"path": file, "tag": "Cup", "seeds": [seed("a"), seed("b")], "remove_from": "Plate", "add_to": "Plate"});
    let id = run(&mut s, "solid.amalgamate", p)["feature"].as_u64().unwrap();
    assert!(s.model.result(id).unwrap().error.is_none());
    assert_eq!(bodies(&s), ["Plate"]);
    let want = 100_000.0 - 2.0 * 54.0 * PI;
    assert!((volume(&s, "Plate") - want).abs() < 1e-3, "{} != {want}", volume(&s, "Plate"));
    // The tool is kept in the design: it builds the same without the tool's file.
    drop(dir);
    let doc = solidcraft_io::read_design(&solidcraft_io::write_design(&s.doc).unwrap()).unwrap();
    let opened = Session::opened(doc, None);
    assert!((volume(&opened, "Plate") - want).abs() < 1e-3);
}

/// An Add copy that touches none of the bodies named for it is not refused: it comes in as a
/// body of its own, as a join with a tool apart from its target makes it. `Post` (r2, 5 tall:
/// 20π) floats 2 mm above the plate at `a`; the plate keeps its 100,000 mm³.
#[test]
fn an_add_copy_that_touches_nothing_comes_in_on_its_own() {
    let dir = crate::tests::Folder::new("amalgamate-apart");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let id =
        run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Stud", "seeds": [seed("a")], "add_to": "Plate"}))["feature"].as_u64().unwrap();
    assert!(s.model.result(id).unwrap().error.is_none());
    let names = bodies(&s);
    assert_eq!(names.len(), 2, "{names:?}");
    assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
    let post = names.iter().find(|n| *n != "Plate").unwrap();
    assert!((volume(&s, post) - 20.0 * PI).abs() < 1e-6, "{}", volume(&s, post));
}

/// Quarter turns and the flip apply to every copy alike. The notch sits 10..14 mm along the
/// tool's x: unturned it cuts `East` (x 56..70), a quarter turn puts it along y into `North`
/// (y 56..70), and turned over it is above both (64 mm³ each time it cuts).
#[test]
fn turns_and_flip_turn_every_copy() {
    let dir = crate::tests::Folder::new("amalgamate-turns");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let place = |turns: u32, flip: bool| {
        let mut s = Session::default();
        run(&mut s, "solid.box", json!({"length": 14, "width": 10, "height": 10, "corner": [56, 44, 0], "body_name": "East"}));
        run(&mut s, "solid.box", json!({"length": 10, "width": 14, "height": 10, "corner": [44, 56, 0], "body_name": "North", "operation": "new"}));
        seeds(&mut s, &[("c", 50.0, 50.0)]);
        let p = json!({"path": file, "tag": "Notch", "seeds": [seed("c")], "turns": turns, "flip": flip, "remove_from": ["East", "North"]});
        run(&mut s, "solid.amalgamate", p);
        (volume(&s, "East") - 1400.0, volume(&s, "North") - 1400.0)
    };
    // Each target is 14*10*10 = 1400 mm³; the 4³ notch removes 64 only
    // when it lies over that target. Flipping puts it entirely above z10.
    for (turns, flip, expected) in [
        (0, false, (-64.0, 0.0)),
        (1, false, (0.0, -64.0)),
        (2, false, (0.0, 0.0)),
        (3, false, (0.0, 0.0)),
        (0, true, (0.0, 0.0)),
        (1, true, (0.0, 0.0)),
        (2, true, (0.0, 0.0)),
        (3, true, (0.0, 0.0)),
    ] {
        let got = place(turns, flip);
        assert!((got.0 - expected.0).abs() < 1e-6 && (got.1 - expected.1).abs() < 1e-6, "{turns}, {flip}: {got:?}");
    }
}

/// Each copy's faces are named after its seed: the names at `b` are the same whether or not
/// there is a copy at `a`, and no name is shared between the two copies.
#[test]
fn copies_are_named_after_their_seeds() {
    let dir = crate::tests::Folder::new("amalgamate-names");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let names = |at: Vec<Value>| {
        let mut s = target();
        run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Cup", "seeds": at, "remove_from": "Plate", "add_to": "Plate"}));
        let st = s.model.state();
        let plate = st.body("Plate").unwrap();
        let mut placed: Vec<String> = solidcraft_doc::naming::face_names(plate).iter().filter(|n| n.contains(":at:")).cloned().collect();
        placed.sort();
        placed
    };
    let both = names(vec![seed("a"), seed("b")]);
    let only_b = names(vec![seed("b")]);
    assert!(!only_b.is_empty());
    assert!(only_b.iter().all(|n| both.contains(n)), "{only_b:?} not all in {both:?}");
    let mut unique = both.clone();
    unique.dedup();
    assert_eq!(unique.len(), both.len(), "{both:?}");
    assert_eq!(both.len(), 2 * only_b.len());
}

/// Face identities need no geometry: numbered aliases at one seed belong to one tool
/// body, while carried face names stay unchanged. Reordering either list changes none.
#[test]
fn copy_face_aliases_distinguish_tool_bodies_even_without_carried_names() {
    use solidcraft_doc::amalgam::copy_roles;
    let first = copy_roles("seed:b", "First", &[], 6);
    let second = copy_roles("seed:b", "Second", &[], 6);
    assert!(first.iter().flatten().all(|name| !second.iter().flatten().any(|other| other == name)));
    let carried = vec!["First:top".into()];
    let named = copy_roles("seed:b", "First", &carried, 6);
    assert_eq!(named[0][1], first[0][0]);
    assert!(named[0][0].contains(":link:"));
    let other_seed = copy_roles("seed:a", "First", &[], 6);
    assert!(first.iter().flatten().all(|name| !other_seed.iter().flatten().any(|other| other == name)));
    assert_eq!(copy_roles("seed:b", "First", &[], 6), first);
}

/// What Amalgamate can't place is refused, naming it: a role without its targets (never
/// skipped), targets for a role the tool hasn't, a seed found by nothing named, the same seed
/// twice, a tag that isn't there and a design with no tag.
#[test]
fn amalgamate_refuses_what_it_cannot_place() {
    let dir = crate::tests::Folder::new("amalgamate-refusals");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let plain = dir.path("plain.sc");
    let mut p = Session::default();
    run(&mut p, "solid.box", json!({"length": 5, "width": 5, "height": 5}));
    run(&mut p, "file.save", json!({"path": plain}));
    let mut s = target();
    let mut refused = |p: Value| {
        let before = s.doc.to_json();
        let e = s.execute("solid.amalgamate", &p).err().unwrap_or_else(|| panic!("{p} was accepted")).to_string();
        assert_eq!(s.doc.to_json(), before, "{p}");
        // A refusal leaves the original 100*100*10 plate unchanged.
        assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
        e
    };
    let skip = refused(json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "add_to": "Plate"}));
    assert!(skip.contains("the tool has Remove bodies: name the bodies they are cut from in `remove_from`"), "{skip}");
    let skip_add = refused(json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate"}));
    assert!(skip_add.contains("the tool has Add bodies: name the bodies they are joined into in `add_to`"), "{skip_add}");
    let extra = refused(json!({"path": file, "tag": "Notch", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}));
    assert!(extra.contains("the tool has no Add bodies: leave `add_to` out"), "{extra}");
    let bare = refused(json!({"path": file, "seeds": [{"point": [50, 50, 10]}], "remove_from": "Plate"}));
    assert!(bare.contains("a bare point is not a seed"), "{bare}");
    let twice = refused(json!({"path": file, "seeds": [seed("a"), seed("a")], "remove_from": "Plate"}));
    assert!(twice.contains("`seeds[1]` is at the same place as an earlier seed"), "{twice}");
    let missing = refused(json!({"path": file, "tag": "Hinge", "seeds": [seed("a")], "remove_from": "Plate"}));
    assert!(missing.contains("no Amalgam Tag named `Hinge` (it has `Cup`, `Stud`, `Notch`)"), "{missing}");
    assert!(refused(json!({"path": plain, "seeds": [seed("a")], "remove_from": "Plate"})).contains("has no Amalgam Tag"));
    assert!(refused(json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate", "turns": 4})).contains("turns"));
}

/// A direct face/edge pick has no allowed place identity. A circle centre at (25,25,10)
/// is the same place as sketch point a: the cup removes 144π and adds 90π mm³ there.
#[test]
fn amalgamate_refuses_direct_faces_and_edges_but_builds_at_circle_centres() {
    let dir = crate::tests::Folder::new("amalgamate-place-kinds");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    for place in [json!({"face": [50,50,10]}), json!({"edge": [0,50,10]})] {
        let before = s.doc.to_json();
        let error = s
            .execute("solid.amalgamate", &json!({"path": file, "tag": "Cup", "seeds": [place], "remove_from": "Plate", "add_to": "Plate"}))
            .unwrap_err()
            .to_string();
        assert!(error.contains("sketch point") && error.contains("circle centre") && error.contains("joint origin"), "{error}");
        assert_eq!(s.doc.to_json(), before);
        assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
    }
    run(&mut s, "sketch.create", json!({"plane": {"origin": [0,0,10], "x_dir": [1,0,0], "y_dir": [0,1,0]}, "name": "Round place"}));
    run(&mut s, "sketch.circle.center", json!({"center": [25,25], "radius": 2}));
    run(&mut s, "sketch.finish", json!({}));
    run(
        &mut s,
        "solid.amalgamate",
        json!({"path": file, "tag": "Cup", "seeds": [{"sketch": "Round place", "curve": "c1"}], "remove_from": "Plate", "add_to": "Plate"}),
    );
    assert!((volume(&s, "Plate") - (100_000.0 - 54.0 * PI)).abs() < 1e-3);
    assert!(s.model.results.iter().all(|r| r.error.is_none()));
}

#[test]
fn amalgamate_refuses_bad_sources_without_changing_the_timeline() {
    let dir = crate::tests::Folder::new("amalgamate-sources");
    let broken = dir.path("broken.sc");
    std::fs::write(&broken, b"not a design").unwrap();
    let missing = dir.path("missing.sc");
    let new_tool = dir.path("new.sc");
    let mut tool = Session::default();
    run(&mut tool, "solid.box", json!({"length": 9, "width": 5, "height": 3, "body_name": "New insert"}));
    run(&mut tool, "solid.amalgam_tag", json!({"new": "New insert"}));
    run(&mut tool, "file.save", json!({"path": new_tool}));
    let mut s = target();
    for (path, reason) in [(broken, ""), (missing, ""), (new_tool, "New bodies")] {
        let before = s.doc.to_json();
        let error = s.execute("solid.amalgamate", &json!({"path": path, "seeds": [seed("a")]})).unwrap_err().to_string();
        assert!(!error.is_empty() && error.contains(reason), "{error}");
        assert_eq!(s.doc.to_json(), before);
    }
}

#[test]
fn pattern_and_mirror_refuse_amalgamate_features_with_a_reason() {
    let dir = crate::tests::Folder::new("amalgamate-repeat");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    for (command, params) in [
        ("solid.pattern.rectangular", json!({"features": [id], "dir1": [1,0,0], "count1": 2, "spacing1": 13})),
        ("solid.mirror", json!({"features": [id], "plane": "YZ"})),
    ] {
        let before = s.doc.to_json();
        let error = s.execute(command, &params).unwrap_err().to_string();
        assert!(error.contains("Amalgamate") && error.contains("seeds"), "{error}");
        assert_eq!(s.doc.to_json(), before);
    }
}

/// The file may change while an already placed tool remains frozen. The old cup still
/// removes 54π mm³, even after replacing its file with an unrelated 9*5*3 mm³ New tool.
#[test]
fn editing_a_tool_file_does_not_change_existing_amalgamates_on_rebuild() {
    let dir = crate::tests::Folder::new("amalgamate-frozen");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}));
    let mut changed = Session::default();
    run(&mut changed, "solid.box", json!({"length":9,"width":5,"height":3,"body_name":"New insert"}));
    run(&mut changed, "solid.amalgam_tag", json!({"new":"New insert"}));
    run(&mut changed, "file.save", json!({"path":file}));
    let reopened = Session::opened(solidcraft_io::read_design(&solidcraft_io::write_design(&s.doc).unwrap()).unwrap(), None);
    assert!((volume(&reopened, "Plate") - (100_000.0 - 54.0 * PI)).abs() < 1e-3);
}

/// A saved joint origin is followed by id. Changing its point moves the 20π mm³ free post
/// by 13 mm in x, retaining the copy's names. A sketch origin and a between-faces origin
/// are both resolvable seeds, rather than coordinates frozen at creation.
#[test]
fn amalgamate_follows_saved_origins_and_accepts_between_faces() {
    let dir = crate::tests::Folder::new("amalgamate-origin-seeds");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let origin = run(&mut s, "joint.origin", json!({"sketch":"Seeds","point":"a","name":"Seat"}))["id"].as_u64().unwrap();
    let id = run(&mut s, "solid.amalgamate", json!({"path":file,"tag":"Stud","seeds":["Seat"],"add_to":"Plate"}))["feature"].as_u64().unwrap();
    assert!(s.model.result(id).unwrap().error.is_none());
    // Detached Add material is split from the join target: it keeps that body's
    // producing feature and frame, so select the free post rather than its producer.
    let copy = s.model.state().bodies.iter().find(|b| b.name != "Plate").unwrap().clone();
    assert!((volume(&s, &copy.name) - 20.0 * PI).abs() < 1e-6);
    let old = solidcraft_doc::naming::face_names(&copy).as_ref().clone();
    let old_bounds = solidcraft_kernel::measure(&copy.body).unwrap().bbox;
    let named = s.doc_mut().assembly.origins.iter_mut().find(|o| o.id == origin).unwrap();
    named.name = "Moved seat".into();
    named.origin.snap = solidcraft_doc::joints::Snap::Point {
        slot_faces: None,
        point: cad_values::Vec3::new(38.0, 25.0, 10.0),
        z: Some(cad_values::Vec3::Z),
        x: Some(cad_values::Vec3::X),
    };
    s.refresh();
    let moved = s.model.state().bodies.iter().find(|b| b.name != "Plate").unwrap().clone();
    assert_eq!(solidcraft_doc::naming::face_names(&moved).as_ref(), &old);
    let new_bounds = solidcraft_kernel::measure(&moved.body).unwrap().bbox;
    assert!((new_bounds.min.x - old_bounds.min.x - 13.0).abs() < 1e-6);
    let mid = run(&mut s, "joint.origin", json!({"name":"Mid","faces":[[80,20,0],[80,20,10]]}))["id"].as_u64().unwrap();
    run(&mut s, "solid.amalgamate", json!({"path":file,"tag":"Notch","seeds":[mid],"remove_from":"Plate"}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()));
}

/// The tool links a middle design, which links a 7 x 5 x 3 cutter. Both links omit their
/// bodies when saved, so placement must read the complete chain. Its translations (11,0,0)
/// and (0,7,0), followed by seed (25,25,10), put the cutter at x32.5..39.5,
/// y29.5..34.5, z7..10. The 9 x 7 x 10 target loses exactly 7*5*3=105 mm³.
#[test]
fn amalgamate_reads_a_tools_nested_links_and_their_placements() {
    let dir = crate::tests::Folder::new("amalgamate-nested-links");
    let leaf_file = dir.path("leaf.sc");
    let middle_file = dir.path("middle.sc");
    let tool_file = dir.path("tool.sc");
    let mut leaf = Session::default();
    run(&mut leaf, "solid.box", json!({"length": 7, "width": 5, "height": 3, "corner": [-3.5, -2.5, -3], "body_name": "Cutter"}));
    run(&mut leaf, "file.save", json!({"path": leaf_file}));
    let mut middle = Session::default();
    run(&mut middle, "component.insert_design", json!({"path": leaf_file, "name": "Inner", "translate": [11, 0, 0]}));
    run(&mut middle, "file.save", json!({"path": middle_file, "linked_bodies": false}));
    let mut tool = Session::default();
    run(&mut tool, "component.insert_design", json!({"path": middle_file, "name": "Middle", "translate": [0, 7, 0]}));
    let cutter = tool.model.state().bodies.first().unwrap().name.clone();
    run(&mut tool, "solid.amalgam_tag", json!({"remove": cutter, "name": "Nested cutter"}));
    run(&mut tool, "file.save", json!({"path": tool_file, "linked_bodies": false}));

    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 9, "width": 7, "height": 10, "corner": [31.5, 28.5, 0], "body_name": "Plate"}));
    seeds(&mut s, &[("a", 25.0, 25.0)]);
    run(&mut s, "solid.amalgamate", json!({"path": tool_file, "seeds": [seed("a")], "remove_from": "Plate"}));
    assert!((volume(&s, "Plate") - (9.0 * 7.0 * 10.0 - 105.0)).abs() < 1e-6);
    assert!(s.model.results.iter().all(|result| result.error.is_none()));
}

/// The source's saved row cuts 7*5*3=105 mm³; its Deep row cuts 7*5*6=210 mm³.
/// Selecting the row by either its name or its id builds the same tool and keeps the
/// stable row identity. Reading the selected tool never changes the saved source.
#[test]
fn amalgamate_uses_the_tools_configuration_by_name_or_id() {
    let dir = crate::tests::Folder::new("amalgamate-configured-tool");
    let file = dir.path("tool.sc");
    let mut tool = Session::default();
    run(&mut tool, "parameters.add", json!({"name": "Depth", "expression": "3 mm"}));
    run(&mut tool, "solid.box", json!({"length": 7, "width": 5, "height": "Depth", "corner": [-3.5, -2.5, "-Depth"], "body_name": "Cutter"}));
    run(&mut tool, "solid.amalgam_tag", json!({"remove": "Cutter"}));
    run(&mut tool, "config.configure", json!({"params": ["Depth"]}));
    run(&mut tool, "config.row", json!({"name": "Default", "rename": "Shallow"}));
    run(&mut tool, "config.row", json!({"name": "Deep", "values": {"Depth": "6 mm"}}));
    run(&mut tool, "config.activate", json!({"row": "Shallow"}));
    run(&mut tool, "file.save", json!({"path": file}));
    let row = tool.doc.configs.rows.iter().find(|row| row.name == "Deep").unwrap().id;
    let identity = tool.doc.configs.row_identity(row);
    let original = std::fs::read(&file).unwrap();
    for (selection, removed, expected_row) in [(None, 105.0, None), (Some(json!("Deep")), 210.0, Some(row)), (Some(json!(row)), 210.0, Some(row))] {
        let mut s = target();
        let mut params = json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate"});
        if let Some(selection) = selection {
            params["configuration"] = selection;
        }
        let id = run(&mut s, "solid.amalgamate", params)["feature"].as_u64().unwrap();
        assert!((volume(&s, "Plate") - (100_000.0 - removed)).abs() < 1e-6);
        let FeatureKind::Amalgamate { tool, .. } = &s.doc.feature(id).unwrap().kind else { panic!("not an Amalgamate") };
        assert_eq!(tool.source.configuration, expected_row);
        assert_eq!(tool.source.configuration_identity, expected_row.and(identity));
    }
    assert_eq!(std::fs::read(&file).unwrap(), original);
    let mut s = target();
    let before = s.doc.to_json();
    let error = s
        .execute("solid.amalgamate", &json!({"path": file, "configuration": "Unknown", "seeds": [seed("a")], "remove_from": "Plate"}))
        .unwrap_err()
        .to_string();
    assert!(error.contains("Unknown") && error.contains("configuration"), "{error}");
    assert_eq!(s.doc.to_json(), before);
}

/// The source tool links the destination design. Placing it there would close a circle,
/// even though both files separately open and the tool has a usable tag. The same common
/// link reader also refuses using the destination file itself as a tool.
#[test]
fn amalgamate_refuses_direct_and_nested_link_circles_without_changing_the_timeline() {
    let dir = crate::tests::Folder::new("amalgamate-link-circles");
    let destination = dir.path("destination.sc");
    let tool_file = dir.path("tool.sc");
    let mut s = target();
    run(&mut s, "file.save", json!({"path": destination}));
    let mut tool = Session::default();
    run(&mut tool, "component.insert_design", json!({"path": destination, "name": "Destination"}));
    run(&mut tool, "solid.box", json!({"length": 7, "width": 5, "height": 3, "corner": [-3.5, -2.5, -3], "body_name": "Cutter", "operation": "new"}));
    run(&mut tool, "solid.amalgam_tag", json!({"remove": "Cutter"}));
    run(&mut tool, "file.save", json!({"path": tool_file}));
    for file in [&destination, &tool_file] {
        let before = s.doc.to_json();
        let error = s.execute("solid.amalgamate", &json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate"})).unwrap_err();
        assert!(matches!(&error, crate::EngineError::LinkCycle { .. }), "{error}");
        assert_eq!(s.doc.to_json(), before);
    }
}

/// One 4*4*4 cutter spans z6..10. It cuts 4*4*1 = 16 mm³ from the lower
/// 20*20*7 target and 4*4*2 = 32 mm³ from the upper 20*20*2 target (z8..10).
/// The third, unselected 20*20*2 body at z11 stays at 800 mm³.
#[test]
fn one_remove_copy_cuts_each_of_two_targets_and_leaves_the_other_body_alone() {
    let dir = crate::tests::Folder::new("amalgamate-two-targets");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 7, "body_name": "Lower"}));
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 2, "corner": [0, 0, 8], "body_name": "Upper", "operation": "new"}));
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 2, "corner": [0, 0, 11], "body_name": "Other", "operation": "new"}));
    seeds(&mut s, &[("a", 0.0, 10.0)]);
    run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("a")], "remove_from": ["Lower", "Upper"]}));
    for (name, expected) in [("Lower", 2800.0 - 16.0), ("Upper", 800.0 - 32.0), ("Other", 800.0)] {
        assert!((volume(&s, name) - expected).abs() < 1e-6, "{name}: {}", volume(&s, name));
    }
    assert_eq!(bodies(&s), ["Lower", "Upper", "Other"]);
    assert!(s.model.results.iter().all(|r| r.error.is_none()));
}

/// Moving just sketch point a by (13,0) moves its 4³ = 64 mm³ pocket by 13 mm,
/// retaining its face names and the 100000-64 mm³ plate volume. The before/after
/// states have the same pocket depth and width, with x35..39 becoming x48..52.
#[test]
fn an_amalgamate_copy_follows_its_sketch_point_without_renaming_its_faces() {
    let dir = crate::tests::Folder::new("amalgamate-moving-sketch");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("a")], "remove_from": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    let old = s.model.state().body("Plate").unwrap().clone();
    let old_faces = solidcraft_doc::naming::face_names(&old);
    assert!((volume(&s, "Plate") - 99936.0).abs() < 1e-6);
    run(&mut s, "sketch.edit", json!({"sketch": "Seeds"}));
    run(&mut s, "sketch.move", json!({"entities": ["a"], "translate": [13, 0]}));
    run(&mut s, "sketch.finish", json!({}));
    assert!(s.model.result(id).unwrap().error.is_none());
    let state = s.model.state();
    let moved = state.body("Plate").unwrap();
    let new_faces = solidcraft_doc::naming::face_names(moved);
    let old_names: Vec<_> = old_faces.iter().filter(|name| name.contains(":at:")).collect();
    let new_names: Vec<_> = new_faces.iter().filter(|name| name.contains(":at:")).collect();
    assert!(!old_names.is_empty());
    assert_eq!(old_names.len(), new_names.len());
    assert!(old_names.iter().all(|name| new_names.contains(name)));
    let bounds = |body: &solidcraft_doc::ModelBody, faces: &[String]| {
        body.body
            .faces(1e-4)
            .unwrap()
            .into_iter()
            .filter(|face| faces[face.index].contains(":at:"))
            .map(|face| face.centroid.x)
            .fold(f64::INFINITY, f64::min)
    };
    assert!((bounds(moved, &new_faces) - bounds(&old, &old_faces) - 13.0).abs() < 1e-6);
    assert!((volume(&s, "Plate") - 99936.0).abs() < 1e-6);
}

/// Each pocket removes 4³ = 64 mm³. A radius 1 fillet on one vertical concave
/// pocket corner restores (1² - pi*1²/4)*4 = 4-pi mm³. Inserting a before b
/// therefore changes 100000-64+(4-pi) to 100000-128+(4-pi), with b's round intact.
#[test]
fn inserting_an_earlier_seed_keeps_a_later_fillet_on_the_second_copy() {
    let dir = crate::tests::Folder::new("amalgamate-insert-seed");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("b")], "remove_from": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    let round = run(&mut s, "solid.fillet", json!({"body": "Plate", "edges": [[85, 73, 8]], "radius": 1}))["feature"].as_u64().unwrap();
    let edges = s.doc.feature(round).unwrap().edge_names.clone();
    assert!(edges.iter().all(|name| !name.is_empty()));
    assert!((volume(&s, "Plate") - (100_000.0 - 64.0 + 4.0 - PI)).abs() < 1e-3);
    let FeatureKind::Amalgamate { seeds, .. } = &s.doc.feature(id).unwrap().kind else { panic!("not an Amalgamate") };
    let mut places = seeds.clone();
    let sketch = s.doc.features.iter().find(|f| f.name == "Seeds").unwrap().id;
    places.insert(
        0,
        solidcraft_doc::amalgam::AmalgamSeed::Frame {
            frame: AlignFrame::SketchPoint { sketch: solidcraft_doc::SketchId(sketch), point: "a".into() },
            name: String::new(),
        },
    );
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"seeds": places}}));
    assert!(s.model.result(round).unwrap().error.is_none(), "{:?}", s.model.result(round).unwrap());
    assert_eq!(s.doc.feature(round).unwrap().edge_names, edges);
    assert!((volume(&s, "Plate") - (100_000.0 - 128.0 + 4.0 - PI)).abs() < 1e-3);
    // The same named edge and both pockets survive saving and reopening.
    let reopened = Session::opened(solidcraft_io::read_design(&solidcraft_io::write_design(&s.doc).unwrap()).unwrap(), None);
    assert!(reopened.model.result(round).unwrap().error.is_none());
    assert!((volume(&reopened, "Plate") - (100_000.0 - 128.0 + 4.0 - PI)).abs() < 1e-3);
}

/// One cutter with a 7 x 5 footprint and a configurable depth, constrained to 2..9 mm.
/// The saved row is 3 mm deep and the other row is 7 mm, so explicit values must override
/// the selected row rather than being overwritten when that row is activated.
fn sized_amalgam_tool(path: &str) -> Session {
    let mut tool = Session::default();
    run(&mut tool, "parameters.add", json!({"name": "Depth", "expression": "3 mm"}));
    run(
        &mut tool,
        "solid.box",
        json!({"length": 7, "width": 5, "height": "Depth", "corner": [-3.5, -2.5, "-Depth"], "body_name": "Cutter", "name": "Cutter blank"}),
    );
    run(&mut tool, "solid.amalgam_tag", json!({"remove": "Cutter", "name": "Sized cutter"}));
    run(&mut tool, "config.configure", json!({"params": ["Depth"]}));
    run(&mut tool, "config.row", json!({"name": "Default", "rename": "Shallow"}));
    run(&mut tool, "config.row", json!({"name": "Deep", "values": {"Depth": "7 mm"}}));
    run(
        &mut tool,
        "config.rule",
        json!({"rule": {"id": "depth-range", "name": "Cutter depth range", "condition": {"type": "always"}, "effect": {"type": "parameter_range", "parameter": "Depth", "minimum": "2 mm", "maximum": "9 mm"}}}),
    );
    run(&mut tool, "config.activate", json!({"row": "Shallow"}));
    run(&mut tool, "file.save", json!({"path": path}));
    tool
}

fn saved_amalgam_parameters(s: &Session, id: u64) -> std::collections::BTreeMap<String, String> {
    match &s.doc.feature(id).unwrap().kind {
        FeatureKind::Amalgamate { tool, .. } => tool.source.parameters.clone(),
        _ => panic!("not an Amalgamate"),
    }
}

/// The two non-overlapping cutters remove 7*5*4=140 and 7*5*6=210 mm³ from a
/// 100,000 mm³ plate. Both override the selected 7 mm row, keep their distinct values,
/// and rebuild to the same 99,650 mm³ after saving and opening without the source file.
#[test]
fn amalgamates_keep_distinct_parameter_values_on_top_of_a_configuration_after_reopening() {
    let dir = crate::tests::Folder::new("amalgamate-two-sizes");
    let file = dir.path("tool.sc");
    let tool = sized_amalgam_tool(&file);
    let row = tool.doc.configs.rows.iter().find(|row| row.name == "Deep").unwrap().id;
    let mut s = target();
    let first = run(
        &mut s,
        "solid.amalgamate",
        json!({"path": file, "configuration": "Deep", "parameters": {"Depth": 4}, "seeds": [seed("a")], "remove_from": "Plate"}),
    )["feature"]
        .as_u64()
        .unwrap();
    let second = run(
        &mut s,
        "solid.amalgamate",
        json!({"path": file, "configuration": row, "parameters": {"Depth": "6 mm"}, "seeds": [seed("b")], "remove_from": "Plate"}),
    )["feature"]
        .as_u64()
        .unwrap();
    assert!((volume(&s, "Plate") - 99_650.0).abs() < 1e-6);
    assert_eq!(saved_amalgam_parameters(&s, first).get("Depth").map(String::as_str), Some("4"));
    assert_eq!(saved_amalgam_parameters(&s, second).get("Depth").map(String::as_str), Some("6 mm"));
    let bytes = solidcraft_io::write_design(&s.doc).unwrap();
    drop(dir);
    let opened = Session::opened(solidcraft_io::read_design(&bytes).unwrap(), None);
    assert!((volume(&opened, "Plate") - 99_650.0).abs() < 1e-6);
    assert_eq!(saved_amalgam_parameters(&opened, first), saved_amalgam_parameters(&s, first));
    assert_eq!(saved_amalgam_parameters(&opened, second), saved_amalgam_parameters(&s, second));
    assert!(opened.model.results.iter().all(|result| result.error.is_none()));
}

/// Unknown names and values outside the tool's own 2..9 mm rule are refused before
/// either a new placement or an edit changes the timeline or the embedded tool records.
#[test]
fn amalgamate_parameter_errors_name_the_value_and_leave_the_design_unchanged() {
    let dir = crate::tests::Folder::new("amalgamate-parameter-errors");
    let file = dir.path("tool.sc");
    sized_amalgam_tool(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Depth": "4 mm"}, "seeds": [seed("a")], "remove_from": "Plate"}))["feature"].as_u64().unwrap();
    for (values, parameter) in [(json!({"Unknown": "4 mm"}), "Unknown"), (json!({"Depth": "1 mm"}), "Depth"), (json!({"Depth": "11 mm"}), "Depth")] {
        for (command, params) in [
            ("solid.amalgamate", json!({"path": file, "parameters": values, "seeds": [seed("b")], "remove_from": "Plate"})),
            ("timeline.edit", json!({"feature": id, "set": {"parameters": values}})),
        ] {
            let before = s.doc.to_json();
            let error = s.execute(command, &params).unwrap_err().to_string();
            assert!(error.contains(parameter), "{command}: {error}");
            if parameter == "Depth" {
                assert!(error.contains("Cutter depth range"), "{error}");
            }
            assert_eq!(s.doc.to_json(), before, "{command}: {params}");
        }
    }
}

/// Editing values reads the source again. First the 7 x 5 cutter removes 7*5*4=140 mm³,
/// then 7*5*5=175. Making its source 9 mm wide does not change that placement on rebuild;
/// the next edit takes the new footprint, removing 9*5*6=270 mm³. Stored-map and dotted
/// edits also read the source, taking 180 and 90 mm³ at depths 4 and 2 respectively.
#[test]
fn editing_amalgamate_parameters_rereads_the_tool_and_refuses_a_missing_file() {
    let dir = crate::tests::Folder::new("amalgamate-edit-size");
    let file = dir.path("tool.sc");
    let mut tool = sized_amalgam_tool(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Depth": "4 mm"}, "seeds": [seed("a")], "remove_from": "Plate"}))["feature"].as_u64().unwrap();
    assert!((volume(&s, "Plate") - (100_000.0 - 140.0)).abs() < 1e-6);
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"parameters": {"Depth": "5 mm"}}}));
    assert!((volume(&s, "Plate") - (100_000.0 - 175.0)).abs() < 1e-6);
    run(&mut tool, "timeline.edit", json!({"feature": "Cutter blank", "set": {"length": "9 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    s.refresh();
    assert!((volume(&s, "Plate") - (100_000.0 - 175.0)).abs() < 1e-6);
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"parameters": {"Depth": "6 mm"}}}));
    assert!((volume(&s, "Plate") - (100_000.0 - 270.0)).abs() < 1e-6);
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"tool": {"source": {"parameters": {"Depth": "4 mm"}}}}}));
    assert!((volume(&s, "Plate") - (100_000.0 - 180.0)).abs() < 1e-6);
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"tool.source.parameters.Depth": "2 mm"}}));
    assert!((volume(&s, "Plate") - (100_000.0 - 90.0)).abs() < 1e-6);
    drop(dir);
    let before = s.doc.to_json();
    let error = s.execute("timeline.edit", &json!({"feature": id, "set": {"parameters": {"Depth": "3 mm"}}})).unwrap_err().to_string();
    assert!(!error.is_empty() && error.contains("tool.sc"), "{error}");
    assert_eq!(s.doc.to_json(), before);
    assert!((volume(&s, "Plate") - (100_000.0 - 90.0)).abs() < 1e-6);
}

/// Taking a parameter out of the map gives the tool's own value back, also where the map is
/// named with dots: 7*5*4=140 mm³ at 4 mm, 7*5*5=175 at 5 mm, and 7*5*3=105 at the tool's own 3 mm.
#[test]
fn a_parameter_taken_out_of_an_amalgamate_goes_back_to_the_tools_own_value() {
    let dir = crate::tests::Folder::new("amalgamate-clear-size");
    let file = dir.path("tool.sc");
    sized_amalgam_tool(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Depth": "4 mm"}, "seeds": [seed("a")], "remove_from": "Plate"}))["feature"].as_u64().unwrap();
    for set in [json!({"parameters": {}}), json!({"tool.source": {"parameters": {}}}), json!({"tool": {"source.parameters": {}}})] {
        run(&mut s, "timeline.edit", json!({"feature": id, "set": {"tool.source": {"parameters": {"Depth": "5 mm"}}}}));
        assert!((volume(&s, "Plate") - (100_000.0 - 175.0)).abs() < 1e-6);
        run(&mut s, "timeline.edit", json!({"feature": id, "set": set}));
        assert!(saved_amalgam_parameters(&s, id).is_empty(), "{set}");
        assert!((volume(&s, "Plate") - (100_000.0 - 105.0)).abs() < 1e-6, "{set}");
    }
}

/// The tool's file is found from wherever the design is saved to next: 7*5*4=140 mm³ removed,
/// then 175 after an edit in the design saved into another folder.
#[test]
fn an_amalgamate_finds_its_tool_after_the_design_is_saved_elsewhere() {
    let (dir, elsewhere) = (crate::tests::Folder::new("amalgamate-save-as"), crate::tests::Folder::new("amalgamate-save-as-elsewhere"));
    let file = dir.path("tool.sc");
    sized_amalgam_tool(&file);
    let mut s = target();
    run(&mut s, "file.save", json!({"path": dir.path("part.sc")}));
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Depth": "4 mm"}, "seeds": [seed("a")], "remove_from": "Plate"}))["feature"].as_u64().unwrap();
    run(&mut s, "file.save", json!({"path": elsewhere.path("part.sc")}));
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"parameters": {"Depth": "5 mm"}}}));
    assert!((volume(&s, "Plate") - (100_000.0 - 175.0)).abs() < 1e-6);
}

/// A seat whose x runs along its z gives no frame to place the tool in, so the tag refuses it.
#[test]
fn a_tag_refuses_a_seat_whose_axes_run_together() {
    let mut s = tool();
    let id = run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket"}))["feature"].as_u64().unwrap();
    let z = Some(cad_values::Vec3::Z);
    let snap = solidcraft_doc::joints::Snap::Point { slot_faces: None, point: cad_values::Vec3::ZERO, z, x: z };
    let seat = AlignFrame::Origin { origin: Box::new(solidcraft_doc::joints::JointOrigin::new(0, snap)) };
    let before = s.doc.to_json();
    let error = s.execute("timeline.edit", &json!({"feature": id, "set": {"seat": seat}})).unwrap_err().to_string();
    assert!(error.contains("seat"), "{error}");
    assert_eq!(s.doc.to_json(), before);
}

/// `Part`, moved 100 mm along x, holds a 40 x 10 x 10 bar, x 100..140 where it is shown. A slot
/// 4 mm wide at x 118..122 cuts it in two (4*10*10 = 400 mm³), and a 4 x 4 x 5 lug (80 mm³) stands
/// on each side of the slot: each half becomes 18*10*10 + 80 = 1,880 mm³, in one piece.
#[test]
fn an_amalgamate_joins_both_halves_of_a_moved_body_it_cuts_in_two() {
    let dir = crate::tests::Folder::new("amalgamate-split-moved");
    let file = dir.path("tool.sc");
    let mut t = Session::default();
    run(&mut t, "solid.box", json!({"length": 4, "width": 30, "height": 30, "corner": [-2, -15, -15], "body_name": "Slot"}));
    for (name, x) in [("Left", -6), ("Right", 2)] {
        run(&mut t, "solid.box", json!({"length": 4, "width": 4, "height": 5, "corner": [x, -2, 0], "operation": "new", "body_name": name}));
    }
    run(&mut t, "solid.amalgam_tag", json!({"remove": "Slot", "add": ["Left", "Right"], "name": "Lugs"}));
    run(&mut t, "file.save", json!({"path": file}));
    let mut s = Session::default();
    run(&mut s, "component.create", json!({"name": "Part", "grounded": false}));
    run(&mut s, "solid.box", json!({"length": 40, "width": 10, "height": 10, "body_name": "Bar"}));
    run(&mut s, "component.activate", json!({"component": "root"}));
    run(&mut s, "occurrence.move", json!({"occurrence": "Part:1", "translate": [100, 0, 0]}));
    run(&mut s, "component.capture_position", json!({}));
    seeds(&mut s, &[("a", 120.0, 5.0)]);
    let id =
        run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")], "remove_from": "*", "add_to": "*"}))["feature"].as_u64().unwrap();
    assert!(s.model.result(id).unwrap().error.is_none(), "{:?}", s.model.result(id).unwrap());
    assert_eq!(bodies(&s).len(), 2, "{:?}", bodies(&s));
    for body in &s.model.state().bodies {
        assert_eq!(body.body.shell_count(), 1, "{}", body.name);
        assert!((volume(&s, &body.name) - 1_880.0).abs() < 1e-6, "{}: {}", body.name, volume(&s, &body.name));
    }
}

/// A seed on the second placement of a part follows that placement: 13 mm further along x, the
/// 4 mm notch it cuts (64 mm³) goes with it, though the part's first placement stays.
#[test]
fn an_amalgamate_follows_the_second_placement_its_seed_is_on() {
    let dir = crate::tests::Folder::new("amalgamate-second-placement");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let part = run(&mut s, "component.create", json!({"name": "Locator", "grounded": false}))["component"].as_u64().unwrap();
    run(&mut s, "component.activate", json!({"component": "root"}));
    let second = run(&mut s, "occurrence.copy", json!({"component": part, "translate": [25, 25, 10]}))["occurrence"].as_u64().unwrap();
    let origin =
        run(&mut s, "joint.origin", json!({"name": "Spot", "occurrence": second, "point": [25, 25, 10], "z": [0, 0, 1], "x": [1, 0, 0]}))["id"]
            .as_u64()
            .unwrap();
    assert_eq!(s.doc.assembly.origins.iter().find(|o| o.id == origin).unwrap().origin.occurrence, second);
    run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [origin], "remove_from": "Plate"}));
    let notch = |s: &Session| {
        let state = s.model.state();
        let plate = state.body("Plate").unwrap();
        let faces = solidcraft_doc::naming::face_names(plate);
        let cut = plate.body.faces(1e-4).unwrap().into_iter().filter(|face| faces[face.index].contains(":at:"));
        cut.map(|face| face.centroid.x).fold(f64::INFINITY, f64::min)
    };
    let before = notch(&s);
    s.doc_mut().occurrences.iter_mut().find(|o| o.id == second).unwrap().transform[3][0] += 13.0;
    s.refresh();
    assert!((notch(&s) - before - 13.0).abs() < 1e-6, "{} -> {}", before, notch(&s));
    assert!((volume(&s, "Plate") - 99_936.0).abs() < 1e-6);
}

/// An independent copy of a part keeps what was made on its placed tool: the 1 mm round on an
/// edge of the 4 mm notch, so both plates measure 100000 - 64 + (4 - pi) mm³. The copy's seat is
/// on the copy, and a place added to it with the original's key gets a name of its own.
#[test]
fn a_copied_part_keeps_the_round_on_its_placed_tool() {
    let dir = crate::tests::Folder::new("amalgamate-copied-part");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = Session::default();
    let part = run(&mut s, "component.create", json!({"name": "Part", "grounded": false}))["component"].as_u64().unwrap();
    let original = s.doc.occurrences.last().unwrap().id;
    run(&mut s, "solid.box", json!({"length": 100, "width": 100, "height": 10, "body_name": "Plate"}));
    seeds(&mut s, &[("a", 25.0, 25.0), ("b", 75.0, 75.0)]);
    let placed = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("b")], "remove_from": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    run(&mut s, "solid.fillet", json!({"body": "Plate", "edges": [[85, 73, 8]], "radius": 1}));
    run(&mut s, "solid.amalgam_tag", json!({"add": "Plate", "seat": {"face": [5, 50, 10]}}));
    run(&mut s, "component.activate", json!({"component": "root"}));
    let copied = run(&mut s, "component.paste_new", json!({"component": part, "translate": [0, 200, 0]}));
    let (new, occurrence) = (copied["component"].as_u64().unwrap(), copied["occurrence"].as_u64().unwrap());
    assert_ne!(occurrence, original);
    let want = 100_000.0 - 64.0 + 4.0 - PI;
    let check = |s: &Session| {
        for f in &s.doc.features {
            assert!(s.model.result(f.id).is_none_or(|r| r.error.is_none()), "{}: {:?}", f.name, s.model.result(f.id));
        }
        for body in &s.model.state().bodies {
            assert!((volume(s, &body.name) - want).abs() < 1e-3, "{}: {}", body.name, volume(s, &body.name));
        }
        assert_eq!(bodies(s).len(), 2);
    };
    check(&s);
    check(&Session::opened(solidcraft_io::read_design(&solidcraft_io::write_design(&s.doc).unwrap()).unwrap(), None));
    let seat = s.doc.features.iter().filter(|f| f.component == new).find_map(|f| match &f.kind {
        FeatureKind::AmalgamTag { seat: Some(AlignFrame::Origin { origin }), .. } => Some(origin.occurrence),
        _ => None,
    });
    assert_eq!(seat, Some(occurrence));
    let of = |s: &Session, component: u64| {
        let f = s.doc.features.iter().find(|f| f.component == component && matches!(f.kind, FeatureKind::Amalgamate { .. })).unwrap();
        let FeatureKind::Amalgamate { seeds, .. } = &f.kind else { panic!("not an Amalgamate") };
        (f.id, seeds.clone())
    };
    let (theirs, ours) = (of(&s, part), of(&s, new));
    assert_eq!(theirs.0, placed);
    assert_ne!(theirs.1[0].key().unwrap(), ours.1[0].key().unwrap());
    assert_eq!(theirs.1[0].copy_name().unwrap(), ours.1[0].copy_name().unwrap());
    let mut both = [theirs.1[0].clone(), ours.1[0].clone()];
    solidcraft_doc::amalgam::keep_copy_names(&ours.1, &mut both);
    assert_eq!(both[1], ours.1[0]);
    assert_ne!(both[0].copy_name().unwrap(), both[1].copy_name().unwrap());
}

/// Removing a body's history keeps the sketch a suppressed Amalgamate finds its place in: turned
/// on again, it still cuts its 64 mm³ from the 20 x 20 x 10 block.
#[test]
fn removing_history_keeps_the_sketch_a_suppressed_amalgamate_is_placed_by() {
    let dir = crate::tests::Folder::new("amalgamate-shared-sketch");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = Session::default();
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Seeds"}));
    run(&mut s, "sketch.rectangle.two_point", json!({"p0": [100, 0], "p1": [120, 20]}));
    run(&mut s, "sketch.point", json!({"point": [25, 25], "id": "a"}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "solid.extrude", json!({"sketch": "Seeds", "distance": 5, "operation": "new", "body_name": "Pad"}));
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 10, "corner": [30, 15, -10], "operation": "new", "body_name": "Block"}));
    let spot = run(&mut s, "joint.origin", json!({"sketch": "Seeds", "point": "a", "name": "Spot"}))["id"].as_u64().unwrap();
    let id =
        run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [spot], "remove_from": "Block"}))["feature"].as_u64().unwrap();
    assert!((volume(&s, "Block") - 3_936.0).abs() < 1e-6);
    run(&mut s, "timeline.suppress", json!({"feature": id, "suppressed": true}));
    run(&mut s, "body.remove_history", json!({"body": "Pad"}));
    assert!(s.doc.features.iter().any(|f| f.name == "Seeds"));
    run(&mut s, "timeline.suppress", json!({"feature": id, "suppressed": false}));
    assert!(s.model.result(id).unwrap().error.is_none(), "{:?}", s.model.result(id).unwrap());
    assert!((volume(&s, "Block") - 3_936.0).abs() < 1e-6);
}
||||||| merged common ancestors
=======

// ---- Placing a tool (solid.amalgamate) ----

/// A tool design saved at `path`: `Pocket`, a cylinder r6 from z -4 to 0 (cut), and `Boss`, a
/// cylinder r3 from z -4 to 6 standing in it (joined), tagged `Cup`; `Post`, a cylinder r2 from
/// z 2 to 7 (joined, clear of the surface), tagged `Stud`; and `Notch`, a 4 mm cube at
/// x 10..14, y -2..2, z -4..0, tagged `Notch` (cut only, off to one side, so turns show).
fn tool_design(path: &str) {
    let mut s = Session::default();
    run(&mut s, "solid.cylinder", json!({"base": [0, 0, -4], "radius": 6, "height": 4, "body_name": "Pocket"}));
    run(&mut s, "solid.cylinder", json!({"base": [0, 0, -4], "radius": 3, "height": 10, "body_name": "Boss", "operation": "new"}));
    run(&mut s, "solid.amalgam_tag", json!({"remove": "Pocket", "add": "Boss", "name": "Cup"}));
    run(&mut s, "solid.cylinder", json!({"base": [30, 0, 2], "radius": 2, "height": 5, "body_name": "Post", "operation": "new"}));
    run(&mut s, "solid.amalgam_tag", json!({"add": "Post", "name": "Stud"}));
    run(&mut s, "solid.box", json!({"length": 4, "width": 4, "height": 4, "corner": [10, -2, -4], "body_name": "Notch", "operation": "new"}));
    run(&mut s, "solid.amalgam_tag", json!({"remove": "Notch", "name": "Notch"}));
    run(&mut s, "file.save", json!({"path": path}));
}

/// Sketch `Seeds` on the plane z = 10 with a point at each of `points` (id, x, y).
fn seeds(s: &mut Session, points: &[(&str, f64, f64)]) {
    run(s, "sketch.create", json!({"plane": {"origin": [0, 0, 10], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "Seeds"}));
    for (id, x, y) in points {
        run(s, "sketch.point", json!({"point": [x, y], "id": id}));
    }
    run(s, "sketch.finish", json!({}));
}

/// A 100 x 100 x 10 `Plate` and seed points `a` at (25, 25) and `b` at (75, 75) on its top.
fn target() -> Session {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 100, "width": 100, "height": 10, "body_name": "Plate"}));
    seeds(&mut s, &[("a", 25.0, 25.0), ("b", 75.0, 75.0)]);
    s
}

fn seed(point: &str) -> Value {
    json!({"sketch": "Seeds", "point": point})
}

fn bodies(s: &Session) -> Vec<String> {
    s.model.state().bodies.iter().map(|b| b.name.clone()).collect()
}

/// At each seed the pocket (r6, 4 deep: 144π) is cut first, then the boss (r3, 10 tall: 90π)
/// joined standing on the pocket's floor: the plate loses 54π a seed and stays one body. Joined
/// first, the boss's foot would be cut away with the pocket and the rest float free.
#[test]
fn amalgamate_cuts_then_joins_at_every_seed() {
    let dir = crate::tests::Folder::new("amalgamate-cup");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let p = json!({"path": file, "tag": "Cup", "seeds": [seed("a"), seed("b")], "remove_from": "Plate", "add_to": "Plate"});
    let id = run(&mut s, "solid.amalgamate", p)["feature"].as_u64().unwrap();
    assert!(s.model.result(id).unwrap().error.is_none());
    assert_eq!(bodies(&s), ["Plate"]);
    let want = 100_000.0 - 2.0 * 54.0 * PI;
    assert!((volume(&s, "Plate") - want).abs() < 1e-3, "{} != {want}", volume(&s, "Plate"));
    // The tool is kept in the design: it builds the same without the tool's file.
    drop(dir);
    let doc = solidcraft_io::read_design(&solidcraft_io::write_design(&s.doc).unwrap()).unwrap();
    let opened = Session::opened(doc, None);
    assert!((volume(&opened, "Plate") - want).abs() < 1e-3);
}

/// An Add copy that touches none of the bodies named for it is not refused: it comes in as a
/// body of its own, as a join with a tool apart from its target makes it. `Post` (r2, 5 tall:
/// 20π) floats 2 mm above the plate at `a`; the plate keeps its 100,000 mm³.
#[test]
fn an_add_copy_that_touches_nothing_comes_in_on_its_own() {
    let dir = crate::tests::Folder::new("amalgamate-apart");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let id =
        run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Stud", "seeds": [seed("a")], "add_to": "Plate"}))["feature"].as_u64().unwrap();
    assert!(s.model.result(id).unwrap().error.is_none());
    let names = bodies(&s);
    assert_eq!(names.len(), 2, "{names:?}");
    assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
    let post = names.iter().find(|n| *n != "Plate").unwrap();
    assert!((volume(&s, post) - 20.0 * PI).abs() < 1e-6, "{}", volume(&s, post));
}

/// Quarter turns and the flip apply to every copy alike. The notch sits 10..14 mm along the
/// tool's x: unturned it cuts `East` (x 56..70), a quarter turn puts it along y into `North`
/// (y 56..70), and turned over it is above both (64 mm³ each time it cuts).
#[test]
fn turns_and_flip_turn_every_copy() {
    let dir = crate::tests::Folder::new("amalgamate-turns");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let place = |turns: u32, flip: bool| {
        let mut s = Session::default();
        run(&mut s, "solid.box", json!({"length": 14, "width": 10, "height": 10, "corner": [56, 44, 0], "body_name": "East"}));
        run(&mut s, "solid.box", json!({"length": 10, "width": 14, "height": 10, "corner": [44, 56, 0], "body_name": "North", "operation": "new"}));
        seeds(&mut s, &[("c", 50.0, 50.0)]);
        let p = json!({"path": file, "tag": "Notch", "seeds": [seed("c")], "turns": turns, "flip": flip, "remove_from": ["East", "North"]});
        run(&mut s, "solid.amalgamate", p);
        (volume(&s, "East") - 1400.0, volume(&s, "North") - 1400.0)
    };
    // Each target is 14*10*10 = 1400 mm³; the 4³ notch removes 64 only
    // when it lies over that target. Flipping puts it entirely above z10.
    for (turns, flip, expected) in [
        (0, false, (-64.0, 0.0)),
        (1, false, (0.0, -64.0)),
        (2, false, (0.0, 0.0)),
        (3, false, (0.0, 0.0)),
        (0, true, (0.0, 0.0)),
        (1, true, (0.0, 0.0)),
        (2, true, (0.0, 0.0)),
        (3, true, (0.0, 0.0)),
    ] {
        let got = place(turns, flip);
        assert!((got.0 - expected.0).abs() < 1e-6 && (got.1 - expected.1).abs() < 1e-6, "{turns}, {flip}: {got:?}");
    }
}

/// Each copy's faces are named after its seed: the names at `b` are the same whether or not
/// there is a copy at `a`, and no name is shared between the two copies.
#[test]
fn copies_are_named_after_their_seeds() {
    let dir = crate::tests::Folder::new("amalgamate-names");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let names = |at: Vec<Value>| {
        let mut s = target();
        run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Cup", "seeds": at, "remove_from": "Plate", "add_to": "Plate"}));
        let st = s.model.state();
        let plate = st.body("Plate").unwrap();
        let mut placed: Vec<String> = solidcraft_doc::naming::face_names(plate).iter().filter(|n| n.contains(":at:")).cloned().collect();
        placed.sort();
        placed
    };
    let both = names(vec![seed("a"), seed("b")]);
    let only_b = names(vec![seed("b")]);
    assert!(!only_b.is_empty());
    assert!(only_b.iter().all(|n| both.contains(n)), "{only_b:?} not all in {both:?}");
    let mut unique = both.clone();
    unique.dedup();
    assert_eq!(unique.len(), both.len(), "{both:?}");
    assert_eq!(both.len(), 2 * only_b.len());
}

/// Face identities need no geometry: numbered aliases at one seed belong to one tool
/// body, while carried face names stay unchanged. Reordering either list changes none.
#[test]
fn copy_face_aliases_distinguish_tool_bodies_even_without_carried_names() {
    use solidcraft_doc::amalgam::copy_roles;
    let first = copy_roles("seed:b", "First", &[], 6);
    let second = copy_roles("seed:b", "Second", &[], 6);
    assert!(first.iter().flatten().all(|name| !second.iter().flatten().any(|other| other == name)));
    let carried = vec!["First:top".into()];
    let named = copy_roles("seed:b", "First", &carried, 6);
    assert_eq!(named[0][1], first[0][0]);
    assert!(named[0][0].contains(":link:"));
    let other_seed = copy_roles("seed:a", "First", &[], 6);
    assert!(first.iter().flatten().all(|name| !other_seed.iter().flatten().any(|other| other == name)));
    assert_eq!(copy_roles("seed:b", "First", &[], 6), first);
}

/// What Amalgamate can't place is refused, naming it: a role without its targets (never
/// skipped), targets for a role the tool hasn't, a seed found by nothing named, the same seed
/// twice, a tag that isn't there and a design with no tag.
#[test]
fn amalgamate_refuses_what_it_cannot_place() {
    let dir = crate::tests::Folder::new("amalgamate-refusals");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let plain = dir.path("plain.sc");
    let mut p = Session::default();
    run(&mut p, "solid.box", json!({"length": 5, "width": 5, "height": 5}));
    run(&mut p, "file.save", json!({"path": plain}));
    let mut s = target();
    let mut refused = |p: Value| {
        let before = s.doc.to_json();
        let e = s.execute("solid.amalgamate", &p).err().unwrap_or_else(|| panic!("{p} was accepted")).to_string();
        assert_eq!(s.doc.to_json(), before, "{p}");
        // A refusal leaves the original 100*100*10 plate unchanged.
        assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
        e
    };
    let skip = refused(json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "add_to": "Plate"}));
    assert!(skip.contains("the tool has Remove bodies: name the bodies they are cut from in `remove_from`"), "{skip}");
    let skip_add = refused(json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate"}));
    assert!(skip_add.contains("the tool has Add bodies: name the bodies they are joined into in `add_to`"), "{skip_add}");
    let extra = refused(json!({"path": file, "tag": "Notch", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}));
    assert!(extra.contains("the tool has no Add bodies: leave `add_to` out"), "{extra}");
    let bare = refused(json!({"path": file, "seeds": [{"point": [50, 50, 10]}], "remove_from": "Plate"}));
    assert!(bare.contains("a bare point is not a seed"), "{bare}");
    let twice = refused(json!({"path": file, "seeds": [seed("a"), seed("a")], "remove_from": "Plate"}));
    assert!(twice.contains("`seeds[1]` is at the same place as an earlier seed"), "{twice}");
    let missing = refused(json!({"path": file, "tag": "Hinge", "seeds": [seed("a")], "remove_from": "Plate"}));
    assert!(missing.contains("no Amalgam Tag named `Hinge` (it has `Cup`, `Stud`, `Notch`)"), "{missing}");
    assert!(refused(json!({"path": plain, "seeds": [seed("a")], "remove_from": "Plate"})).contains("has no Amalgam Tag"));
    assert!(refused(json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate", "turns": 4})).contains("turns"));
}

/// A direct face/edge pick has no allowed place identity. A circle centre at (25,25,10)
/// is the same place as sketch point a: the cup removes 144π and adds 90π mm³ there.
#[test]
fn amalgamate_refuses_direct_faces_and_edges_but_builds_at_circle_centres() {
    let dir = crate::tests::Folder::new("amalgamate-place-kinds");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    for place in [json!({"face": [50,50,10]}), json!({"edge": [0,50,10]})] {
        let before = s.doc.to_json();
        let error = s
            .execute("solid.amalgamate", &json!({"path": file, "tag": "Cup", "seeds": [place], "remove_from": "Plate", "add_to": "Plate"}))
            .unwrap_err()
            .to_string();
        assert!(error.contains("sketch point") && error.contains("circle centre") && error.contains("joint origin"), "{error}");
        assert_eq!(s.doc.to_json(), before);
        assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
    }
    run(&mut s, "sketch.create", json!({"plane": {"origin": [0,0,10], "x_dir": [1,0,0], "y_dir": [0,1,0]}, "name": "Round place"}));
    run(&mut s, "sketch.circle.center", json!({"center": [25,25], "radius": 2}));
    run(&mut s, "sketch.finish", json!({}));
    run(
        &mut s,
        "solid.amalgamate",
        json!({"path": file, "tag": "Cup", "seeds": [{"sketch": "Round place", "curve": "c1"}], "remove_from": "Plate", "add_to": "Plate"}),
    );
    assert!((volume(&s, "Plate") - (100_000.0 - 54.0 * PI)).abs() < 1e-3);
    assert!(s.model.results.iter().all(|r| r.error.is_none()));
}

#[test]
fn amalgamate_refuses_bad_sources_without_changing_the_timeline() {
    let dir = crate::tests::Folder::new("amalgamate-sources");
    let broken = dir.path("broken.sc");
    std::fs::write(&broken, b"not a design").unwrap();
    let missing = dir.path("missing.sc");
    let new_tool = dir.path("new.sc");
    let mut tool = Session::default();
    run(&mut tool, "solid.box", json!({"length": 9, "width": 5, "height": 3, "body_name": "New insert"}));
    run(&mut tool, "solid.amalgam_tag", json!({"new": "New insert"}));
    run(&mut tool, "file.save", json!({"path": new_tool}));
    let mut s = target();
    for (path, reason) in [(broken, ""), (missing, "")] {
        let before = s.doc.to_json();
        let error = s.execute("solid.amalgamate", &json!({"path": path, "seeds": [seed("a")]})).unwrap_err().to_string();
        assert!(!error.is_empty() && error.contains(reason), "{error}");
        assert_eq!(s.doc.to_json(), before);
    }
    // A New-only tool has no boolean targets: its one body is a linked definition, placed once.
    run(&mut s, "solid.amalgamate", json!({"path": new_tool, "seeds": [seed("a")]}));
    assert_eq!(s.doc.amalgam_new.len(), 1);
    assert_eq!(s.doc.occurrences.len(), 1);
    let refused = s.execute("timeline.export_script", &json!({})).unwrap_err().to_string();
    assert!(refused.contains("New bodies from an Amalgamate"), "{refused}");
}

/// A Cup removes 144*pi and restores/adds 90*pi: a net loss of 54*pi.
/// Three non-overlapping placements therefore leave 100000-162*pi mm³.
#[test]
fn rectangular_pattern_copies_amalgamate_remove_and_add_and_keeps_its_neighbour() {
    let dir = crate::tests::Folder::new("amalgamate-repeat");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let id = run(
        &mut s,
        "solid.amalgamate",
        json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}),
    )["feature"]
        .as_u64()
        .unwrap();
    let source_volume = volume(&s, "Plate");
    let pattern = run(&mut s, "solid.pattern.rectangular", json!({"features": [id], "dir1": [1,0,0], "count1": 3, "spacing1": 20}))["feature"]
        .as_u64()
        .unwrap();
    assert_eq!(bodies(&s), ["Plate"]);
    assert!((volume(&s, "Plate") - (100_000.0 - 162.0 * PI)).abs() < 1e-3);
    run(&mut s, "timeline.suppress", json!({"feature": pattern, "suppressed": true}));
    assert!((volume(&s, "Plate") - source_volume).abs() < 1e-6);
    run(&mut s, "edit.undo", json!({}));
    let opened = Session::opened(solidcraft_io::read_design(&solidcraft_io::write_design(&s.doc).unwrap()).unwrap(), None);
    assert!((volume(&opened, "Plate") - (100_000.0 - 162.0 * PI)).abs() < 1e-3);
}

/// Remove is x[-4,4], y[0,4], z[-4,0]; Add is x[0,4], y[0,6], z[-2,4].
/// The y[4,6] strip keeps every boss attached. At x offsets 0,4,8 the pockets' union
/// removes 16*4*4=256. Each boss adds 4*6*6-4*2*2=128 outside the uncut plate;
/// the first copied Remove also cuts 4*4*2=32 from the source boss. Final volume:
/// 100000-256+3*128-32=100096. Copy-by-copy would cut another 32 from copy 1.
#[test]
fn overlapping_amalgamate_copies_finish_every_remove_before_any_add() {
    let dir = crate::tests::Folder::new("amalgamate-overlapping-pattern");
    let file = dir.path("tool.sc");
    let mut tool = Session::default();
    run(&mut tool, "solid.box", json!({"length": 8, "width": 4, "height": 4, "corner": [-4,0,-4], "body_name": "Pocket"}));
    run(&mut tool, "solid.box", json!({"length": 4, "width": 6, "height": 6, "corner": [0,0,-2], "body_name": "Boss", "operation": "new"}));
    run(&mut tool, "solid.amalgam_tag", json!({"remove": "Pocket", "add": "Boss"}));
    run(&mut tool, "file.save", json!({"path": file}));
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
    run(&mut s, "solid.pattern.rectangular", json!({"features": [owner], "dir1": [1,0,0], "count1": 3, "spacing1": 4}));
    assert_eq!(bodies(&s), ["Plate"]);
    assert!((volume(&s, "Plate") - 100_096.0).abs() < 1e-6);
}

/// Cup then a trim of its upper boss: the pocket loses 144*pi and only its
/// 4 mm foot (36*pi) remains. Three places therefore lose 3*108*pi, even when
/// the trim is selected first in the Pattern command.
#[test]
fn an_amalgamate_and_another_pattern_source_keep_their_timeline_order() {
    let dir = crate::tests::Folder::new("amalgamate-pattern-order");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}))
        ["feature"]
        .as_u64()
        .unwrap();
    let trim = run(
        &mut s,
        "solid.box",
        json!({"length": 8, "width": 8, "height": 6, "corner": [21,21,10], "operation": "cut", "targets": ["Plate"]}),
    )["feature"]
        .as_u64()
        .unwrap();
    run(&mut s, "solid.pattern.rectangular", json!({"features": [trim, owner], "dir1": [1,0,0], "count1": 3, "spacing1": 20}));
    assert!((volume(&s, "Plate") - (100_000.0 - 324.0 * PI)).abs() < 1e-3);
}

/// Four disjoint Cups, centred at (25,25), (75,25), (75,75), (25,75): 4*54*pi lost.
#[test]
fn circular_pattern_copies_amalgamate_remove_and_add() {
    let dir = crate::tests::Folder::new("amalgamate-circular");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}))
        ["feature"]
        .as_u64()
        .unwrap();
    run(&mut s, "solid.pattern.circular", json!({"features": [owner], "axis": {"origin": [50,50,0], "dir": [0,0,1]}, "count": 4}));
    assert_eq!(bodies(&s), ["Plate"]);
    assert!((volume(&s, "Plate") - (100_000.0 - 216.0 * PI)).abs() < 1e-3);
}

/// Reflection in x=50 puts a second Cup at (75,25): 2*54*pi lost.
#[test]
fn mirror_copies_amalgamate_remove_and_add() {
    let dir = crate::tests::Folder::new("amalgamate-mirror");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}))
        ["feature"]
        .as_u64()
        .unwrap();
    run(&mut s, "solid.mirror", json!({"features": [owner], "plane": {"origin": [50,0,0], "normal": [1,0,0]}}));
    assert_eq!(bodies(&s), ["Plate"]);
    assert!((volume(&s, "Plate") - (100_000.0 - 108.0 * PI)).abs() < 1e-3);
}

/// Straight path copies at x25,45,65 cut three 4³ notches. The distant fourth
/// cut misses the plate, leaving the same volume and reporting the usual warning.
#[test]
fn path_pattern_copies_amalgamate_and_reports_a_cut_that_misses() {
    let dir = crate::tests::Folder::new("amalgamate-path");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Path"}));
    run(&mut s, "sketch.line", json!({"points": [[0,25], [150,25]], "ids": ["rail"]}));
    run(&mut s, "sketch.finish", json!({}));
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("a")], "remove_from": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    run(&mut s, "solid.pattern.path", json!({"features": [owner], "path_sketch": "Path", "path": ["rail"], "count": 3, "spacing": 20}));
    assert!((volume(&s, "Plate") - (100_000.0 - 3.0 * 64.0)).abs() < 1e-6);
    let miss = run(&mut s, "solid.pattern.rectangular", json!({"features": [owner], "dir1": [1,0,0], "count1": 2, "spacing1": 200}))["feature"]
        .as_u64()
        .unwrap();
    assert!(s.model.result(miss).unwrap().warning.as_deref().unwrap_or("").contains("remove no material"));
    assert!((volume(&s, "Plate") - (100_000.0 - 3.0 * 64.0)).abs() < 1e-6);
}

/// Each notch loses 4³=64. A radius-1 concave vertical round on a copied notch
/// restores (1-pi/4)*4=4-pi, at every count and after inserting a source place.
#[test]
fn a_fillet_on_an_amalgamate_pattern_copy_survives_count_and_seed_changes() {
    let dir = crate::tests::Folder::new("amalgamate-pattern-face");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("a")], "remove_from": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    let pattern = run(&mut s, "solid.pattern.rectangular", json!({"features": [owner], "dir1": [1,0,0], "count1": 2, "spacing1": 20}))["feature"]
        .as_u64()
        .unwrap();
    let round = run(&mut s, "solid.fillet", json!({"body": "Plate", "edges": [[55,23,8]], "radius": 1}))["feature"].as_u64().unwrap();
    let picked = s.doc.feature(round).unwrap().edge_names.clone();
    assert!(picked.iter().all(|name| !name.is_empty()));
    for count in [3, 2] {
        run(&mut s, "timeline.edit", json!({"feature": pattern, "set": {"pattern.count1": count}}));
        assert_eq!(s.doc.feature(round).unwrap().edge_names, picked);
        assert!(s.model.result(round).unwrap().error.is_none());
        assert!((volume(&s, "Plate") - (100_000.0 - f64::from(count) * 64.0 + 4.0 - PI)).abs() < 1e-3);
    }
    let mut places = stored_seeds(&s, owner);
    let sketch = s.doc.find_feature("Seeds").unwrap().id;
    places.insert(
        0,
        solidcraft_doc::amalgam::AmalgamSeed::Frame {
            frame: AlignFrame::SketchPoint { sketch: solidcraft_doc::SketchId(sketch), point: "b".into() },
        },
    );
    run(&mut s, "timeline.edit", json!({"feature": owner, "set": {"seeds": places}}));
    assert_eq!(s.doc.feature(round).unwrap().edge_names, picked);
    assert!(s.model.result(round).unwrap().error.is_none());
    // a, a+20 and b each lose 64; b+20 misses the plate.
    assert!((volume(&s, "Plate") - (100_000.0 - 3.0 * 64.0 + 4.0 - PI)).abs() < 1e-3);
}

/// A floating Stud has volume pi*2²*5=20*pi. Its two copies must remain separate
/// from the 100000 mm³ plate and each other, just as the original does.
#[test]
fn detached_amalgamate_add_copies_are_bodies_of_their_own() {
    let dir = crate::tests::Folder::new("amalgamate-pattern-detached");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let owner =
        run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Stud", "seeds": [seed("a")], "add_to": "Plate"}))["feature"].as_u64().unwrap();
    run(&mut s, "solid.pattern.rectangular", json!({"features": [owner], "dir1": [1,0,0], "count1": 3, "spacing1": 20}));
    assert_eq!(bodies(&s).len(), 4);
    assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
    for name in bodies(&s).iter().filter(|name| name.as_str() != "Plate") {
        assert!((volume(&s, name) - 20.0 * PI).abs() < 1e-6);
    }
}

/// A floating Add pad is 4*2*2=16 mm³. Copies shifted 3 and 6 mm touch
/// each other and unite to 7*2*2=28 mm³. The source pad remains its own body,
/// since the copies have the same explicit Plate target, not the detached source.
#[test]
fn touching_detached_amalgamate_add_copies_join_in_one_phase() {
    let dir = crate::tests::Folder::new("amalgamate-pattern-add-union");
    let file = dir.path("pad.sc");
    let mut tool = Session::default();
    run(&mut tool, "solid.box", json!({"length": 4, "width": 2, "height": 2, "corner": [0,0,2], "body_name": "Pad"}));
    run(&mut tool, "solid.amalgam_tag", json!({"add": "Pad"}));
    run(&mut tool, "file.save", json!({"path": file}));
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")], "add_to": "Plate"}))["feature"].as_u64().unwrap();
    run(&mut s, "solid.pattern.rectangular", json!({"features": [owner], "dir1": [1,0,0], "count1": 3, "spacing1": 3}));
    assert_eq!(bodies(&s).len(), 3);
    assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
    let mut pads: Vec<_> = bodies(&s).iter().filter(|name| name.as_str() != "Plate").map(|name| volume(&s, name)).collect();
    pads.sort_by(f64::total_cmp);
    assert!((pads[0] - 16.0).abs() < 1e-6);
    assert!((pads[1] - 28.0).abs() < 1e-6);
}

/// One or two seed nuts, with total pattern count 4: one BOM row has 4 or 8
/// occurrences of the same definition. Each nut is still 2*5²-pi*3²/2 mm³.
#[test]
fn patterned_amalgamate_nuts_share_one_parts_list_row_and_reconcile_edits() {
    let dir = crate::tests::Folder::new("amalgamate-pattern-nuts");
    let file = dir.path("nut.sc");
    new_body_tool(&file, false);
    for place_count in [1usize, 2] {
        let mut s = Session::default();
        seeds(&mut s, &[("a", 0.0, 0.0), ("b", 0.0, 20.0)]);
        let places: Vec<_> = ["a", "b"].into_iter().take(place_count).map(seed).collect();
        let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": places}))["feature"].as_u64().unwrap();
        let component = new_places(&s, owner).0;
        let pattern = run(&mut s, "solid.pattern.rectangular", json!({"features": [owner], "dir1": [1,0,0], "count1": 4, "spacing1": 20}))["feature"]
            .as_u64()
            .unwrap();
        let row = run(&mut s, "assembly.bom", json!({}));
        assert_eq!(row["rows"].as_array().unwrap().len(), 1);
        assert_eq!(row["rows"][0]["count"], json!(4 * place_count));
        assert_eq!(row["rows"][0]["components"], json!([component]));
        let (_, kept) = new_places(&s, pattern);
        assert_eq!(kept.len(), 3 * place_count);
        run(&mut s, "timeline.edit", json!({"feature": pattern, "set": {"pattern.count1": 3}}));
        let (_, fewer) = new_places(&s, pattern);
        assert_eq!(fewer.len(), 2 * place_count);
        assert!(fewer.iter().all(|(key, id)| kept.get(key) == Some(id)));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(new_places(&s, pattern).1, kept);
        let bytes = solidcraft_io::write_design(&s.doc).unwrap();
        let mut reopened = Session::opened(solidcraft_io::read_design(&bytes).unwrap(), None);
        assert_eq!(new_places(&reopened, pattern).1, kept);
        assert_eq!(run(&mut reopened, "assembly.bom", json!({}))["rows"][0]["count"], json!(4 * place_count));
        run(&mut s, "timeline.edit", json!({"feature": pattern, "set": {"pattern.skip": [3]}}));
        assert_eq!(s.doc.occurrences.len(), 3 * place_count);
        run(&mut s, "timeline.suppress", json!({"feature": pattern, "suppressed": true}));
        assert_eq!(s.doc.occurrences.len(), place_count);
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(s.doc.occurrences.len(), 3 * place_count);
        run(&mut s, "timeline.delete", json!({"feature": pattern}));
        assert_eq!(s.doc.occurrences.len(), place_count);
    }
}

/// New is a linked definition, not a reflected definition. Without proven symmetry
/// Mirror must refuse atomically; disabling optional New still permits Remove/Add.
#[test]
fn mirror_refuses_amalgamate_new_without_a_proven_symmetry() {
    let dir = crate::tests::Folder::new("amalgamate-mirror-new");
    let file = dir.path("nut.sc");
    new_body_tool(&file, true);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    let before = s.doc.to_json();
    let error = s.execute("solid.mirror", &json!({"features": [owner], "plane": "YZ"})).unwrap_err().to_string();
    assert!(error.contains("New") && error.contains("symmetry"), "{error}");
    assert_eq!(s.doc.to_json(), before);
    run(&mut s, "timeline.edit", json!({"feature": owner, "set": {"tool.new": false}}));
    run(&mut s, "solid.mirror", json!({"features": [owner], "plane": {"origin": [50,0,0], "normal": [1,0,0]}}));
    // Two disjoint Cups still lose 2*54*pi; optional nuts change no plate volume.
    assert!((volume(&s, "Plate") - (100_000.0 - 108.0 * PI)).abs() < 1e-3);
}

/// Four copies of a Size=3 nut become Size=4 together only at Update Links.
/// The definition changes from 2*5²-pi*3²/2 to 2*6²-pi*4²/2; count stays four.
#[test]
fn update_links_refreshes_patterned_new_and_boolean_tools_together() {
    let dir = crate::tests::Folder::new("amalgamate-pattern-update");
    let file = dir.path("nut.sc");
    let mut tool = new_body_tool(&file, true);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    run(&mut s, "solid.pattern.rectangular", json!({"features": [owner], "dir1": [1,0,0], "count1": 4, "spacing1": 20}));
    let component = new_places(&s, owner).0;
    let before = s.doc.to_json();
    run(&mut tool, "parameters.change", json!({"name": "Size", "expression": "4 mm"}));
    let pocket = tool.doc.features.iter().find(|f| f.body_names.iter().any(|name| name == "Pocket")).unwrap().id;
    run(&mut tool, "timeline.edit", json!({"feature": pocket, "set": {"radius": "7 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    s.refresh();
    assert_eq!(s.doc.to_json(), before);
    let reply = run(&mut s, "component.update_links", json!({"components": [component]}));
    assert!(reply["failed"].as_array().unwrap().is_empty(), "{reply}");
    assert_eq!(run(&mut s, "assembly.bom", json!({}))["rows"][0]["count"], 4);
    // New pocket removes 7²*4*pi=196*pi; boss restores/adds 90*pi.
    assert!((volume(&s, "Plate") - (100_000.0 - 4.0 * 106.0 * PI)).abs() < 1e-3);
    let nut = s.model.state().bodies.iter().find(|b| s.doc.model_body_component(b) == component).unwrap().name.clone();
    assert!((volume(&s, &nut) - (72.0 - 8.0 * PI)).abs() < 1e-3);
}

/// The file may change while an already placed tool remains frozen. The old cup still
/// removes 54π mm³, even after replacing its file with an unrelated 9*5*3 mm³ New tool.
#[test]
fn editing_a_tool_file_does_not_change_existing_amalgamates_on_rebuild() {
    let dir = crate::tests::Folder::new("amalgamate-frozen");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}));
    let mut changed = Session::default();
    run(&mut changed, "solid.box", json!({"length":9,"width":5,"height":3,"body_name":"New insert"}));
    run(&mut changed, "solid.amalgam_tag", json!({"new":"New insert"}));
    run(&mut changed, "file.save", json!({"path":file}));
    let reopened = Session::opened(solidcraft_io::read_design(&solidcraft_io::write_design(&s.doc).unwrap()).unwrap(), None);
    assert!((volume(&reopened, "Plate") - (100_000.0 - 54.0 * PI)).abs() < 1e-3);
}

/// A saved joint origin is followed by id. Changing its point moves the 20π mm³ free post
/// by 13 mm in x, retaining the copy's names. A sketch origin and a between-faces origin
/// are both resolvable seeds, rather than coordinates frozen at creation.
#[test]
fn amalgamate_follows_saved_origins_and_accepts_between_faces() {
    let dir = crate::tests::Folder::new("amalgamate-origin-seeds");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let origin = run(&mut s, "joint.origin", json!({"sketch":"Seeds","point":"a","name":"Seat"}))["id"].as_u64().unwrap();
    let id = run(&mut s, "solid.amalgamate", json!({"path":file,"tag":"Stud","seeds":["Seat"],"add_to":"Plate"}))["feature"].as_u64().unwrap();
    assert!(s.model.result(id).unwrap().error.is_none());
    // Detached Add material is split from the join target: it keeps that body's
    // producing feature and frame, so select the free post rather than its producer.
    let copy = s.model.state().bodies.iter().find(|b| b.name != "Plate").unwrap().clone();
    assert!((volume(&s, &copy.name) - 20.0 * PI).abs() < 1e-6);
    let old = solidcraft_doc::naming::face_names(&copy).as_ref().clone();
    let old_bounds = solidcraft_kernel::measure(&copy.body).unwrap().bbox;
    let named = s.doc_mut().assembly.origins.iter_mut().find(|o| o.id == origin).unwrap();
    named.name = "Moved seat".into();
    named.origin.snap = solidcraft_doc::joints::Snap::Point {
        point: cad_values::Vec3::new(38.0, 25.0, 10.0),
        z: Some(cad_values::Vec3::Z),
        x: Some(cad_values::Vec3::X),
    };
    s.refresh();
    let moved = s.model.state().bodies.iter().find(|b| b.name != "Plate").unwrap().clone();
    assert_eq!(solidcraft_doc::naming::face_names(&moved).as_ref(), &old);
    let new_bounds = solidcraft_kernel::measure(&moved.body).unwrap().bbox;
    assert!((new_bounds.min.x - old_bounds.min.x - 13.0).abs() < 1e-6);
    let mid = run(&mut s, "joint.origin", json!({"name":"Mid","faces":[[80,20,0],[80,20,10]]}))["id"].as_u64().unwrap();
    run(&mut s, "solid.amalgamate", json!({"path":file,"tag":"Notch","seeds":[mid],"remove_from":"Plate"}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()));
}

/// The tool links a middle design, which links a 7 x 5 x 3 cutter. Both links omit their
/// bodies when saved, so placement must read the complete chain. Its translations (11,0,0)
/// and (0,7,0), followed by seed (25,25,10), put the cutter at x32.5..39.5,
/// y29.5..34.5, z7..10. The 9 x 7 x 10 target loses exactly 7*5*3=105 mm³.
#[test]
fn amalgamate_reads_a_tools_nested_links_and_their_placements() {
    let dir = crate::tests::Folder::new("amalgamate-nested-links");
    let leaf_file = dir.path("leaf.sc");
    let middle_file = dir.path("middle.sc");
    let tool_file = dir.path("tool.sc");
    let mut leaf = Session::default();
    run(&mut leaf, "solid.box", json!({"length": 7, "width": 5, "height": 3, "corner": [-3.5, -2.5, -3], "body_name": "Cutter"}));
    run(&mut leaf, "file.save", json!({"path": leaf_file}));
    let mut middle = Session::default();
    run(&mut middle, "component.insert_design", json!({"path": leaf_file, "name": "Inner", "translate": [11, 0, 0]}));
    run(&mut middle, "file.save", json!({"path": middle_file, "linked_bodies": false}));
    let mut tool = Session::default();
    run(&mut tool, "component.insert_design", json!({"path": middle_file, "name": "Middle", "translate": [0, 7, 0]}));
    let cutter = tool.model.state().bodies.first().unwrap().name.clone();
    run(&mut tool, "solid.amalgam_tag", json!({"remove": cutter, "name": "Nested cutter"}));
    run(&mut tool, "file.save", json!({"path": tool_file, "linked_bodies": false}));

    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 9, "width": 7, "height": 10, "corner": [31.5, 28.5, 0], "body_name": "Plate"}));
    seeds(&mut s, &[("a", 25.0, 25.0)]);
    run(&mut s, "solid.amalgamate", json!({"path": tool_file, "seeds": [seed("a")], "remove_from": "Plate"}));
    assert!((volume(&s, "Plate") - (9.0 * 7.0 * 10.0 - 105.0)).abs() < 1e-6);
    assert!(s.model.results.iter().all(|result| result.error.is_none()));
}

/// The source's saved row cuts 7*5*3=105 mm³; its Deep row cuts 7*5*6=210 mm³.
/// Selecting the row by either its name or its id builds the same tool and keeps the
/// stable row identity. Reading the selected tool never changes the saved source.
#[test]
fn amalgamate_uses_the_tools_configuration_by_name_or_id() {
    let dir = crate::tests::Folder::new("amalgamate-configured-tool");
    let file = dir.path("tool.sc");
    let mut tool = Session::default();
    run(&mut tool, "parameters.add", json!({"name": "Depth", "expression": "3 mm"}));
    run(&mut tool, "solid.box", json!({"length": 7, "width": 5, "height": "Depth", "corner": [-3.5, -2.5, "-Depth"], "body_name": "Cutter"}));
    run(&mut tool, "solid.amalgam_tag", json!({"remove": "Cutter"}));
    run(&mut tool, "config.configure", json!({"params": ["Depth"]}));
    run(&mut tool, "config.row", json!({"name": "Default", "rename": "Shallow"}));
    run(&mut tool, "config.row", json!({"name": "Deep", "values": {"Depth": "6 mm"}}));
    run(&mut tool, "config.activate", json!({"row": "Shallow"}));
    run(&mut tool, "file.save", json!({"path": file}));
    let row = tool.doc.configs.rows.iter().find(|row| row.name == "Deep").unwrap().id;
    let identity = tool.doc.configs.row_identity(row);
    let original = std::fs::read(&file).unwrap();
    for (selection, removed, expected_row) in [(None, 105.0, None), (Some(json!("Deep")), 210.0, Some(row)), (Some(json!(row)), 210.0, Some(row))] {
        let mut s = target();
        let mut params = json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate"});
        if let Some(selection) = selection {
            params["configuration"] = selection;
        }
        let id = run(&mut s, "solid.amalgamate", params)["feature"].as_u64().unwrap();
        assert!((volume(&s, "Plate") - (100_000.0 - removed)).abs() < 1e-6);
        let FeatureKind::Amalgamate { tool, .. } = &s.doc.feature(id).unwrap().kind else { panic!("not an Amalgamate") };
        assert_eq!(tool.source.configuration, expected_row);
        assert_eq!(tool.source.configuration_identity, expected_row.and(identity));
    }
    assert_eq!(std::fs::read(&file).unwrap(), original);
    let mut s = target();
    let before = s.doc.to_json();
    let error = s
        .execute("solid.amalgamate", &json!({"path": file, "configuration": "Unknown", "seeds": [seed("a")], "remove_from": "Plate"}))
        .unwrap_err()
        .to_string();
    assert!(error.contains("Unknown") && error.contains("configuration"), "{error}");
    assert_eq!(s.doc.to_json(), before);
}

/// The source tool links the destination design. Placing it there would close a circle,
/// even though both files separately open and the tool has a usable tag. The same common
/// link reader also refuses using the destination file itself as a tool.
#[test]
fn amalgamate_refuses_direct_and_nested_link_circles_without_changing_the_timeline() {
    let dir = crate::tests::Folder::new("amalgamate-link-circles");
    let destination = dir.path("destination.sc");
    let tool_file = dir.path("tool.sc");
    let mut s = target();
    run(&mut s, "file.save", json!({"path": destination}));
    let mut tool = Session::default();
    run(&mut tool, "component.insert_design", json!({"path": destination, "name": "Destination"}));
    run(&mut tool, "solid.box", json!({"length": 7, "width": 5, "height": 3, "corner": [-3.5, -2.5, -3], "body_name": "Cutter", "operation": "new"}));
    run(&mut tool, "solid.amalgam_tag", json!({"remove": "Cutter"}));
    run(&mut tool, "file.save", json!({"path": tool_file}));
    for file in [&destination, &tool_file] {
        let before = s.doc.to_json();
        let error = s.execute("solid.amalgamate", &json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate"})).unwrap_err();
        assert!(matches!(&error, crate::EngineError::LinkCycle { .. }), "{error}");
        assert_eq!(s.doc.to_json(), before);
    }
}

/// One 4*4*4 cutter spans z6..10. It cuts 4*4*1 = 16 mm³ from the lower
/// 20*20*7 target and 4*4*2 = 32 mm³ from the upper 20*20*2 target (z8..10).
/// The third, unselected 20*20*2 body at z11 stays at 800 mm³.
#[test]
fn one_remove_copy_cuts_each_of_two_targets_and_leaves_the_other_body_alone() {
    let dir = crate::tests::Folder::new("amalgamate-two-targets");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 7, "body_name": "Lower"}));
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 2, "corner": [0, 0, 8], "body_name": "Upper", "operation": "new"}));
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 2, "corner": [0, 0, 11], "body_name": "Other", "operation": "new"}));
    seeds(&mut s, &[("a", 0.0, 10.0)]);
    run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("a")], "remove_from": ["Lower", "Upper"]}));
    for (name, expected) in [("Lower", 2800.0 - 16.0), ("Upper", 800.0 - 32.0), ("Other", 800.0)] {
        assert!((volume(&s, name) - expected).abs() < 1e-6, "{name}: {}", volume(&s, name));
    }
    assert_eq!(bodies(&s), ["Lower", "Upper", "Other"]);
    assert!(s.model.results.iter().all(|r| r.error.is_none()));
}

/// Moving just sketch point a by (13,0) moves its 4³ = 64 mm³ pocket by 13 mm,
/// retaining its face names and the 100000-64 mm³ plate volume. The before/after
/// states have the same pocket depth and width, with x35..39 becoming x48..52.
#[test]
fn an_amalgamate_copy_follows_its_sketch_point_without_renaming_its_faces() {
    let dir = crate::tests::Folder::new("amalgamate-moving-sketch");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("a")], "remove_from": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    let old = s.model.state().body("Plate").unwrap().clone();
    let old_faces = solidcraft_doc::naming::face_names(&old);
    assert!((volume(&s, "Plate") - 99936.0).abs() < 1e-6);
    run(&mut s, "sketch.edit", json!({"sketch": "Seeds"}));
    run(&mut s, "sketch.move", json!({"entities": ["a"], "translate": [13, 0]}));
    run(&mut s, "sketch.finish", json!({}));
    assert!(s.model.result(id).unwrap().error.is_none());
    let state = s.model.state();
    let moved = state.body("Plate").unwrap();
    let new_faces = solidcraft_doc::naming::face_names(moved);
    let old_names: Vec<_> = old_faces.iter().filter(|name| name.contains(":at:")).collect();
    let new_names: Vec<_> = new_faces.iter().filter(|name| name.contains(":at:")).collect();
    assert!(!old_names.is_empty());
    assert_eq!(old_names.len(), new_names.len());
    assert!(old_names.iter().all(|name| new_names.contains(name)));
    let bounds = |body: &solidcraft_doc::ModelBody, faces: &[String]| {
        body.body
            .faces(1e-4)
            .unwrap()
            .into_iter()
            .filter(|face| faces[face.index].contains(":at:"))
            .map(|face| face.centroid.x)
            .fold(f64::INFINITY, f64::min)
    };
    assert!((bounds(moved, &new_faces) - bounds(&old, &old_faces) - 13.0).abs() < 1e-6);
    assert!((volume(&s, "Plate") - 99936.0).abs() < 1e-6);
}

/// Each pocket removes 4³ = 64 mm³. A radius 1 fillet on one vertical concave
/// pocket corner restores (1² - pi*1²/4)*4 = 4-pi mm³. Inserting a before b
/// therefore changes 100000-64+(4-pi) to 100000-128+(4-pi), with b's round intact.
#[test]
fn inserting_an_earlier_seed_keeps_a_later_fillet_on_the_second_copy() {
    let dir = crate::tests::Folder::new("amalgamate-insert-seed");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("b")], "remove_from": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    let round = run(&mut s, "solid.fillet", json!({"body": "Plate", "edges": [[85, 73, 8]], "radius": 1}))["feature"].as_u64().unwrap();
    let edges = s.doc.feature(round).unwrap().edge_names.clone();
    assert!(edges.iter().all(|name| !name.is_empty()));
    assert!((volume(&s, "Plate") - (100_000.0 - 64.0 + 4.0 - PI)).abs() < 1e-3);
    let FeatureKind::Amalgamate { seeds, .. } = &s.doc.feature(id).unwrap().kind else { panic!("not an Amalgamate") };
    let mut places = seeds.clone();
    let sketch = s.doc.features.iter().find(|f| f.name == "Seeds").unwrap().id;
    places.insert(
        0,
        solidcraft_doc::amalgam::AmalgamSeed::Frame {
            frame: AlignFrame::SketchPoint { sketch: solidcraft_doc::SketchId(sketch), point: "a".into() },
        },
    );
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"seeds": places}}));
    assert!(s.model.result(round).unwrap().error.is_none(), "{:?}", s.model.result(round).unwrap());
    assert_eq!(s.doc.feature(round).unwrap().edge_names, edges);
    assert!((volume(&s, "Plate") - (100_000.0 - 128.0 + 4.0 - PI)).abs() < 1e-3);
    // The same named edge and both pockets survive saving and reopening.
    let reopened = Session::opened(solidcraft_io::read_design(&solidcraft_io::write_design(&s.doc).unwrap()).unwrap(), None);
    assert!(reopened.model.result(round).unwrap().error.is_none());
    assert!((volume(&reopened, "Plate") - (100_000.0 - 128.0 + 4.0 - PI)).abs() < 1e-3);
}

/// One cutter with a 7 x 5 footprint and a configurable depth, constrained to 2..9 mm.
/// The saved row is 3 mm deep and the other row is 7 mm, so explicit values must override
/// the selected row rather than being overwritten when that row is activated.
fn sized_amalgam_tool(path: &str) -> Session {
    let mut tool = Session::default();
    run(&mut tool, "parameters.add", json!({"name": "Depth", "expression": "3 mm"}));
    run(
        &mut tool,
        "solid.box",
        json!({"length": 7, "width": 5, "height": "Depth", "corner": [-3.5, -2.5, "-Depth"], "body_name": "Cutter", "name": "Cutter blank"}),
    );
    run(&mut tool, "solid.amalgam_tag", json!({"remove": "Cutter", "name": "Sized cutter"}));
    run(&mut tool, "config.configure", json!({"params": ["Depth"]}));
    run(&mut tool, "config.row", json!({"name": "Default", "rename": "Shallow"}));
    run(&mut tool, "config.row", json!({"name": "Deep", "values": {"Depth": "7 mm"}}));
    run(
        &mut tool,
        "config.rule",
        json!({"rule": {"id": "depth-range", "name": "Cutter depth range", "condition": {"type": "always"}, "effect": {"type": "parameter_range", "parameter": "Depth", "minimum": "2 mm", "maximum": "9 mm"}}}),
    );
    run(&mut tool, "config.activate", json!({"row": "Shallow"}));
    run(&mut tool, "file.save", json!({"path": path}));
    tool
}

fn saved_amalgam_parameters(s: &Session, id: u64) -> std::collections::BTreeMap<String, String> {
    match &s.doc.feature(id).unwrap().kind {
        FeatureKind::Amalgamate { tool, .. } => tool.source.parameters.clone(),
        _ => panic!("not an Amalgamate"),
    }
}

/// The two non-overlapping cutters remove 7*5*4=140 and 7*5*6=210 mm³ from a
/// 100,000 mm³ plate. Both override the selected 7 mm row, keep their distinct values,
/// and rebuild to the same 99,650 mm³ after saving and opening without the source file.
#[test]
fn amalgamates_keep_distinct_parameter_values_on_top_of_a_configuration_after_reopening() {
    let dir = crate::tests::Folder::new("amalgamate-two-sizes");
    let file = dir.path("tool.sc");
    let tool = sized_amalgam_tool(&file);
    let row = tool.doc.configs.rows.iter().find(|row| row.name == "Deep").unwrap().id;
    let mut s = target();
    let first = run(
        &mut s,
        "solid.amalgamate",
        json!({"path": file, "configuration": "Deep", "parameters": {"Depth": 4}, "seeds": [seed("a")], "remove_from": "Plate"}),
    )["feature"]
        .as_u64()
        .unwrap();
    let second = run(
        &mut s,
        "solid.amalgamate",
        json!({"path": file, "configuration": row, "parameters": {"Depth": "6 mm"}, "seeds": [seed("b")], "remove_from": "Plate"}),
    )["feature"]
        .as_u64()
        .unwrap();
    assert!((volume(&s, "Plate") - 99_650.0).abs() < 1e-6);
    assert_eq!(saved_amalgam_parameters(&s, first).get("Depth").map(String::as_str), Some("4"));
    assert_eq!(saved_amalgam_parameters(&s, second).get("Depth").map(String::as_str), Some("6 mm"));
    let bytes = solidcraft_io::write_design(&s.doc).unwrap();
    drop(dir);
    let opened = Session::opened(solidcraft_io::read_design(&bytes).unwrap(), None);
    assert!((volume(&opened, "Plate") - 99_650.0).abs() < 1e-6);
    assert_eq!(saved_amalgam_parameters(&opened, first), saved_amalgam_parameters(&s, first));
    assert_eq!(saved_amalgam_parameters(&opened, second), saved_amalgam_parameters(&s, second));
    assert!(opened.model.results.iter().all(|result| result.error.is_none()));
}

/// Unknown names and values outside the tool's own 2..9 mm rule are refused before
/// either a new placement or an edit changes the timeline or the embedded tool records.
#[test]
fn amalgamate_parameter_errors_name_the_value_and_leave_the_design_unchanged() {
    let dir = crate::tests::Folder::new("amalgamate-parameter-errors");
    let file = dir.path("tool.sc");
    sized_amalgam_tool(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Depth": "4 mm"}, "seeds": [seed("a")], "remove_from": "Plate"}))["feature"].as_u64().unwrap();
    for (values, parameter) in [(json!({"Unknown": "4 mm"}), "Unknown"), (json!({"Depth": "1 mm"}), "Depth"), (json!({"Depth": "11 mm"}), "Depth")] {
        for (command, params) in [
            ("solid.amalgamate", json!({"path": file, "parameters": values, "seeds": [seed("b")], "remove_from": "Plate"})),
            ("timeline.edit", json!({"feature": id, "set": {"parameters": values}})),
        ] {
            let before = s.doc.to_json();
            let error = s.execute(command, &params).unwrap_err().to_string();
            assert!(error.contains(parameter), "{command}: {error}");
            if parameter == "Depth" {
                assert!(error.contains("Cutter depth range"), "{error}");
            }
            assert_eq!(s.doc.to_json(), before, "{command}: {params}");
        }
    }
}

/// Editing values reads the source again. First the 7 x 5 cutter removes 7*5*4=140 mm³,
/// then 7*5*5=175. Making its source 9 mm wide does not change that placement on rebuild;
/// the next edit takes the new footprint, removing 9*5*6=270 mm³. Stored-map and dotted
/// edits also read the source, taking 180 and 90 mm³ at depths 4 and 2 respectively.
#[test]
fn editing_amalgamate_parameters_rereads_the_tool_and_refuses_a_missing_file() {
    let dir = crate::tests::Folder::new("amalgamate-edit-size");
    let file = dir.path("tool.sc");
    let mut tool = sized_amalgam_tool(&file);
    let mut s = target();
    let id = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Depth": "4 mm"}, "seeds": [seed("a")], "remove_from": "Plate"}))["feature"].as_u64().unwrap();
    assert!((volume(&s, "Plate") - (100_000.0 - 140.0)).abs() < 1e-6);
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"parameters": {"Depth": "5 mm"}}}));
    assert!((volume(&s, "Plate") - (100_000.0 - 175.0)).abs() < 1e-6);
    run(&mut tool, "timeline.edit", json!({"feature": "Cutter blank", "set": {"length": "9 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    s.refresh();
    assert!((volume(&s, "Plate") - (100_000.0 - 175.0)).abs() < 1e-6);
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"parameters": {"Depth": "6 mm"}}}));
    assert!((volume(&s, "Plate") - (100_000.0 - 270.0)).abs() < 1e-6);
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"tool": {"source": {"parameters": {"Depth": "4 mm"}}}}}));
    assert!((volume(&s, "Plate") - (100_000.0 - 180.0)).abs() < 1e-6);
    run(&mut s, "timeline.edit", json!({"feature": id, "set": {"tool.source.parameters.Depth": "2 mm"}}));
    assert!((volume(&s, "Plate") - (100_000.0 - 90.0)).abs() < 1e-6);
    drop(dir);
    let before = s.doc.to_json();
    let error = s.execute("timeline.edit", &json!({"feature": id, "set": {"parameters": {"Depth": "3 mm"}}})).unwrap_err().to_string();
    assert!(!error.is_empty() && error.contains("tool.sc"), "{error}");
    assert_eq!(s.doc.to_json(), before);
    assert!((volume(&s, "Plate") - (100_000.0 - 90.0)).abs() < 1e-6);
}

// ---- New bodies: linked definitions, seed ownership and frozen sources ----

/// An original square-nut fixture: (Size + 2) square, 2 mm thick, with a Size bore.
/// Its New body volume is 2*(Size+2)^2 - PI*Size^2/2. Optional Cup roles retain the
/// earlier hand-derived Remove/Add neighbour: the plate loses 54*PI at each seed.
fn new_body_tool(path: &str, mixed: bool) -> Session {
    let mut tool = Session::default();
    run(&mut tool, "parameters.add", json!({"name": "Size", "expression": "3 mm"}));
    run(&mut tool, "solid.box", json!({"length": "Size + 2 mm", "width": "Size + 2 mm", "height": 2, "body_name": "Nut", "name": "Nut blank"}));
    run(&mut tool, "solid.cylinder", json!({"diameter": "Size", "height": 2, "base": [2.5, 2.5, 0], "operation": "cut", "targets": ["Nut"]}));
    if mixed {
        run(&mut tool, "solid.cylinder", json!({"base": [0, 0, -4], "radius": 6, "height": 4, "body_name": "Pocket", "operation": "new"}));
        run(&mut tool, "solid.cylinder", json!({"base": [0, 0, -4], "radius": 3, "height": 10, "body_name": "Boss", "operation": "new"}));
        run(&mut tool, "solid.amalgam_tag", json!({"remove": "Pocket", "add": "Boss", "new": "Nut", "name": "Cup and nut"}));
    } else {
        run(&mut tool, "solid.amalgam_tag", json!({"new": "Nut", "name": "Square nut"}));
    }
    run(&mut tool, "file.save", json!({"path": path}));
    tool
}

fn new_places(s: &Session, owner: u64) -> (u64, std::collections::BTreeMap<String, u64>) {
    s.doc.amalgam_new.iter().find_map(|(component, link)| link.occurrences.get(&owner).map(|places| (*component, places.clone()))).unwrap()
}

fn stored_seeds(s: &Session, owner: u64) -> Vec<solidcraft_doc::amalgam::AmalgamSeed> {
    match &s.doc.feature(owner).unwrap().kind {
        FeatureKind::Amalgamate { seeds, .. } => seeds.clone(),
        _ => panic!("not an Amalgamate"),
    }
}

/// Five M3 nuts from each of two Amalgamates share one definition: 5+5=10 in one
/// parts-list row. One M4 nut is another definition and a second row, without targets.
#[test]
fn ten_m3_amalgam_nuts_are_one_parts_list_row_and_a_second_size_is_another() {
    let dir = crate::tests::Folder::new("amalgamate-new-bom");
    let file = dir.path("nut.sc");
    new_body_tool(&file, false);
    let mut s = Session::default();
    seeds(&mut s, &[("a", 0.0, 0.0), ("b", 20.0, 0.0), ("c", 40.0, 0.0), ("d", 60.0, 0.0), ("e", 80.0, 0.0)]);
    let places: Vec<_> = ["a", "b", "c", "d", "e"].into_iter().map(seed).collect();
    let first = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Size": 3}, "seeds": places}))["feature"].as_u64().unwrap();
    let second = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Size": 3}, "seeds": places}))["feature"].as_u64().unwrap();
    let other = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Size": 4}, "seeds": [seed("a")]}))["feature"].as_u64().unwrap();
    let component = new_places(&s, first).0;
    assert_eq!(new_places(&s, second).0, component);
    assert_ne!(new_places(&s, other).0, component);
    assert_eq!(s.doc.amalgam_new.len(), 2);
    assert_eq!(s.doc.occurrences.len(), 11);
    let other_component = new_places(&s, other).0;
    let bom = run(&mut s, "assembly.bom", json!({}));
    let rows = bom["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{bom}");
    assert_eq!(rows.iter().find(|row| row["components"] == json!([component])).unwrap()["count"], 10);
    assert_eq!(rows.iter().find(|row| row["components"] == json!([other_component])).unwrap()["count"], 1);
    assert!(s.model.results.iter().all(|result| result.error.is_none()));
}

/// Removing `a` and reordering `b,c` keeps `b`'s id, name and hidden path, plus the
/// shared definition look (the current appearance model has no per-occurrence look).
/// Translating the seed sketch by (10,20,0) moves `b` from (75,75,10) to (85,95,10).
#[test]
fn new_occurrences_follow_seed_keys_and_keep_visibility_and_definition_looks() {
    let dir = crate::tests::Folder::new("amalgamate-new-seeds");
    let file = dir.path("nut.sc");
    new_body_tool(&file, false);
    let mut s = target();
    // A third named seed already exists before the feature that will start using it.
    let sketch = s.doc.find_feature("Seeds").unwrap().id;
    run(&mut s, "sketch.point", json!({"sketch": sketch, "point": [45, 45], "id": "c"}));
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a"), seed("b")]}))["feature"].as_u64().unwrap();
    let old = stored_seeds(&s, owner);
    let b_key = old[1].key().unwrap();
    let (_, before) = new_places(&s, owner);
    let b = before[&b_key];
    let name = s.doc.occurrences.iter().find(|o| o.id == b).unwrap().name.clone();
    assert!(name.ends_with(&format!("@F{owner}:{b_key}")));
    run(&mut s, "appearance.assign", json!({"components": [name], "color": "#d04040"}));
    run(&mut s, "browser.visibility", json!({"paths": [[b]], "visible": false}));
    let appearances = s.doc.appearances.clone();
    let c = solidcraft_doc::amalgam::AmalgamSeed::Frame {
        frame: AlignFrame::SketchPoint { sketch: solidcraft_doc::SketchId(sketch), point: "c".into() },
    };
    run(&mut s, "timeline.edit", json!({"feature": owner, "set": {"seeds": [c, old[1]]}}));
    let (_, after) = new_places(&s, owner);
    assert_eq!(after[&b_key], b);
    assert!(!s.doc.occurrences.iter().any(|o| o.id == before[&old[0].key().unwrap()]));
    assert_eq!(s.doc.occurrences.iter().find(|o| o.id == b).unwrap().name, name);
    assert_eq!(s.doc.appearances, appearances);
    assert!(s.visibility.hidden_occurrences.contains(&vec![b]));
    let mut kind = serde_json::to_value(&s.doc.feature(sketch).unwrap().kind).unwrap();
    kind["plane"]["origin"] = json!([10, 20, 10]);
    run(&mut s, "timeline.edit", json!({"feature": sketch, "set": {"plane": kind["plane"]}}));
    let pose = s.doc.occurrences.iter().find(|o| o.id == b).unwrap().transform;
    assert_eq!(pose[3], [85.0, 95.0, 10.0, 1.0]);
    assert_eq!(new_places(&s, owner).1[&b_key], b);
    let stable = s.doc.clone();
    s.refresh();
    assert_eq!(*s.doc, *stable, "an unchanged refresh allocates no placements");
}

/// New has no effect on the Cup's ordered booleans: both choices leave 100000-54*PI.
/// A quarter turn sends x to y; flipping reverses z, for the linked body and booleans alike.
#[test]
fn new_is_optional_and_uses_the_same_turns_and_flip_as_remove_and_add() {
    let dir = crate::tests::Folder::new("amalgamate-new-motion");
    let file = dir.path("cup.sc");
    new_body_tool(&file, true);
    for include in [false, true] {
        let mut s = target();
        let owner = run(
            &mut s,
            "solid.amalgamate",
            json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate", "new": include}),
        )["feature"]
            .as_u64()
            .unwrap();
        assert!((volume(&s, "Plate") - (100_000.0 - 54.0 * PI)).abs() < 1e-3);
        assert_eq!(s.doc.occurrences.len(), usize::from(include));
        run(&mut s, "timeline.edit", json!({"feature": owner, "set": {"new": !include}}));
        assert_eq!(s.doc.occurrences.len(), usize::from(!include));
        assert!((volume(&s, "Plate") - (100_000.0 - 54.0 * PI)).abs() < 1e-3);
    }
    let mut s = target();
    let owner = run(
        &mut s,
        "solid.amalgamate",
        json!({"path": file, "seeds": [seed("a")], "turns": 1, "flip": true, "remove_from": "Plate", "add_to": "Plate"}),
    )["feature"]
        .as_u64()
        .unwrap();
    let occurrence = *new_places(&s, owner).1.values().next().unwrap();
    let pose = s.doc.occurrences.iter().find(|o| o.id == occurrence).unwrap().transform;
    let want = [[0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0], [25.0, 25.0, 10.0, 1.0]];
    for (got, expected) in pose.iter().flatten().zip(want.iter().flatten()) {
        assert!((got - expected).abs() < 1e-12, "{pose:?}");
    }
    let link = &s.doc.links[&new_places(&s, owner).0];
    let FeatureKind::Import { records: Some(records), .. } = &s.doc.feature(link.feature).unwrap().kind else { panic!("no records") };
    assert_eq!(records.bodies.len(), 1);
    assert_eq!(records.bodies[0].name, "Nut", "Remove/Add never enter the linked component");
}

/// Suppression/deletion remove only that owner's placements. Undo restores their original
/// ids; saving without linked bodies still embeds these partial definitions and their map.
#[test]
fn new_occurrences_follow_suppression_deletion_undo_and_reopening_without_the_source() {
    let dir = crate::tests::Folder::new("amalgamate-new-life");
    let file = dir.path("nut.sc");
    let destination = dir.path("assembly.sc");
    new_body_tool(&file, false);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a"), seed("b")]}))["feature"].as_u64().unwrap();
    let second = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")]}))["feature"].as_u64().unwrap();
    let before = new_places(&s, owner);
    for command in ["timeline.suppress", "timeline.delete"] {
        run(&mut s, command, json!({"feature": owner, "suppressed": true}));
        assert_eq!(s.doc.occurrences.len(), 1);
        assert_eq!(new_places(&s, second).0, before.0);
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(new_places(&s, owner), before);
        assert_eq!(s.doc.occurrences.len(), 3);
    }
    run(&mut s, "timeline.suppress", json!({"feature": owner, "suppressed": true}));
    run(&mut s, "timeline.suppress", json!({"feature": second, "suppressed": true}));
    assert!(s.doc.occurrences.is_empty());
    assert_eq!(bodies(&s), ["Plate"]);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(new_places(&s, owner), before);
    run(&mut s, "file.save", json!({"path": destination, "linked_bodies": false}));
    let bytes = std::fs::read(&destination).unwrap();
    drop(dir);
    let mut opened = Session::opened(solidcraft_io::read_design(&bytes).unwrap(), None);
    opened.refresh();
    assert_eq!(new_places(&opened, owner), before);
    assert_eq!(opened.doc.occurrences.len(), 3);
    assert!(opened.model.results.iter().all(|result| result.error.is_none()));
}

/// A disk edit changes neither definition nor boolean snapshot on refresh. Other link
/// commands refuse before reading the whole tool into this New-only definition.
#[test]
fn new_definitions_stay_frozen_and_link_commands_cannot_split_the_tool_snapshot() {
    let dir = crate::tests::Folder::new("amalgamate-new-links");
    let file = dir.path("cup.sc");
    let mut tool = new_body_tool(&file, true);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    let component = new_places(&s, owner).0;
    let snapshot = s.doc.amalgam_new[&component].tool.clone();
    run(&mut tool, "timeline.edit", json!({"feature": "Nut blank", "set": {"height": "3 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    s.refresh();
    assert_eq!(s.doc.amalgam_new[&component].tool, snapshot);
    let second = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("b")], "remove_from": "Plate", "add_to": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    assert_eq!(new_places(&s, second).0, component);
    for (command, params) in [
        ("component.relink", json!({"component": component, "path": file})),
        ("component.set_link_parameters", json!({"component": component, "parameters": {"Size": "4 mm"}})),
        ("component.link_mode", json!({"component": component, "structure": true})),
        ("component.break_link", json!({"component": component})),
        ("component.replace_with_link", json!({"component": component, "path": file})),
    ] {
        let before = s.doc.to_json();
        let error = s.execute(command, &params).unwrap_err().to_string();
        assert!(error.contains("Remove and Add snapshot"), "{command}: {error}");
        assert_eq!(s.doc.to_json(), before, "{command}");
    }
    assert_eq!(s.doc.amalgam_new[&component].tool, snapshot);
    assert!((volume(&s, "Plate") - (100_000.0 - 108.0 * PI)).abs() < 1e-3);
    for params in [json!({"component": component}), json!({"components": [component]}), json!({})] {
        let reply = run(&mut s, "component.update_links", params);
        assert!(reply["failed"].as_array().unwrap().is_empty(), "{reply}");
    }
    // Nut blank grows from 5*5*2 to 5*5*3; its bore still removes pi*1.5²*2.
    let nut = s.model.state().bodies.iter().find(|b| s.doc.model_body_component(b) == component).unwrap().name.clone();
    assert!((volume(&s, &nut) - (75.0 - 4.5 * PI)).abs() < 1e-3);
    assert_ne!(s.doc.amalgam_new[&component].tool, snapshot);
    assert!((volume(&s, "Plate") - (100_000.0 - 108.0 * PI)).abs() < 1e-3);
}

/// Equal geometry in two configuration rows still names two selections; a second tag names
/// a third definition. Repeating the same row/tag shares its definition, not its occurrences.
#[test]
fn new_definitions_distinguish_tool_tags_and_configuration_rows() {
    let dir = crate::tests::Folder::new("amalgamate-new-definition-key");
    let file = dir.path("nut.sc");
    let mut tool = new_body_tool(&file, false);
    run(&mut tool, "solid.amalgam_tag", json!({"new": "Nut", "name": "Other tag"}));
    run(&mut tool, "config.configure", json!({"params": ["Size"]}));
    run(&mut tool, "config.row", json!({"name": "Other row", "values": {"Size": "3 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    let mut s = target();
    let mut components = Vec::new();
    for (tag, row) in [("Square nut", "Default"), ("Square nut", "Other row"), ("Other tag", "Default"), ("Square nut", "Default")] {
        let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": tag, "configuration": row, "seeds": [seed("a")]}))["feature"]
            .as_u64()
            .unwrap();
        components.push(new_places(&s, owner).0);
    }
    assert_eq!(components[0], components[3]);
    assert_ne!(components[0], components[1]);
    assert_ne!(components[0], components[2]);
    assert_ne!(components[1], components[2]);
    assert_eq!(s.doc.occurrences.len(), 4);
    assert_eq!(s.doc.amalgam_new.len(), 3);
}

/// An open 10 x 10 square extruded 10 mm has four open walls, permitted for New alone.
/// Its definition stays a surface; the neighbouring solid Plate stays 100000 mm³.
#[test]
fn new_only_tools_accept_surfaces_and_keep_existing_solid_targets_unchanged() {
    let dir = crate::tests::Folder::new("amalgamate-new-surface");
    let file = dir.path("surface.sc");
    let mut tool = Session::default();
    run(&mut tool, "sketch.create", json!({"plane": "XY", "name": "Square"}));
    run(&mut tool, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [10, 10]}));
    run(&mut tool, "sketch.finish", json!({}));
    run(&mut tool, "surface.extrude", json!({"sketch": "Square", "distance": "10 mm", "body_name": "Walls"}));
    run(&mut tool, "solid.amalgam_tag", json!({"new": "Walls"}));
    run(&mut tool, "file.save", json!({"path": file}));
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")]}))["feature"].as_u64().unwrap();
    let component = new_places(&s, owner).0;
    let body = s.model.state().bodies.iter().find(|b| s.doc.model_body_component(b) == component).unwrap().clone();
    assert!(!body.is_closed());
    assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
    assert!(s.model.results.iter().all(|result| result.error.is_none()));
    let before = s.doc.to_json();
    assert!(s.execute("solid.amalgamate", &json!({"path": file, "seeds": [seed("b")], "remove_from": "Plate"})).is_err());
    assert_eq!(s.doc.to_json(), before);
}

/// The common source reader refuses a cycle before New components or occurrences are made.
#[test]
fn a_new_only_tool_cannot_link_back_to_its_destination() {
    let dir = crate::tests::Folder::new("amalgamate-new-cycle");
    let destination = dir.path("destination.sc");
    let file = dir.path("nut.sc");
    let mut s = target();
    run(&mut s, "file.save", json!({"path": destination}));
    let mut tool = new_body_tool(&file, false);
    run(&mut tool, "component.insert_design", json!({"path": destination, "name": "Destination"}));
    run(&mut tool, "file.save", json!({"path": file}));
    let before = s.doc.to_json();
    let error = s.execute("solid.amalgamate", &json!({"path": file, "seeds": [seed("a")]})).unwrap_err();
    assert!(matches!(error, crate::EngineError::LinkCycle { .. }), "{error}");
    assert_eq!(s.doc.to_json(), before);
    assert!(s.doc.amalgam_new.is_empty());
}

/// A tool first used with New disabled is still frozen: later enabling New or placing it
/// again must use that snapshot, not a changed disk file with a different Nut height.
#[test]
fn disabling_new_does_not_let_a_later_placement_split_the_frozen_snapshot() {
    let dir = crate::tests::Folder::new("amalgamate-new-disabled-snapshot");
    let file = dir.path("nut.sc");
    let mut tool = new_body_tool(&file, false);
    let mut s = target();
    let first = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")], "new": false}))["feature"].as_u64().unwrap();
    let FeatureKind::Amalgamate { tool: snapshot, .. } = &s.doc.feature(first).unwrap().kind else { panic!("not an Amalgamate") };
    let records = snapshot.records.clone();
    run(&mut tool, "timeline.edit", json!({"feature": "Nut blank", "set": {"height": "3 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    let second = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("b")]}))["feature"].as_u64().unwrap();
    let component = new_places(&s, second).0;
    assert_eq!(s.doc.amalgam_new[&component].tool.records, records);
    run(&mut s, "timeline.edit", json!({"feature": first, "set": {"new": true}}));
    assert_eq!(new_places(&s, first).0, component);
    assert_eq!(s.doc.occurrences.len(), 2);
    assert_eq!(s.doc.amalgam_new[&component].tool.records, records);
}

/// Saving the receiver changes how paths are filed, not which definition a later placement
/// uses. Reopening and placing by the same absolute tool path still shares one definition.
#[test]
fn saving_and_opening_keep_the_new_definition_key_for_later_placements() {
    let dir = crate::tests::Folder::new("amalgamate-new-file-key");
    let file = dir.path("nut.sc");
    let destination = dir.path("assembly.sc");
    new_body_tool(&file, false);
    let mut s = target();
    let first = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")]}))["feature"].as_u64().unwrap();
    let component = new_places(&s, first).0;
    run(&mut s, "file.save", json!({"path": destination}));
    let second = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("b")]}))["feature"].as_u64().unwrap();
    assert_eq!(new_places(&s, second).0, component);
    run(&mut s, "file.save", json!({"path": destination}));
    let mut opened = Session::default();
    run(&mut opened, "file.open", json!({"path": destination}));
    let third = run(&mut opened, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")]}))["feature"].as_u64().unwrap();
    assert_eq!(new_places(&opened, third).0, component);
    assert_eq!(opened.doc.amalgam_new.len(), 1);
    assert_eq!(opened.doc.occurrences.len(), 3);
}

/// Two Cup copies originally remove 2*(144-90)*pi. After the edit each removes
/// 4*7²*pi and adds 10*4²*pi: the plate is 100000-72*pi. The New nut changes
/// from 2*5²-2*pi*1.5² to 2*6²-2*pi*2². The independent 7*5*3 block becomes
/// 7*5*4=140; all three changes undo together, retaining occurrence identity.
#[test]
fn update_links_refreshes_every_role_and_owner_in_one_undo_step() {
    let dir = crate::tests::Folder::new("amalgamate-update-whole-tool");
    let file = dir.path("tool.sc");
    let other_file = dir.path("block.sc");
    let mut tool = new_body_tool(&file, true);
    let mut other = Session::default();
    let block = run(&mut other, "solid.box", json!({"length": 7, "width": 5, "height": 3, "body_name": "Block"}))["feature"].as_u64().unwrap();
    run(&mut other, "file.save", json!({"path": other_file}));
    let mut s = target();
    let a = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    let b = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("b")], "remove_from": "Plate", "add_to": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    run(&mut s, "component.insert_design", json!({"path": other_file, "translate": [200, 0, 0]}));
    let component = new_places(&s, a).0;
    let occurrence = *new_places(&s, b).1.values().next().unwrap();
    s.doc_mut().occurrences.iter_mut().find(|o| o.id == occurrence).unwrap().name = "Second nut".into();
    run(&mut s, "browser.visibility", json!({"paths": [[occurrence]], "visible": false}));
    let occurrences = s.doc.occurrences.clone();
    let before = s.doc.clone();
    run(&mut tool, "parameters.change", json!({"name": "Size", "expression": "4 mm"}));
    for (name, radius) in [("Pocket", 7), ("Boss", 4)] {
        let id = tool.doc.features.iter().find(|f| f.body_names.iter().any(|n| n == name)).unwrap().id;
        run(&mut tool, "timeline.edit", json!({"feature": id, "set": {"radius": radius.to_string()}}));
    }
    run(&mut tool, "file.save", json!({"path": file}));
    run(&mut other, "timeline.edit", json!({"feature": block, "set": {"height": "4 mm"}}));
    run(&mut other, "file.save", json!({"path": other_file}));
    // Disk edits and a refresh never change the downstream design.
    s.refresh();
    assert_eq!(s.doc, before);
    let steps = s.undo.len();
    let reply = run(&mut s, "component.update_links", json!({}));
    assert!(reply["failed"].as_array().unwrap().is_empty(), "{reply}");
    assert_eq!(s.undo.len(), steps + 1);
    assert_eq!(s.doc.occurrences, occurrences);
    assert!(s.visibility.hidden_occurrences.contains(&vec![occurrence]));
    assert_eq!(new_places(&s, b).0, component);
    assert!((volume(&s, "Plate") - (100_000.0 - 72.0 * PI)).abs() < 1e-3);
    let nut = s.model.state().bodies.iter().find(|body| s.doc.model_body_component(body) == component).unwrap().name.clone();
    assert!((volume(&s, &nut) - (72.0 - 8.0 * PI)).abs() < 1e-3);
    let updated = s.doc.clone();
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc, before);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(s.doc, updated);
}

/// Remove-only tools have no component. A scoped refresh changes only the selected
/// tool's 4³ pocket to 5*4*4=80, while the other tool still removes 54*pi.
#[test]
fn update_links_can_select_tools_without_new_and_retains_a_copy_edge_name() {
    let dir = crate::tests::Folder::new("amalgamate-update-seed-fillet");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut tool = Session::default();
    run(&mut tool, "file.open", json!({"path": file}));
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("b")], "remove_from": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Cup", "seeds": [seed("a")], "remove_from": "Plate", "add_to": "Plate"}));
    let round = run(&mut s, "solid.fillet", json!({"body": "Plate", "edges": [[85, 73, 8]], "radius": 1}))["feature"].as_u64().unwrap();
    let edges = s.doc.feature(round).unwrap().edge_names.clone();
    let notch = tool.doc.features.iter().find(|f| f.body_names.iter().any(|n| n == "Notch")).unwrap().id;
    run(&mut tool, "timeline.edit", json!({"feature": notch, "set": {"length": "5 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    let reply = run(&mut s, "component.update_links", json!({"amalgams": [owner]}));
    assert_eq!(reply["updated"].as_array().unwrap().len(), 1, "{reply}");
    assert_eq!(s.doc.feature(round).unwrap().edge_names, edges);
    assert!(s.model.result(round).unwrap().error.is_none());
    // Concave vertical radius-1 round restores (1-pi/4)*4 = 4-pi.
    assert!((volume(&s, "Plate") - (100_000.0 - 80.0 - 54.0 * PI + 4.0 - PI)).abs() < 1e-3);
    assert!(s.doc.amalgam_new.is_empty());
    // The call without selection also finds this component-free tool. A 6*4*4
    // pocket removes 96 mm³; the Cup and the round keep their previous contributions.
    run(&mut tool, "timeline.edit", json!({"feature": notch, "set": {"length": "6 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    let all = run(&mut s, "component.update_links", json!({}));
    assert!(all["failed"].as_array().unwrap().is_empty(), "{all}");
    assert!((volume(&s, "Plate") - (100_000.0 - 96.0 - 54.0 * PI + 4.0 - PI)).abs() < 1e-3);
    assert_eq!(s.doc.feature(round).unwrap().edge_names, edges);
}

/// Inspection reads no geometry and changes no history. Each original nut is
/// 2*5²-2*pi*1.5²; a missing file remains inspectable from the stored snapshot.
#[test]
fn inspect_reports_tools_seeds_occurrences_and_disk_status_without_changing_the_design() {
    let dir = crate::tests::Folder::new("amalgamate-inspect");
    let file = dir.path("nut.sc");
    let moved = dir.path("moved.sc");
    let mut tool = new_body_tool(&file, false);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "parameters": {"Size": 3}, "seeds": [seed("a"), seed("b")]}))["feature"]
        .as_u64()
        .unwrap();
    let before = s.doc.clone();
    let steps = s.undo.len();
    let row = run(&mut s, "amalgam.inspect", json!({"feature": owner}))["amalgams"][0].clone();
    assert_eq!(row["file"], file);
    assert_eq!(row["tag"], "Square nut");
    assert_eq!(row["parameters"]["Size"], "3");
    assert_eq!(row["component"], new_places(&s, owner).0);
    assert_eq!(row["outdated"], false);
    assert_eq!(row["seeds"].as_array().unwrap().len(), 2);
    for place in row["seeds"].as_array().unwrap() {
        assert_eq!(new_places(&s, owner).1[place["name"].as_str().unwrap()], place["occurrence"].as_u64().unwrap());
        assert!(place["occurrence_name"].is_string());
        assert_eq!(place["visible"], true);
    }
    run(&mut tool, "timeline.edit", json!({"feature": "Nut blank", "set": {"height": "3 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    assert_eq!(run(&mut s, "amalgam.inspect", json!({}))["amalgams"][0]["outdated"], true);
    assert_eq!(run(&mut s, "component.links", json!({}))["amalgams"][0]["outdated"], true);
    std::fs::rename(&file, moved).unwrap();
    let missing = run(&mut s, "amalgam.inspect", json!({"feature": owner}));
    assert_eq!(missing["amalgams"][0]["state"], "missing");
    assert!(missing["amalgams"][0]["outdated"].is_null());
    assert!(missing["amalgams"][0]["reason"].as_str().unwrap().contains("not found"));
    assert_eq!(s.doc, before);
    assert_eq!(s.undo.len(), steps);
}

/// A failed tool always keeps its original nut (2*5²-2*pi*1.5²) and every
/// owner's snapshot. An ordinary 7*5*3 block still updates to 7*5*4=140 mm³.
/// Each failure is caused by one explicit edit; no topology outcome is inferred.
#[test]
fn tool_update_failures_are_atomic_and_do_not_block_other_links() {
    for reason in ["missing", "tag", "row", "circle", "new target", "lost target", "seed", "tool circle"] {
        let dir = crate::tests::Folder::new("amalgamate-update-failures");
        let file = dir.path("tool.sc");
        let other_file = dir.path("block.sc");
        let own = dir.path("receiver.sc");
        let mut tool = new_body_tool(&file, reason == "lost target");
        run(&mut tool, "config.configure", json!({"params": ["Size"]}));
        run(&mut tool, "file.save", json!({"path": file}));
        let mut other = Session::default();
        let block = run(&mut other, "solid.box", json!({"length": 7, "width": 5, "height": 3, "body_name": "Block"}))["feature"].as_u64().unwrap();
        run(&mut other, "file.save", json!({"path": other_file}));
        let mut s = target();
        let mut owners = Vec::new();
        for point in ["a", "b"] {
            let mut p = json!({"path": file, "configuration": "Default", "seeds": [seed(point)]});
            if reason == "lost target" {
                p["remove_from"] = json!("Plate");
                p["add_to"] = json!("Plate");
            }
            owners.push(run(&mut s, "solid.amalgamate", p)["feature"].as_u64().unwrap());
        }
        let ordinary = run(&mut s, "component.insert_design", json!({"path": other_file, "translate": [200, 0, 0]}))["component"].as_u64().unwrap();
        let healthy = if reason == "seed" {
            let owner = run(
                &mut s,
                "solid.amalgamate",
                json!({"path": file, "configuration": "Default", "parameters": {"Size": 4}, "seeds": [seed("a")]}),
            )["feature"]
                .as_u64()
                .unwrap();
            Some(new_places(&s, owner).0)
        } else {
            None
        };
        run(&mut s, "file.save", json!({"path": own}));
        let tag = tool.doc.features.iter().find(|f| matches!(f.kind, FeatureKind::AmalgamTag { .. })).unwrap().id;
        match reason {
            "missing" => std::fs::rename(&file, dir.path("moved.sc")).unwrap(),
            "tag" => {
                tool.doc_mut().feature_mut(tag).unwrap().name = "Renamed tag".into();
                run(&mut tool, "file.save", json!({"path": file}));
            }
            "row" => {
                tool.doc_mut().configs.rows.clear();
                std::fs::write(&file, solidcraft_io::write_design(&tool.doc).unwrap()).unwrap();
            }
            "circle" | "tool circle" => {
                // Inject a hostile saved graph: creating this circle through a command
                // would already refuse it before the update gets a chance to read it.
                let mut path = own.clone();
                if reason == "tool circle" {
                    // The intermediate design has no component links: only its embedded
                    // Amalgamate source closes the loop back to the receiver.
                    let middle_file = dir.path("middle.sc");
                    let mut middle = (*s.doc).clone();
                    middle.links.clear();
                    middle.amalgam_new.clear();
                    for f in &mut middle.features {
                        if let FeatureKind::Amalgamate { tool, .. } = &mut f.kind {
                            tool.source.path = own.clone();
                            tool.new = false;
                        }
                    }
                    std::fs::write(&middle_file, solidcraft_io::write_design(&middle).unwrap()).unwrap();
                    path = middle_file;
                }
                let component = tool.doc_mut().add_component_unplaced(Some("Loop"), 0).unwrap();
                tool.doc_mut().links.insert(component, solidcraft_doc::DesignLink { path, ..Default::default() });
                std::fs::write(&file, solidcraft_io::write_design(&tool.doc).unwrap()).unwrap();
            }
            "new target" => {
                run(&mut tool, "timeline.edit", json!({"feature": tag, "set": {"new": [], "add": ["Nut"]}}));
                run(&mut tool, "file.save", json!({"path": file}));
            }
            "lost target" => {
                // A hostile saved reference in just one owner must retain both owners.
                if let FeatureKind::Amalgamate { remove_from, .. } = &mut s.doc_mut().feature_mut(owners[1]).unwrap().kind {
                    *remove_from = names(&["Gone plate"]);
                }
                s.refresh();
                run(&mut tool, "parameters.change", json!({"name": "Size", "expression": "4 mm"}));
                run(&mut tool, "file.save", json!({"path": file}));
            }
            "seed" => {
                if let FeatureKind::Amalgamate { seeds, .. } = &mut s.doc_mut().feature_mut(owners[1]).unwrap().kind {
                    *seeds = vec![solidcraft_doc::amalgam::AmalgamSeed::SavedOrigin { origin: u64::MAX }];
                }
                s.refresh();
                run(&mut tool, "timeline.edit", json!({"feature": "Nut blank", "set": {"height": "3 mm"}}));
                run(&mut tool, "file.save", json!({"path": file}));
            }
            _ => unreachable!(),
        }
        let failing_component = new_places(&s, owners[0]).0;
        let definition = s.doc.amalgam_new[&failing_component].clone();
        let snapshots: Vec<_> = owners.iter().map(|id| s.doc.feature(*id).unwrap().kind.clone()).collect();
        run(&mut other, "timeline.edit", json!({"feature": block, "set": {"height": "4 mm"}}));
        run(&mut other, "file.save", json!({"path": other_file}));
        let reply = run(&mut s, "component.update_links", json!({}));
        assert_eq!(reply["failed"].as_array().unwrap().len(), 1, "{reason}: {reply}");
        assert_eq!(reply["failed"][0]["feature"], owners[0]);
        let error = reply["failed"][0]["error"].as_str().unwrap();
        let expected = match reason {
            "missing" => "not found",
            "tag" => "Amalgam Tag",
            "row" => "configuration",
            "circle" | "tool circle" => "cycle",
            "new target" => "add_to",
            "seed" => "joint origin",
            _ => "Gone plate",
        };
        assert!(error.to_lowercase().contains(&expected.to_lowercase()), "{reason}: {error}");
        assert_eq!(s.doc.amalgam_new[&failing_component], definition, "{reason}");
        if let Some(component) = healthy {
            // The independent size-4 tool still takes the height edit: 6*6*3-2*pi*2².
            let nut = s.model.state().bodies.iter().find(|b| s.doc.model_body_component(b) == component).unwrap().name.clone();
            assert!((volume(&s, &nut) - (108.0 - 8.0 * PI)).abs() < 1e-3);
        }
        for (id, snapshot) in owners.iter().zip(snapshots) {
            assert_eq!(s.doc.feature(*id).unwrap().kind, snapshot, "{reason}");
        }
        let block = s.model.state().bodies.iter().find(|b| s.doc.model_body_component(b) == ordinary).unwrap().name.clone();
        assert!((volume(&s, &block) - 140.0).abs() < 1e-6, "{reason}");
    }
}

/// Missing one New seed must not discard an unrelated pattern's count/spacing edit.
/// The ordinary 2 mm cube keeps its 8 mm³ and gains its third occurrence at x=40.
#[test]
fn a_missing_amalgam_seed_does_not_stop_other_component_patterns() {
    let dir = crate::tests::Folder::new("amalgamate-broken-seed-pattern");
    let file = dir.path("nut.sc");
    new_body_tool(&file, false);
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "seeds": [seed("a")]}))["feature"].as_u64().unwrap();
    let component = run(&mut s, "component.create", json!({"name": "Cube"}))["component"].as_u64().unwrap();
    run(&mut s, "solid.box", json!({"length": 2, "width": 2, "height": 2, "body_name": "Cube"}));
    run(&mut s, "component.activate", json!({"component": 0}));
    let pattern =
        run(&mut s, "solid.pattern.rectangular", json!({"components": [component], "dir1": [1, 0, 0], "count1": 2, "spacing1": 10}))["feature"]
            .as_u64()
            .unwrap();
    if let FeatureKind::Amalgamate { seeds, .. } = &mut s.doc_mut().feature_mut(owner).unwrap().kind {
        *seeds = vec![solidcraft_doc::amalgam::AmalgamSeed::SavedOrigin { origin: u64::MAX }];
    }
    // Directly edit a saved feature, as reopening a design with a missing seed would.
    let mut kind = serde_json::to_value(&s.doc.feature(pattern).unwrap().kind).unwrap();
    kind["pattern"]["count1"] = json!("3");
    kind["pattern"]["spacing1"] = json!("20");
    s.doc_mut().feature_mut(pattern).unwrap().kind = serde_json::from_value(kind).unwrap();
    s.refresh();
    let copies: Vec<_> = s.doc.occurrences.iter().filter(|o| o.component == component).collect();
    assert_eq!(copies.len(), 3);
    assert!(copies.iter().any(|o| o.transform[3][0] == 40.0));
    assert!(s.model.result(owner).unwrap().error.is_some());
    assert!((volume(&s, "Cube") - 8.0).abs() < 1e-6);
}

/// A scoped update keeps the row and overrides of each group. M3's nut grows to
/// 5*5*3-2*pi*1.5²=75-4.5*pi, while M4 stays 6*6*2-2*pi*2²=72-8*pi.
/// Both New-only tools leave the ordinary 100000 mm³ plate unchanged.
#[test]
fn tool_updates_keep_rows_parameters_and_unselected_tools_and_name_the_rows() {
    let dir = crate::tests::Folder::new("amalgamate-update-rows");
    let file = dir.path("nut.sc");
    let mut tool = new_body_tool(&file, false);
    run(&mut tool, "config.configure", json!({"params": ["Size"]}));
    run(&mut tool, "config.row", json!({"name": "Default", "rename": "M3"}));
    run(&mut tool, "config.row", json!({"name": "M4", "values": {"Size": "4 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    let mut s = target();
    let mut groups = Vec::new();
    for (row, size, point) in [("M3", 3, "a"), ("M4", 4, "b")] {
        let id = run(&mut s, "solid.amalgamate", json!({"path": file, "configuration": row, "parameters": {"Size": size}, "seeds": [seed(point)]}))["feature"].as_u64().unwrap();
        groups.push((id, new_places(&s, id).0));
    }
    assert_ne!(groups[0].1, groups[1].1);
    for ((_, component), name) in groups.iter().zip(["nut (M3)", "nut (M4)"]) {
        assert_eq!(s.doc.components.iter().find(|c| c.id == *component).unwrap().name, name);
    }
    let other = s.doc.amalgam_new[&groups[1].1].clone();
    run(&mut tool, "timeline.edit", json!({"feature": "Nut blank", "set": {"height": "3 mm"}}));
    run(&mut tool, "file.save", json!({"path": file}));
    let reply = run(&mut s, "component.update_links", json!({"component": "nut (M3)"}));
    assert_eq!(reply["updated"], json!(["nut (M3)"]));
    assert_eq!(s.doc.amalgam_new[&groups[1].1], other);
    for ((_, component), expected) in groups.iter().zip([75.0 - 4.5 * PI, 72.0 - 8.0 * PI]) {
        let nut = s.model.state().bodies.iter().find(|b| s.doc.model_body_component(b) == *component).unwrap().name.clone();
        assert!((volume(&s, &nut) - expected).abs() < 1e-3);
    }
    let inspection = run(&mut s, "amalgam.inspect", json!({}));
    for ((feature, _), row) in groups.iter().zip(["M3", "M4"]) {
        let entry = inspection["amalgams"].as_array().unwrap().iter().find(|r| r["feature"] == *feature).unwrap();
        assert_eq!(entry["configuration_name"], row);
        assert_eq!(entry["outdated"], row == "M4");
    }
    assert!((volume(&s, "Plate") - 100_000.0).abs() < 1e-6);
}

/// Adding New to a Remove-only tag is permitted without another target: the plate
/// still loses one 4³=64 pocket, and the new cylinder encloses pi*3²*10=90*pi.
/// Removing and restoring New keeps the shared component id across these updates.
#[test]
fn tool_update_can_gain_lose_and_restore_new_without_replacing_the_component() {
    let dir = crate::tests::Folder::new("amalgamate-update-gain-new");
    let file = dir.path("tool.sc");
    tool_design(&file);
    let mut tool = Session::default();
    run(&mut tool, "file.open", json!({"path": file}));
    let mut s = target();
    let owner = run(&mut s, "solid.amalgamate", json!({"path": file, "tag": "Notch", "seeds": [seed("a")], "remove_from": "Plate"}))["feature"]
        .as_u64()
        .unwrap();
    let mut component = None;
    for include in [true, false, true] {
        run(&mut tool, "timeline.edit", json!({"feature": "Notch", "set": {"new": if include { vec!["Boss"] } else { Vec::<&str>::new() }}}));
        run(&mut tool, "file.save", json!({"path": file}));
        let reply = run(&mut s, "component.update_links", json!({"amalgams": [owner]}));
        assert!(reply["failed"].as_array().unwrap().is_empty(), "{reply}");
        assert!((volume(&s, "Plate") - (100_000.0 - 64.0)).abs() < 1e-6);
        assert_eq!(s.doc.occurrences.len(), usize::from(include));
        if include {
            let id = new_places(&s, owner).0;
            if let Some(previous) = component {
                assert_eq!(id, previous);
            }
            component = Some(id);
            let boss = s.model.state().bodies.iter().find(|b| s.doc.model_body_component(b) == id).unwrap().name.clone();
            assert!((volume(&s, &boss) - 90.0 * PI).abs() < 1e-3);
        }
    }
}

/// The Deep row gives 7 mm; the override gives 4 mm. One 7*5*4 cutter
/// removes 140 mm³ from the 100,000 mm³ plate. The 7*11*3 neighbour stays 231 mm³.
#[test]
fn inspect_fill_and_place_the_same_saved_tool() {
    let dir = crate::tests::Folder::new("amalgam-inspect-file");
    let file = dir.path("tool.sc");
    let mut tool = sized_amalgam_tool(&file);
    run(&mut tool, "parameters.add", json!({"name": "Spacing", "expression": "1 in", "unit": "in"}));
    run(&mut tool, "solid.amalgam_tag", json!({"new": "Cutter", "name": "Separate cutter"}));
    run(&mut tool, "file.save", json!({"path": file}));
    let row = tool.doc.configs.rows.iter().find(|r| r.name == "Deep").unwrap().id;
    let mut s = target();
    run(&mut s, "solid.box", json!({"length": 7, "width": 11, "height": 3, "corner": [200, 0, 0], "body_name": "Neighbour", "operation": "new"}));
    s.param_check = crate::schema::ParamCheck::Strict;
    let before = s.doc.to_json();
    let undo = s.undo.len();
    let default = run(&mut s, "amalgam.inspect", json!({"path": file}));
    assert_eq!(default["tag"], "Separate cutter");
    assert_eq!(
        default["tags"],
        json!([
            {"name": "Sized cutter", "remove": ["Cutter"], "add": [], "new": []},
            {"name": "Separate cutter", "remove": [], "add": [], "new": ["Cutter"]}
        ])
    );
    let mut selection = json!({"path": file, "tag": "Sized cutter", "configuration": row});
    let deep = run(&mut s, "amalgam.inspect", selection.clone());
    assert!(deep["configurations"].as_array().unwrap().iter().any(|r| r == &json!({"id": row, "name": "Deep"})));
    let depth = |v: &Value| v["parameters"].as_array().unwrap().iter().find(|p| p["name"] == "Depth").unwrap().clone();
    assert_eq!(depth(&deep)["value"], "7 mm");
    selection["parameters"] = json!({"Depth": "4 mm"});
    let info = run(&mut s, "amalgam.inspect", selection.clone());
    assert_eq!(info["tag"], "Sized cutter");
    assert_eq!(depth(&info)["value"], "4 mm");
    assert!(depth(&info)["limits"].as_str().unwrap().contains("2 mm"));
    assert!(depth(&info)["limits"].as_str().unwrap().contains("9 mm"));
    let spacing = info["parameters"].as_array().unwrap().iter().find(|p| p["name"] == "Spacing").unwrap();
    assert_eq!(spacing["value"], "1 in");
    assert_eq!(spacing["limits"], "");
    let schema = crate::schema::output_schema_for::<crate::schema::amalgam::InspectResult>();
    assert!(crate::schema::tests::conforms(schema.as_value(), schema.as_value(), &info), "{info}");
    assert_eq!(s.doc.to_json(), before, "inspection is read-only");
    assert_eq!(s.undo.len(), undo);
    selection["seeds"] = json!([seed("a")]);
    selection["remove_from"] = json!(["Plate"]);
    let placed = run(&mut s, "solid.amalgamate", selection)["feature"].as_u64().unwrap();
    assert!(s.model.result(placed).unwrap().error.is_none());
    assert!((volume(&s, "Plate") - 99_860.0).abs() < 1e-6);
    assert!((volume(&s, "Neighbour") - 231.0).abs() < 1e-6);
}

#[test]
fn inspect_and_place_refuse_the_same_missing_untagged_and_out_of_range_tools() {
    let dir = crate::tests::Folder::new("amalgam-inspect-refusals");
    let missing = dir.path("missing.sc");
    let untagged = dir.path("untagged.sc");
    let sized = dir.path("sized.sc");
    let mut plain = Session::default();
    run(&mut plain, "solid.box", json!({"length": 2, "width": 3, "height": 4}));
    run(&mut plain, "file.save", json!({"path": untagged}));
    sized_amalgam_tool(&sized);
    let mut s = target();
    for (selection, reason) in [
        (json!({"path": missing}), "missing.sc"),
        (json!({"path": untagged}), "has no Amalgam Tag"),
        (json!({"path": sized, "parameters": {"Depth": "11 mm"}}), "Cutter depth range"),
        (json!({"path": sized, "tag": "Gone"}), "no Amalgam Tag named"),
    ] {
        let before = s.doc.to_json();
        let inspect = s.execute("amalgam.inspect", &selection).unwrap_err().to_string();
        let mut placement = selection;
        placement["seeds"] = json!([seed("a")]);
        placement["remove_from"] = json!(["Plate"]);
        let place = s.execute("solid.amalgamate", &placement).unwrap_err().to_string();
        assert!(inspect.contains(reason), "{inspect}");
        assert_eq!(inspect.replace("amalgam.inspect", "solid.amalgamate"), place);
        assert_eq!(s.doc.to_json(), before);
    }
}

#[cfg(feature = "solidcore")]
fn builtin_nut_placement() -> (Session, u64) {
    let mut s = target();
    let owner = run(
        &mut s,
        "solid.amalgamate",
        json!({"path": "builtin:press-in/nut", "configuration": "M3", "parameters": {"SheetThickness": "10 mm"},
            "seeds": [seed("a")], "remove_from": "Plate"}),
    )["feature"]
        .as_u64()
        .unwrap();
    (s, owner)
}

/// Built-in scripts and their selected rows are app resources, so no tool needs a
/// readable folder. An unknown resource names every choice and leaves history alone.
#[cfg(feature = "solidcore")]
#[test]
fn builtin_tools_inspect_and_place_without_any_file_access() {
    solidcraft_io::vfs::scoped(Some(solidcraft_io::vfs::PathScope::new([])), || {
        let mut s = target();
        let before = s.doc.clone();
        for (path, tag) in [
            ("builtin:press-in/nut", "Press-in nut"),
            ("builtin:press-in/flush-nut", "Press-in flush nut"),
            ("builtin:press-in/stud", "Press-in stud"),
            ("builtin:press-in/blind-standoff", "Press-in blind standoff"),
        ] {
            let inspected = run(&mut s, "amalgam.inspect", json!({"path": path, "configuration": "M3"}));
            assert_eq!(inspected["tag"], tag);
            assert!(inspected["configurations"].as_array().unwrap().iter().any(|row| row["name"] == "M3"));
            assert_eq!(inspected["tags"][0]["remove"], json!(["Mounting hole"]));
            assert_eq!(inspected["tags"][0]["new"], json!(["Part"]));
        }
        assert_eq!(s.doc, before);
        let unknown = "builtin:press-in/unknown";
        for (command, params) in [
            ("amalgam.inspect", json!({"path": unknown})),
            ("solid.amalgamate", json!({"path": unknown, "seeds": [seed("a")], "remove_from": "Plate"})),
        ] {
            let error = s.execute(command, &params).unwrap_err().to_string();
            assert!(error.contains("unknown built-in tool"), "{error}");
            for known in ["nut", "flush-nut", "stud", "blind-standoff"] {
                assert!(error.contains(&format!("builtin:press-in/{known}")), "{error}");
            }
            assert_eq!(s.doc, before);
        }
        let (mut placed, owner) = builtin_nut_placement();
        let status = run(&mut placed, "amalgam.inspect", json!({"feature": owner}));
        assert_eq!(status["amalgams"][0]["state"], "up_to_date");
        assert_eq!(status["amalgams"][0]["outdated"], false);
        assert_eq!(status["amalgams"][0]["file"], "builtin:press-in/nut");
    });
}

/// A diameter-4.25 hole through a 10 mm plate removes 45.15625*pi mm³.
/// Simulating a previous app's text digest changes no snapshot or body until
/// Update Links runs, which refreshes the digest with the same selected row.
#[cfg(feature = "solidcore")]
#[test]
fn builtins_report_changed_text_but_keep_the_snapshot_until_update_links() {
    solidcraft_io::vfs::scoped(Some(solidcraft_io::vfs::PathScope::new([])), || {
        let (mut s, owner) = builtin_nut_placement();
        let component = new_places(&s, owner).0;
        let old = solidcraft_doc::DesignLink::file_digest(b"previous app's tool script");
        if let FeatureKind::Amalgamate { tool, .. } = &mut s.doc_mut().feature_mut(owner).unwrap().kind {
            tool.source.file_sha256 = Some(old.clone());
        }
        s.doc_mut().amalgam_new.get_mut(&component).unwrap().tool.source.file_sha256 = Some(old.clone());
        s.doc_mut().links.get_mut(&component).unwrap().file_sha256 = Some(old);
        let snapshot = s.doc.amalgam_new[&component].tool.records.clone();
        let occurrences = new_places(&s, owner).1;
        s.refresh();
        let before = s.doc.clone();
        for command in ["amalgam.inspect", "component.links"] {
            let status = run(&mut s, command, json!({}));
            assert_eq!(status["amalgams"][0]["state"], "out_of_date");
            assert_eq!(status["amalgams"][0]["outdated"], true);
            assert_eq!(s.doc, before, "checking the app's digest changes nothing");
        }
        assert_eq!(s.doc.amalgam_new[&component].tool.records, snapshot);
        assert!((volume(&s, "Plate") - (100_000.0 - 45.15625 * PI)).abs() < 1e-6);
        let reply = run(&mut s, "component.update_links", json!({"amalgams": [owner]}));
        assert!(reply["failed"].as_array().unwrap().is_empty(), "{reply}");
        assert_eq!(reply["updated"].as_array().unwrap().len(), 1, "{reply}");
        let status = run(&mut s, "amalgam.inspect", json!({"feature": owner}));
        assert_eq!(status["amalgams"][0]["outdated"], false);
        assert_eq!(status["amalgams"][0]["state"], "up_to_date");
        assert_eq!(s.doc.amalgam_new[&component].tool.source.file_sha256, super::amalgam_builtin::digest("builtin:press-in/nut"));
        assert_eq!(s.doc.amalgam_new[&component].tool.records, snapshot);
        assert_eq!(new_places(&s, owner).1, occurrences);
        assert!((volume(&s, "Plate") - (100_000.0 - 45.15625 * PI)).abs() < 1e-6);
    });
}

/// Saved paths are resource names, including a resource absent from a later build.
/// Its embedded records still drill the same 45.15625*pi hole without a source file.
#[cfg(feature = "solidcore")]
#[test]
fn saving_reopening_and_save_as_keep_builtin_paths_and_unavailable_snapshots() {
    let dir = crate::tests::Folder::new("amalgamate-builtin-lifecycle");
    for (index, path) in ["builtin:press-in/nut", "builtin:press-in/absent-in-this-build"].into_iter().enumerate() {
        let (mut s, owner) = builtin_nut_placement();
        let component = new_places(&s, owner).0;
        if let FeatureKind::Amalgamate { tool, .. } = &mut s.doc_mut().feature_mut(owner).unwrap().kind {
            tool.source.path = path.into();
        }
        s.doc_mut().amalgam_new.get_mut(&component).unwrap().tool.source.path = path.into();
        s.doc_mut().links.get_mut(&component).unwrap().path = path.into();
        let imported = s.doc.links[&component].feature;
        if let FeatureKind::Import { file, .. } = &mut s.doc_mut().feature_mut(imported).unwrap().kind {
            *file = path.into();
        }
        s.refresh();
        let snapshot = s.doc.amalgam_new[&component].tool.records.clone();
        let saved = dir.path(&format!("original-{index}.sc"));
        let moved = dir.path(&format!("renamed-{index}.sc"));
        run(&mut s, "file.save", json!({"path": saved, "linked_bodies": false}));
        run(&mut s, "file.save_as", json!({"path": moved, "linked_bodies": false}));
        let mut opened = Session::default();
        run(&mut opened, "file.open", json!({"path": moved}));
        solidcraft_io::vfs::scoped(Some(solidcraft_io::vfs::PathScope::new([])), || {
            opened.refresh();
            assert!(opened.model.results.iter().all(|result| result.error.is_none()));
            assert!((volume(&opened, "Plate") - (100_000.0 - 45.15625 * PI)).abs() < 1e-6);
            let FeatureKind::Amalgamate { tool, .. } = &opened.doc.feature(owner).unwrap().kind else { panic!("not an Amalgamate") };
            assert_eq!(tool.source.path, path);
            assert_eq!(tool.records, snapshot);
            assert_eq!(opened.doc.amalgam_new[&component].tool.source.path, path);
            assert_eq!(opened.doc.links[&component].path, path);
            for command in ["amalgam.inspect", "component.links"] {
                let status = run(&mut opened, command, json!({}));
                assert_eq!(status["amalgams"][0]["file"], path);
                assert_ne!(status["amalgams"][0]["state"], "missing");
                assert_ne!(status["amalgams"][0]["state"], "not_allowed");
                if let Some(links) = status["links"].as_array() {
                    assert_eq!(links.len(), 1);
                    assert_eq!(links[0]["path"], path);
                    assert_ne!(links[0]["state"], "missing");
                    assert_ne!(links[0]["state"], "not_allowed");
                    assert_eq!(links[0]["found"], true);
                }
                if index == 1 {
                    assert_eq!(status["amalgams"][0]["state"], "unreadable");
                    assert!(status["amalgams"][0]["outdated"].is_null());
                    assert!(status["amalgams"][0]["reason"].as_str().unwrap().contains("snapshot"));
                }
            }
        });
    }
}

/// New is a linked part, even where it overlaps the sheet. The 73*47*2 panel
/// keeps 6862 mm³ and 3431 mm² of flat area; the separate 5*5*2 blank minus its
/// radius 1.5 bore keeps 50-4.5*pi mm³. No press-in hole or sheet mark is made.
#[test]
fn new_amalgam_parts_leave_an_overlapping_sheet_and_its_flat_pattern_unchanged() {
    let dir = crate::tests::Folder::new("amalgamate-new-on-sheet");
    let path = dir.path("tool.sc");
    new_body_tool(&path, false);
    let mut s = Session::default();
    run(&mut s, "sheet.manage_rules", json!({"name": "Gauge", "thickness": 2, "active": true}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Base"}));
    run(&mut s, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [73, 47]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "sheet.flange", json!({"sketch": "Base", "body_name": "Panel"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Places"}));
    run(&mut s, "sketch.point", json!({"point": [31, 23], "id": "nut"}));
    run(&mut s, "sketch.finish", json!({}));
    let flat = run(&mut s, "sheet.flat_pattern", json!({"body": "Panel"}));
    let sheet = s.model.state().body("Panel").unwrap().body.clone();
    let record = s.model.state().surface_sheets[0].clone();
    run(&mut s, "solid.amalgamate", json!({"path": path, "seeds": [{"sketch": "Places", "point": "nut"}]}));
    assert!(s.model.state().body("Panel").unwrap().body.same_shape(&sheet));
    assert_eq!(s.model.state().surface_sheets[0], record);
    assert!((volume(&s, "Panel") - 6862.0).abs() < 1e-6);
    let area = record.shown().regions.iter().map(cad_values::Region2::area).sum::<f64>();
    assert!((area - 3431.0).abs() < 1e-6);
    let state = s.model.state();
    let nut = state.bodies.iter().find(|b| b.name != "Panel").unwrap();
    assert!((volume(&s, &nut.name) - (50.0 - 4.5 * PI)).abs() < 1e-6);
    assert_eq!(run(&mut s, "sheet.flat_pattern", json!({"body": "Panel"})), flat);
    assert!(s.model.results.iter().all(|r| r.error.is_none() && r.warning.is_none()));
}
>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d
