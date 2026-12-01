//! Tests for manufacturing intent (#21070, RFC 0023) with print bridges as its first kind: the
//! modes, the search on exact geometry, the user's choices, the settings, and what an STL or 3MF
//! export adds. The expected values are derived by hand from each fixture's geometry.

use serde_json::{Value, json};

use crate::Session;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    match s.execute(id, &p) {
        Ok(v) => v,
        Err(e) => panic!("{id} {p}: {e}"),
    }
}

/// A 30 x 30 x 10 plate from the origin with a 6 mm hole through it at (15, 15) and an 11 mm
/// counterbore 4 mm deep. `from_below` cuts it from the bottom face, upward, so the counterbore
/// opens downward: when printed with +Z up, the step at z = 4 hangs over it and the hole of
/// radius 3 rises from it. Otherwise it is cut from the top face, so the step at z = 6 faces up.
fn plate(from_below: bool) -> Session {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 30, "width": 30, "height": 10, "corner": [0, 0, 0], "body_name": "Plate"}));
    let at = if from_below { json!({"position": [15, 15, 0], "direction": [0, 0, 1]}) } else { json!({"position": [15, 15, 10]}) };
    let mut hole = json!({"diameter": 6, "type": "counterbore", "cb_diameter": 11, "cb_depth": 4});
    for (k, v) in at.as_object().cloned().unwrap_or_default() {
        hole[k] = v;
    }
    run(&mut s, "solid.hole", hole);
    fdm(&mut s);
    s
}

/// The design is made by printing.
fn fdm(s: &mut Session) {
    run(s, "intent.mode.set", json!({"mode": "fdm"}));
}

fn detect(s: &mut Session) -> Vec<Value> {
    run(s, "intent.detect", json!({"kind": "print_bridge"}))["items"].as_array().cloned().unwrap_or_default()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_counterbore_facing_up_needs_no_bridge_and_one_facing_down_does() {
    let mut up = plate(false);
    assert!(detect(&mut up).is_empty(), "the step faces up and the bed holds the bottom");
    let mut down = plate(true);
    let found = detect(&mut down);
    assert_eq!(found.len(), 1, "{found:?}");
    let b = &found[0];
    assert_eq!(b["kind"], "print_bridge");
    assert_eq!(b["variant"], "step");
    assert_eq!(b["state"], "auto");
    assert!(b["detected"] == true && b["active"] == true, "{b}");
    // The disc is the narrow hole's circle (diameter 6) at the step plane z = 4 over the axis.
    assert!(near(b["radius_mm"].as_f64().unwrap_or(0.), 3.), "{b}");
    let at = b["at"].as_array().expect("at");
    assert!(near(at[0].as_f64().unwrap_or(0.), 15.) && near(at[1].as_f64().unwrap_or(0.), 15.) && near(at[2].as_f64().unwrap_or(0.), 4.), "{b}");
    // Printing the other way up turns the same part's step into one that faces up: nothing to bridge.
    run(&mut down, "intent.settings.set", json!({"direction": [0, 0, -1]}));
    assert!(detect(&mut down).iter().all(|b| b["variant"] != "step"), "{:?}", detect(&mut down));
}

#[test]
fn a_hole_picked_cycles_auto_off_on_auto_and_the_model_never_changes() {
    let mut s = plate(true);
    let body_before = s.model.state().bodies.len();
    let before = serde_json::to_string(&s.model.state().bodies.iter().map(|b| b.body.face_count()).collect::<Vec<_>>()).unwrap_or_default();
    // A point on the step's ring (between radius 3 and 5.5 at z = 4), as a click on the face gives.
    let pick = json!({"body": "Plate", "point": [19.0, 15.0, 4.0]});
    let mut seen = Vec::new();
    for _ in 0..3 {
        let r = run(&mut s, "intent.set", pick.clone());
        seen.push((r["item"]["state"].as_str().unwrap_or("").to_string(), r["item"]["active"].as_bool().unwrap_or(false)));
    }
    assert_eq!(seen, [("off".to_string(), false), ("on".to_string(), true), ("auto".to_string(), true)]);
    // Off is saved with the design; auto is not.
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [15.0, 18.0, 4.0], "state": "off"}));
    assert_eq!(s.doc.manufacturing_intent.items.len(), 1);
    assert!(!detect(&mut s)[0]["active"].as_bool().unwrap_or(true));
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [15.0, 18.0, 4.0], "state": "auto"}));
    assert!(s.doc.manufacturing_intent.items.is_empty());
    assert_eq!(s.model.state().bodies.len(), body_before);
    let after = serde_json::to_string(&s.model.state().bodies.iter().map(|b| b.body.face_count()).collect::<Vec<_>>()).unwrap_or_default();
    assert_eq!(before, after, "the bodies are the same");
    // A pick that is no hole's is refused and changes nothing.
    let e = s.execute("intent.set", &json!({"body": "Plate", "point": [1.0, 1.0, 10.0]})).unwrap_err().to_string();
    assert!(e.contains("no manufacturing intent"), "{e}");
    // The choice undoes.
    let n = s.undo.len();
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [15.0, 18.0, 4.0], "state": "off"}));
    assert_eq!(s.undo.len(), n + 1);
    run(&mut s, "edit.undo", json!({}));
    assert!(s.doc.manufacturing_intent.items.is_empty());
}

#[test]
fn an_auto_hole_stops_being_found_after_an_edit_and_a_saved_choice_says_so() {
    let mut s = plate(true);
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [19.0, 15.0, 4.0], "state": "off"}));
    assert_eq!(detect(&mut s).len(), 1);
    // Fill the counterbore (a 10 x 10 x 4 block joined over it): the step is gone, and the hole
    // above it is now a blind hole from the top with a floor that faces up.
    run(&mut s, "solid.box", json!({"length": 10, "width": 10, "height": 4, "corner": [10, 10, 0], "operation": "join"}));
    assert!(detect(&mut s).is_empty(), "{:?}", detect(&mut s));
    let listed = run(&mut s, "intent.list", json!({"kind": "print_bridge"}));
    let all = listed["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(all.len(), 1, "{listed}");
    assert!(all[0]["detected"] == false && all[0]["active"] == false && all[0]["state"] == "off", "{listed}");
    assert_eq!(listed["active"], 0);
}

#[test]
fn a_horizontal_hole_roof_is_found_and_its_strip_fits_the_layer() {
    let mut s = Session::default();
    fdm(&mut s);
    run(&mut s, "solid.box", json!({"length": 30, "width": 30, "height": 20, "corner": [0, 0, 0], "body_name": "Block"}));
    // A 10 mm hole through the block along Y at height 10.
    run(&mut s, "solid.hole", json!({"position": [15, 0, 10], "direction": [0, 1, 0], "diameter": 10}));
    let found = detect(&mut s);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["variant"], "roof");
    assert!(near(found[0]["radius_mm"].as_f64().unwrap_or(0.), 5.));
    // The strip sits where the wall has turned 45 degrees from the vertical: 5 sin 45 above the axis.
    let z = found[0]["at"][2].as_f64().unwrap_or(0.);
    assert!((z - (10. + 5. * std::f64::consts::FRAC_1_SQRT_2)).abs() < 1e-6, "{z}");
    // Printing along Y makes the hole vertical: no roof.
    run(&mut s, "intent.settings.set", json!({"direction": [0, 1, 0]}));
    assert!(detect(&mut s).is_empty());
}

#[test]
fn the_mode_and_settings_are_saved_checked_and_undoable() {
    let mut s = Session::default();
    assert!(s.doc.manufacturing_intent.is_default());
    // Settings belong to a mode: none has none to set.
    assert!(s.execute("intent.settings.set", &json!({"layer_height": 0.3})).is_err());
    fdm(&mut s);
    let r = run(&mut s, "intent.settings.set", json!({"layer_height": 0.3}));
    assert!(near(r["fdm"]["layer_height"].as_f64().unwrap_or(0.), 0.3) && r["fdm"]["direction"] == json!([0.0, 0.0, 1.0]), "{r}");
    for bad in [
        json!({"layer_height": 0}),
        json!({"layer_height": 50}),
        json!({"direction": [0, 0, 0]}),
        json!({"direction": "up"}),
        json!({"layer_height": "x"}),
        json!({"mode": "cnc", "layer_height": 0.3}),
    ] {
        assert!(s.execute("intent.settings.set", &bad).is_err(), "{bad}");
    }
    assert!(s.execute("intent.mode.set", &json!({"mode": "laser"})).is_err());
    assert!(s.execute("intent.mode.set", &json!({})).is_err());
    assert!(near(s.doc.manufacturing_intent.fdm.layer_height, 0.3));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert!(s.doc.manufacturing_intent.is_default());
}

/// The positions of every object of a 3MF the export wrote.
fn objects(path: &std::path::Path) -> Vec<Vec<f64>> {
    let bytes = std::fs::read(path).expect("the 3MF was written");
    let (objects, _) = solidcraft_io::read_3mf(&bytes).expect("a readable 3MF");
    objects.iter().map(|o| o.positions.iter().map(|p| p.z).collect()).collect()
}

#[test]
fn a_3mf_export_adds_a_layer_thick_disc_only_with_the_option_and_step_never_does() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut s = plate(true);
    run(&mut s, "intent.settings.set", json!({"layer_height": 0.25}));
    // Default: the design has an active bridge, so the file holds the plate and the disc.
    let with = dir.path().join("with.3mf");
    run(&mut s, "file.export_3mf", json!({"path": with.to_string_lossy()}));
    let objs = objects(&with);
    assert_eq!(objs.len(), 2, "plate and disc");
    // The disc lies between z = 4 and z = 4 + the layer height.
    let disc = objs.iter().find(|zs| zs.iter().all(|z| *z >= 4. - 1e-6 && *z <= 4.25 + 1e-6)).expect("the disc");
    let (lo, hi) = disc.iter().fold((f64::MAX, f64::MIN), |(l, h), z| (l.min(*z), h.max(*z)));
    assert!(near(lo, 4.) && near(hi, 4.25), "{lo} {hi}");
    // Off by the option, or by the user's choice: the plate alone.
    let without = dir.path().join("without.3mf");
    run(&mut s, "file.export_3mf", json!({"path": without.to_string_lossy(), "apply_intent": false}));
    assert_eq!(objects(&without).len(), 1);
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [19.0, 15.0, 4.0], "state": "off"}));
    let off = dir.path().join("off.3mf");
    run(&mut s, "file.export_3mf", json!({"path": off.to_string_lossy()}));
    assert_eq!(objects(&off).len(), 1);
    // Switched on again: the disc is back, and asking for it where no bridge applies adds nothing.
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [19.0, 15.0, 4.0], "state": "on"}));
    let on = dir.path().join("on.3mf");
    run(&mut s, "file.export_3mf", json!({"path": on.to_string_lossy(), "apply_intent": true}));
    assert_eq!(objects(&on).len(), 2);
    // The design never holds the disc, and a STEP file is the plate as before.
    assert_eq!(s.model.state().bodies.len(), 1);
    assert!(!serde_json::to_string(&*s.doc).unwrap_or_default().contains("Print bridge"));
    let step_with = dir.path().join("with.step");
    run(&mut s, "file.export_step", json!({"path": step_with.to_string_lossy()}));
    let mut plain = plate(true);
    let step_plain = dir.path().join("plain.step");
    run(&mut plain, "file.export_step", json!({"path": step_plain.to_string_lossy()}));
    let count = |p: &std::path::Path, what: &str| std::fs::read_to_string(p).unwrap_or_default().matches(what).count();
    for what in ["ADVANCED_FACE", "MANIFOLD_SOLID_BREP", "CYLINDRICAL_SURFACE"] {
        assert_eq!(count(&step_with, what), count(&step_plain, what), "{what}");
    }
    // Asking for the intent in a format no kind has anything to say in adds nothing and is no error.
    let step_asked = dir.path().join("asked.step");
    run(&mut s, "file.export", json!({"path": step_asked.to_string_lossy(), "apply_intent": true}));
    assert_eq!(count(&step_asked, "ADVANCED_FACE"), count(&step_plain, "ADVANCED_FACE"));
    assert!(s.execute("file.export", &json!({"path": dir.path().join("b.step").to_string_lossy(), "apply_intent": "yes"})).is_err());
}

#[test]
fn an_stl_export_adds_the_disc_too() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut s = plate(true);
    let facets = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default().matches("facet normal").count();
    let with = dir.path().join("with.stl");
    run(&mut s, "file.export_stl", json!({"path": with.to_string_lossy(), "ascii": true}));
    let without = dir.path().join("without.stl");
    run(&mut s, "file.export_stl", json!({"path": without.to_string_lossy(), "ascii": true, "apply_intent": false}));
    assert!(facets(&with) > facets(&without), "{} {}", facets(&with), facets(&without));
    // The default layer height, 0.2 mm: the disc's top face lies at z = 4.2 and nothing else of the plate does.
    let heights = |p: &std::path::Path| -> Vec<f64> {
        std::fs::read_to_string(p)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.trim().strip_prefix("vertex "))
            .filter_map(|v| v.split_whitespace().nth(2).and_then(|z| z.parse::<f64>().ok()))
            .collect()
    };
    assert!(heights(&with).iter().any(|z| (z - 4.2).abs() < 1e-5), "the disc's top");
    assert!(!heights(&without).iter().any(|z| (z - 4.2).abs() < 1e-5), "the plate alone has no face at 4.2");
}

#[test]
fn a_roof_strip_too_thick_for_its_hole_is_left_out_with_a_warning() {
    let mut s = Session::default();
    fdm(&mut s);
    run(&mut s, "solid.box", json!({"length": 30, "width": 30, "height": 20, "corner": [0, 0, 0], "body_name": "Block"}));
    // A 2 mm hole (radius 1): its strip has 1 - sin 45 = 0.29 mm of room, less than a 0.5 mm layer.
    run(&mut s, "solid.hole", json!({"position": [15, 0, 10], "direction": [0, 1, 0], "diameter": 2}));
    run(&mut s, "intent.settings.set", json!({"layer_height": 0.5}));
    let state = s.world_state().expect("state");
    let mut copy = s.doc.painted(&state);
    let added = crate::intent::apply_on_copy(&s.doc, &mut copy, &[], solidcraft_io::Format::ThreeMf, None).expect("a copy to add to");
    assert!(added.names.is_empty(), "{:?}", added.names);
    assert!(added.warnings.iter().any(|w| w.contains("does not fit")), "{:?}", added.warnings);
}

/// A plate whose counterbore step needs a floor, with no mode chosen: the design as it always was.
fn plain_plate() -> Session {
    let mut s = plate(true);
    run(&mut s, "intent.mode.set", json!({"mode": "none"}));
    s
}

fn written_objects(s: &mut Session, dir: &std::path::Path, name: &str, extra: Value) -> usize {
    let path = dir.join(name);
    let mut p = json!({"path": path.to_string_lossy()});
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        p[k] = v;
    }
    run(s, "file.export_3mf", p);
    objects(&path).len()
}

#[test]
fn mode_none_exports_unchanged_fdm_adds_bridges_and_cnc_does_not() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut s = plain_plate();
    // Mode none (the default of every design): nothing is found, drawn or added, even when asked.
    assert!(detect(&mut s).is_empty());
    assert_eq!(written_objects(&mut s, dir.path(), "none.3mf", json!({})), 1);
    assert_eq!(written_objects(&mut s, dir.path(), "none-asked.3mf", json!({"apply_intent": true})), 1);
    assert!(s.doc.manufacturing_intent.is_default(), "an export never writes to the design");
    // FDM: the step of the counterbore gets its floor, by default.
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    assert_eq!(written_objects(&mut s, dir.path(), "fdm.3mf", json!({})), 2);
    assert_eq!(written_objects(&mut s, dir.path(), "fdm-off.3mf", json!({"apply_intent": false})), 1);
    // CNC has no print bridge: the file is the plate alone, and the choices made are kept.
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [19.0, 15.0, 4.0], "state": "on"}));
    run(&mut s, "intent.mode.set", json!({"mode": "cnc"}));
    assert!(detect(&mut s).is_empty());
    assert_eq!(written_objects(&mut s, dir.path(), "cnc.3mf", json!({})), 1);
    assert_eq!(s.doc.manufacturing_intent.items.len(), 1);
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    assert_eq!(written_objects(&mut s, dir.path(), "fdm-again.3mf", json!({})), 2);
    // The mode can be asked about without being switched to.
    run(&mut s, "intent.mode.set", json!({"mode": "none"}));
    let asked = run(&mut s, "intent.detect", json!({"mode": "fdm", "kind": "print_bridge"}));
    assert_eq!(asked["items"].as_array().map(Vec::len), Some(1), "{asked}");
}

#[test]
fn a_file_laid_on_print_faces_still_gets_its_floors() {
    // Sending to a slicer lays the bodies on their print faces; the intent is applied like a
    // file export's, and each floor turns with its body.
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut s = plate(true);
    assert_eq!(written_objects(&mut s, dir.path(), "laid.3mf", json!({"lay_on_print_faces": true})), 2);
    assert_eq!(written_objects(&mut s, dir.path(), "laid-off.3mf", json!({"lay_on_print_faces": true, "apply_intent": false})), 1);
    run(&mut s, "intent.mode.set", json!({"mode": "none"}));
    assert_eq!(written_objects(&mut s, dir.path(), "laid-none.3mf", json!({"lay_on_print_faces": true})), 1);
}

#[test]
fn an_on_override_where_no_rule_finds_anything_is_refused() {
    let mut s = plate(true);
    // A saved choice for a hole that is then filled in: its wall is no longer found.
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [19.0, 15.0, 4.0], "state": "off"}));
    let wall = detect(&mut s)[0]["target"][0].as_str().unwrap_or_default().to_string();
    run(&mut s, "solid.box", json!({"length": 10, "width": 10, "height": 4, "corner": [10, 10, 0], "operation": "join"}));
    assert!(detect(&mut s).is_empty());
    let e = s.execute("intent.set", &json!({"body": "Plate", "face": wall, "state": "on"})).unwrap_err().to_string();
    assert!(e.contains("refused") && e.contains("print_bridge") && e.contains("nothing is guessed"), "{e}");
    assert_eq!(s.doc.manufacturing_intent.items[0].state, solidcraft_doc::IntentState::Off, "the saved choice is untouched");
    // Auto forgets it, as it does for a hole that is found.
    run(&mut s, "intent.set", json!({"body": "Plate", "face": wall, "state": "auto"}));
    assert!(s.doc.manufacturing_intent.items.is_empty());
    // A pick that no rule finds anything at is refused the same way, and so is an unknown kind.
    let e = s.execute("intent.set", &json!({"body": "Plate", "point": [1.0, 1.0, 10.0], "state": "on"})).unwrap_err().to_string();
    assert!(e.contains("no manufacturing intent"), "{e}");
    assert!(s.execute("intent.set", &json!({"body": "Plate", "point": [1.0, 1.0, 10.0], "kind": "thread"})).is_err());
    // With the mode none the refusal says why.
    run(&mut s, "intent.mode.set", json!({"mode": "none"}));
    let e = s.execute("intent.set", &json!({"body": "Plate", "point": [19.0, 15.0, 4.0]})).unwrap_err().to_string();
    assert!(e.contains("mode is none"), "{e}");
}

#[test]
fn an_items_eye_hides_it_from_the_view_not_from_the_export() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut s = plate(true);
    let drawn = |s: &mut Session| {
        let world = s.world_state().expect("state");
        crate::intent::overlays(&s.doc, &world, s.doc.fabrication_mode()).expect("overlays")
    };
    let seen = drawn(&mut s);
    assert_eq!((seen.found, seen.active, seen.items.len()), (1, 1, 1));
    let r = run(&mut s, "intent.set", json!({"body": "Plate", "point": [19.0, 15.0, 4.0], "visible": false}));
    assert_eq!(r["item"]["visible"], false);
    assert_eq!(r["item"]["state"], "auto", "the eye is not the state");
    assert_eq!(s.doc.manufacturing_intent.items.len(), 1, "a hidden item is saved");
    let hidden = drawn(&mut s);
    assert_eq!((hidden.found, hidden.active, hidden.items.len()), (1, 1, 0));
    assert_eq!(written_objects(&mut s, dir.path(), "hidden.3mf", json!({})), 2, "hidden, still applied");
    // Off is a different thing: drawn dim, not applied.
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [19.0, 15.0, 4.0], "visible": true, "state": "off"}));
    let off = drawn(&mut s);
    assert_eq!((off.active, off.items.len(), off.items.first().map(|i| i.active)), (0, 1, Some(false)));
    // No mode, nothing drawn.
    run(&mut s, "intent.mode.set", json!({"mode": "none"}));
    assert!(drawn(&mut s).items.is_empty());
}

/// Overlays are not geometry: a ray through a floor's place meets exactly what it met before, and
/// the model has no body for the view's floor.
#[test]
fn an_overlay_is_no_geometry_a_ray_through_it_meets_the_model() {
    let mut s = plain_plate();
    let rays = json!([
        // Through the narrow hole, where the floor sits (z 4 to 4.2): the hole is open, so nothing.
        {"origin": [16.5, 15, 20], "dir": [0, 0, -1]},
        // Through the counterbore from below, into the same floor.
        {"origin": [16.5, 15, -20], "dir": [0, 0, 1]},
        // Beside the hole: the plate's top face.
        {"origin": [19, 15, 20], "dir": [0, 0, -1]},
    ]);
    let before = run(&mut s, "view.pick", json!({"rays": rays, "all": true}));
    let bodies_before = s.world_state().map(|w| w.bodies.len()).unwrap_or(0);
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    assert_eq!(detect(&mut s).len(), 1, "the floor is there for the view");
    let world = s.world_state().expect("state");
    let shown = crate::intent::overlays(&s.doc, &world, s.doc.fabrication_mode()).expect("overlays");
    assert_eq!(shown.items.len(), 1, "and drawn");
    let after = run(&mut s, "view.pick", json!({"rays": rays, "all": true}));
    assert_eq!(before, after, "picking ignores the overlay");
    let none = |i: usize| after["hits"][i].is_null() || after["hits"][i].as_array().is_some_and(Vec::is_empty);
    assert!(none(0) && none(1), "{after}");
    assert_eq!(after["hits"][2][0]["body"], "Plate", "{after}");
    assert_eq!(world.bodies.len(), bodies_before, "the model holds no body for it");
}

// ---- The hole process kind: a thread for CNC, a heat-set insert for FDM, on the same hole. ----

/// A 30 x 30 x 10 plate with a 2.5 mm hole through it at (15, 15): the tap drill of an M3x0.5
/// thread, and a hole a 4 mm M3 insert bore would enlarge.
fn tapped_plate() -> Session {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 30, "width": 30, "height": 10, "corner": [0, 0, 0], "body_name": "Plate"}));
    run(&mut s, "solid.hole", json!({"position": [15, 15, 10], "diameter": 2.5}));
    s
}

/// A point on the hole's wall (radius 1.25, mid-height).
const WALL: [f64; 3] = [16.25, 15.0, 5.0];

fn volume(body: &solidcraft_doc::ModelBody) -> f64 {
    solidcraft_kernel::measure_mass(&body.body).expect("a measurable body").volume
}

/// The design's body volumes as the model has them.
fn model_volumes(s: &mut Session) -> Vec<f64> {
    s.world_state().expect("state").bodies.iter().map(volume).collect()
}

/// What an export of `format` would write: the design's own copy with the intent applied.
fn copy_for(s: &mut Session, format: solidcraft_io::Format) -> (solidcraft_doc::ModelState, crate::intent::Added) {
    let world = s.world_state().expect("state");
    let mut copy = s.doc.painted(&world);
    let added = crate::intent::apply_on_copy(&s.doc, &mut copy, &[], format, None).expect("a copy to apply to");
    (copy, added)
}

fn candidates(s: &mut Session, mode: &str) -> Vec<Value> {
    run(s, "intent.detect", json!({"kind": "hole_process", "mode": mode}))["items"].as_array().cloned().unwrap_or_default()
}

#[test]
fn a_hole_is_a_candidate_and_applies_only_when_switched_on() {
    let mut s = tapped_plate();
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    let found = candidates(&mut s, "fdm");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0]["state"] == "auto" && found[0]["active"] == false && found[0]["detected"] == true, "{}", found[0]);
    assert_eq!(found[0]["variant"], "M3 insert", "the size follows the diameter: {}", found[0]);
    assert!(near(found[0]["radius_mm"].as_f64().unwrap_or(0.), 1.25), "{}", found[0]);
    assert_eq!(candidates(&mut s, "cnc")[0]["variant"], "M3x0.5");
    // Nothing applies, draws or is listed in the Browser until the user picks it: the first pick turns it on.
    let world = s.world_state().expect("state");
    let drawn = crate::intent::overlays(&s.doc, &world, s.doc.fabrication_mode()).expect("overlays");
    assert_eq!((drawn.found, drawn.active, drawn.items.len()), (0, 0, 0));
    assert!(!crate::intent::has_active(&s.doc, &world));
    let pick = json!({"body": "Plate", "point": WALL, "kind": "hole_process"});
    let first = run(&mut s, "intent.set", pick.clone());
    assert!(first["item"]["state"] == "on" && first["item"]["active"] == true, "{first}");
    assert_eq!(run(&mut s, "intent.set", pick.clone())["item"]["state"], "off");
    assert_eq!(run(&mut s, "intent.set", pick)["item"]["state"], "on");
    // The kind lists its presets, read-only; print bridges have none.
    let all = run(&mut s, "intent.presets", json!({}));
    let ids: Vec<&str> = all["presets"].as_array().map(|p| p.iter().filter_map(|x| x["id"].as_str()).collect()).unwrap_or_default();
    assert_eq!(ids, ["m2", "m2_5", "m3", "m4", "m5"], "{all}");
    let m3 = all["presets"].as_array().and_then(|p| p.iter().find(|x| x["id"] == "m3")).cloned().unwrap_or_default();
    assert!(near(m3["values"]["bore_diameter"].as_f64().unwrap_or(0.), 4.0) && m3["source"].as_str().is_some_and(|x| x.contains("generic")), "{m3}");
    assert!(run(&mut s, "intent.presets", json!({"kind": "print_bridge"}))["presets"].as_array().is_some_and(Vec::is_empty));
    assert!(run(&mut s, "intent.presets", json!({"mode": "cnc"}))["presets"].as_array().is_some_and(Vec::is_empty));
}

#[test]
fn an_fdm_export_enlarges_the_hole_on_its_copy_only() {
    let mut s = tapped_plate();
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    // The insert's own numbers, without the lead-in chamfer: the bore is a plain 4 mm cylinder
    // 5.7 mm deep from the entry (the top face), in the hole of radius 1.25.
    run(&mut s, "intent.set", json!({"body": "Plate", "point": WALL, "kind": "hole_process", "state": "on", "value": {"mode": "fdm", "fields": {"preset": "m3", "chamfer": 0}}}));
    let model = model_volumes(&mut s);
    let faces = s.world_state().expect("state").bodies.iter().map(|b| b.body.face_count()).collect::<Vec<_>>();
    let (copy, added) = copy_for(&mut s, solidcraft_io::Format::ThreeMf);
    assert!(added.warnings.is_empty() && added.names.is_empty(), "{:?}", added.warnings);
    let bored = copy.bodies.iter().map(volume).collect::<Vec<_>>();
    let delta = std::f64::consts::PI * (2.0_f64.powi(2) - 1.25_f64.powi(2)) * 5.7;
    assert!((model[0] - bored[0] - delta).abs() < 1e-4 * delta, "removed {} not {delta}", model[0] - bored[0]);
    // The model is as it was: same volumes, same faces, nothing in the timeline, nothing generated in the design.
    assert_eq!(model_volumes(&mut s), model);
    assert_eq!(s.world_state().expect("state").bodies.iter().map(|b| b.body.face_count()).collect::<Vec<_>>(), faces);
    assert!(!serde_json::to_string(&*s.doc).unwrap_or_default().contains("bore_diameter"), "only the choice is saved");
    // The same through the files: STL and 3MF carry the bore (more facets, a wider hole), STEP does not.
    let dir = tempfile::tempdir().expect("a temp folder");
    let facets = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default().matches("facet normal").count();
    let (with, without) = (dir.path().join("with.stl"), dir.path().join("without.stl"));
    run(&mut s, "file.export_stl", json!({"path": with.to_string_lossy(), "ascii": true}));
    run(&mut s, "file.export_stl", json!({"path": without.to_string_lossy(), "ascii": true, "apply_intent": false}));
    assert!(facets(&with) > facets(&without), "{} {}", facets(&with), facets(&without));
    let (step, step_plain) = (dir.path().join("a.step"), dir.path().join("b.step"));
    run(&mut s, "file.export_step", json!({"path": step.to_string_lossy()}));
    run(&mut s, "file.export_step", json!({"path": step_plain.to_string_lossy(), "apply_intent": false}));
    assert_eq!(std::fs::read_to_string(&step).unwrap_or_default().matches("CYLINDRICAL_SURFACE").count(), std::fs::read_to_string(&step_plain).unwrap_or_default().matches("CYLINDRICAL_SURFACE").count());
    // A hole already wider than the bore is left as it is, with a warning.
    let wall = found_wall(&mut s);
    run(&mut s, "intent.set", json!({"body": "Plate", "face": wall, "value": {"mode": "fdm", "fields": {"preset": "m3", "bore_diameter": 1.0}}}));
    let (narrow, said) = copy_for(&mut s, solidcraft_io::Format::StlBinary);
    assert_eq!(narrow.bodies.iter().map(volume).collect::<Vec<_>>(), model);
    assert!(said.warnings.iter().any(|w| w.contains("already")), "{:?}", said.warnings);
}

/// The first face of the one hole the kind finds.
fn found_wall(s: &mut Session) -> String {
    candidates(s, "fdm")[0]["target"][0].as_str().unwrap_or_default().to_string()
}

#[test]
fn a_cnc_export_carries_a_cosmetic_thread_and_the_same_geometry() {
    let mut s = tapped_plate();
    run(&mut s, "intent.mode.set", json!({"mode": "cnc"}));
    run(&mut s, "intent.set", json!({"body": "Plate", "point": WALL, "kind": "hole_process", "state": "on", "value": {"mode": "cnc", "fields": {"thread": "M3x0.5", "depth": 6}}}));
    let model = model_volumes(&mut s);
    let (copy, added) = copy_for(&mut s, solidcraft_io::Format::Step);
    assert!(added.warnings.is_empty(), "{:?}", added.warnings);
    assert_eq!(copy.bodies.iter().map(volume).collect::<Vec<_>>(), model, "a thread never changes a shape");
    assert_eq!(copy.threads.len(), 1, "{:?}", copy.threads);
    let t = &copy.threads[0];
    assert!(t.designation.starts_with("M3") && t.internal && t.body == "Plate", "{t:?}");
    assert!(near(t.pitch, 0.5) && near(t.major_diameter, 3.0) && near(t.radius, 1.25), "{t:?}");
    // From the entry (the top face, z = 10) down 6 mm along the hole's axis.
    assert!(near(t.start, 0.) && near(t.end, 6.), "{t:?}");
    assert!(near(t.axis_point.z, 10.) && near(t.axis.z, -1.) && near(t.axis_point.x, 15.), "{t:?}");
    // The model holds no thread for it, and its own markings are those of the design.
    assert!(s.world_state().expect("state").threads.is_empty());
    // The files are written, and a printed mesh gets no thread and no bore in CNC.
    let dir = tempfile::tempdir().expect("a temp folder");
    run(&mut s, "file.export_step", json!({"path": dir.path().join("a.step").to_string_lossy()}));
    let (mesh, said) = copy_for(&mut s, solidcraft_io::Format::ThreeMf);
    assert!(mesh.threads.is_empty() && said.warnings.is_empty());
    assert_eq!(mesh.bodies.iter().map(volume).collect::<Vec<_>>(), model);
    // An item with no value takes the thread its diameter says, to the hole's whole length.
    let wall = found_wall(&mut s);
    run(&mut s, "intent.set", json!({"body": "Plate", "face": wall, "value": {"mode": "cnc"}}));
    let (plain, _) = copy_for(&mut s, solidcraft_io::Format::Step);
    assert!(plain.threads.first().is_some_and(|t| t.designation.starts_with("M3") && near(t.end, 10.)), "{:?}", plain.threads);
}

#[test]
fn mode_none_exports_unchanged_and_the_mode_switches_what_applies() {
    let mut s = tapped_plate();
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    run(&mut s, "intent.set", json!({"body": "Plate", "point": WALL, "kind": "hole_process", "state": "on"}));
    let model = model_volumes(&mut s);
    // Both values live on the one item: the same part, two ways.
    let wall = found_wall(&mut s);
    run(&mut s, "intent.set", json!({"body": "Plate", "face": wall, "value": {"mode": "cnc", "fields": {"thread": "M3x0.5"}}}));
    run(&mut s, "intent.set", json!({"body": "Plate", "face": wall, "value": {"mode": "fdm", "fields": {"preset": "m3"}}}));
    assert_eq!(s.doc.manufacturing_intent.items.len(), 1);
    assert_eq!(s.doc.manufacturing_intent.items[0].values.len(), 2);
    // FDM: the 3MF is bored, the STEP has no thread.
    let (fdm_3mf, _) = copy_for(&mut s, solidcraft_io::Format::ThreeMf);
    assert!(volume(&fdm_3mf.bodies[0]) < model[0] - 1.0);
    let (fdm_step, _) = copy_for(&mut s, solidcraft_io::Format::Step);
    assert!(fdm_step.threads.is_empty() && volume(&fdm_step.bodies[0]) == model[0]);
    // CNC: the other way round, with the same choices.
    run(&mut s, "intent.mode.set", json!({"mode": "cnc"}));
    let (cnc_3mf, _) = copy_for(&mut s, solidcraft_io::Format::ThreeMf);
    assert!(cnc_3mf.threads.is_empty() && volume(&cnc_3mf.bodies[0]) == model[0]);
    let (cnc_step, _) = copy_for(&mut s, solidcraft_io::Format::Step);
    assert_eq!(cnc_step.threads.len(), 1);
    // None: nothing applies in any format, even when asked, and the files are those of a design without intent.
    run(&mut s, "intent.mode.set", json!({"mode": "none"}));
    for format in [solidcraft_io::Format::ThreeMf, solidcraft_io::Format::StlBinary, solidcraft_io::Format::Step] {
        let world = s.world_state().expect("state");
        let mut copy = s.doc.painted(&world);
        let added = crate::intent::apply_on_copy(&s.doc, &mut copy, &[], format, Some(true)).expect("applied");
        assert!(added.names.is_empty() && added.warnings.is_empty() && copy.threads.is_empty());
        assert_eq!(volume(&copy.bodies[0]), model[0], "{format:?}");
    }
    assert_eq!(model_volumes(&mut s), model);
    // The off state and the option both leave the bore out.
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    let world = s.world_state().expect("state");
    let mut copy = s.doc.painted(&world);
    crate::intent::apply_on_copy(&s.doc, &mut copy, &[], solidcraft_io::Format::ThreeMf, Some(false)).expect("applied");
    assert_eq!(volume(&copy.bodies[0]), model[0]);
    run(&mut s, "intent.set", json!({"body": "Plate", "face": wall, "state": "off"}));
    assert_eq!(copy_for(&mut s, solidcraft_io::Format::ThreeMf).0.bodies.iter().map(volume).collect::<Vec<_>>(), model);
}

#[test]
fn hostile_hole_values_are_refused_and_nothing_is_saved() {
    let mut s = tapped_plate();
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    let pick = |value: Value| json!({"body": "Plate", "point": WALL, "kind": "hole_process", "state": "on", "value": value});
    let bad = [
        json!({"mode": "cnc", "fields": {"thread": "M99x9"}}),
        json!({"mode": "cnc", "fields": {"thread": ""}}),
        json!({"mode": "cnc", "fields": {"thread": 3}}),
        json!({"mode": "cnc", "fields": {"depth": -1}}),
        json!({"mode": "cnc", "fields": {"depth": 0}}),
        json!({"mode": "cnc", "fields": {"depth": 1e12}}),
        json!({"mode": "cnc", "fields": {"nonsense": 1}}),
        json!({"mode": "cnc", "number": 3}),
        json!({"mode": "cnc", "text": "M3"}),
        json!({"mode": "fdm", "fields": {"preset": "m9"}}),
        json!({"mode": "fdm", "fields": {"bore_diameter": 0.1}}),
        json!({"mode": "fdm", "fields": {"bore_diameter": -4}}),
        json!({"mode": "fdm", "fields": {"bore_depth": 1e9}}),
        json!({"mode": "fdm", "fields": {"chamfer": 11}}),
        json!({"mode": "fdm", "fields": {"chamfer": "big"}}),
        json!({"mode": "fdm", "fields": {"preset": {"deep": 1}}}),
        json!({"mode": "fdm", "fields": [1, 2]}),
        json!({"mode": "fdm", "fields": {"preset": "m3"}, "number": 1}),
        json!({"mode": "none", "fields": {"preset": "m3"}}),
    ];
    for value in bad {
        assert!(s.execute("intent.set", &pick(value.clone())).is_err(), "{value} was taken");
        assert!(s.doc.manufacturing_intent.items.is_empty(), "{value} left something saved");
    }
    // A value a hand-edited design holds anyway is left out of the export with a warning, never a panic.
    let wall = found_wall(&mut s);
    let mut fields = std::collections::BTreeMap::new();
    fields.insert("preset".to_string(), solidcraft_doc::IntentValue::Text { value: "m9".to_string() });
    fields.insert("depth".to_string(), solidcraft_doc::IntentValue::Number { value: f64::NAN });
    let mut values = std::collections::BTreeMap::new();
    values.insert(solidcraft_doc::FabricationMode::Fdm, solidcraft_doc::IntentValue::Fields { fields });
    s.doc_mut().manufacturing_intent.items.push(solidcraft_doc::IntentItem {
        id: "hole_process:Plate:hand".to_string(),
        kind: "hole_process".to_string(),
        target: solidcraft_doc::IntentTarget { body: "Plate".to_string(), faces: vec![wall] },
        state: solidcraft_doc::IntentState::On,
        values,
        visible: true,
    });
    let model = model_volumes(&mut s);
    let (copy, said) = copy_for(&mut s, solidcraft_io::Format::ThreeMf);
    assert_eq!(copy.bodies.iter().map(volume).collect::<Vec<_>>(), model);
    assert!(said.warnings.iter().any(|w| w.contains("no insert preset")), "{:?}", said.warnings);
    // The design itself refuses a value that is not finite.
    let mut nan = std::collections::BTreeMap::new();
    nan.insert("depth".to_string(), solidcraft_doc::IntentValue::Number { value: f64::NAN });
    let refused = s.doc_mut().set_intent_item(
        "hole_process",
        "Plate",
        &["x".to_string()],
        solidcraft_doc::IntentState::On,
        solidcraft_doc::ValueChange::Set(solidcraft_doc::FabricationMode::Cnc, solidcraft_doc::IntentValue::Fields { fields: nan }),
        None,
    );
    assert!(refused.is_err());
}

#[test]
fn what_the_view_draws_for_a_hole_follows_the_mode() {
    let mut s = tapped_plate();
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    run(&mut s, "intent.set", json!({"body": "Plate", "point": WALL, "kind": "hole_process", "state": "on"}));
    let drawn = |s: &mut Session, mode: solidcraft_doc::FabricationMode| {
        let world = s.world_state().expect("state");
        crate::intent::overlays(&s.doc, &world, mode).expect("overlays")
    };
    use crate::intent::OverlayShape;
    use solidcraft_doc::FabricationMode;
    // FDM: the bore as a translucent solid, labelled with the insert.
    let fdm = drawn(&mut s, FabricationMode::Fdm);
    assert_eq!((fdm.found, fdm.active, fdm.items.len()), (1, 1, 1));
    let shapes = &fdm.items[0].shapes;
    assert!(shapes.iter().any(|x| matches!(x, OverlayShape::Triangles(t) if !t.is_empty())));
    assert!(shapes.iter().any(|x| matches!(x, OverlayShape::Label { text, .. } if text == "M3 insert")), "{shapes:?}");
    // CNC: dashed rings (open polylines) and the thread's name.
    let cnc = drawn(&mut s, FabricationMode::Cnc);
    let shapes = &cnc.items[0].shapes;
    assert!(shapes.iter().any(|x| matches!(x, OverlayShape::Polyline { closed: false, .. })));
    assert!(shapes.iter().any(|x| matches!(x, OverlayShape::Label { text, .. } if text.starts_with("M3"))), "{shapes:?}");
    // Nothing of it is geometry: the model has the one body and no thread.
    assert_eq!(s.world_state().expect("state").bodies.len(), 1);
}

#[test]
fn a_hole_with_nothing_that_matches_it_says_so_and_is_left_alone() {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 30, "width": 30, "height": 10, "corner": [0, 0, 0], "body_name": "Plate"}));
    // 7.7 mm is no tap drill and no insert bore of the presets.
    run(&mut s, "solid.hole", json!({"position": [15, 15, 10], "diameter": 7.7}));
    run(&mut s, "intent.mode.set", json!({"mode": "fdm"}));
    run(&mut s, "intent.set", json!({"body": "Plate", "point": [18.85, 15.0, 5.0], "kind": "hole_process", "state": "on"}));
    assert_eq!(candidates(&mut s, "fdm")[0]["variant"], "hole");
    let model = model_volumes(&mut s);
    let (copy, said) = copy_for(&mut s, solidcraft_io::Format::ThreeMf);
    assert_eq!(copy.bodies.iter().map(volume).collect::<Vec<_>>(), model);
    assert!(said.warnings.iter().any(|w| w.contains("no insert preset matches")), "{:?}", said.warnings);
    // Naming the numbers is enough, for a hole no preset matches.
    let wall = found_wall(&mut s);
    run(&mut s, "intent.set", json!({"body": "Plate", "face": wall, "value": {"mode": "fdm", "fields": {"bore_diameter": 9, "bore_depth": 4, "chamfer": 0}}}));
    let (wide, said) = copy_for(&mut s, solidcraft_io::Format::ThreeMf);
    assert!(said.warnings.is_empty(), "{:?}", said.warnings);
    let delta = std::f64::consts::PI * (4.5_f64.powi(2) - 3.85_f64.powi(2)) * 4.0;
    assert!((model[0] - volume(&wide.bodies[0]) - delta).abs() < 1e-4 * delta);
}
