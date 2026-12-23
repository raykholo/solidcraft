use super::*;

/// Each body's name, volume and number of faces, in any order (a body kept as saved goes last).
#[track_caller]
fn holds(s: &mut Session, when: &str, want: &[(&str, f64, u64)]) {
    let m = run(s, "inspect.measure", json!({}));
    let got: Vec<(&str, f64, u64)> = m["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["name"].as_str().unwrap(), b["volume_mm3"].as_f64().unwrap(), b["faces"].as_u64().unwrap()))
        .collect();
    let same = got.len() == want.len() && want.iter().all(|w| got.iter().any(|g| g.0 == w.0 && g.2 == w.2 && rel(g.1, w.1) < 1e-9));
    assert!(same, "{when}: {got:?} against {want:?}");
}

/// The error the step `name` was left with.
fn refusal(s: &Session, name: &str) -> Option<String> {
    s.model.results.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no {name}")).error.clone()
}

/// #33617: `pin-tilted-past-side-join-refused-0.69.0.sc`, saved by SolidCraft 0.69.0, is a
/// 31 x 29 x 10 block and a pin of radius 3 and length 12 joined to it (Join pin). The pin stands 1
/// out of the top and the bottom, and its side reaches 1e-7 past the block's side at y = 29. Its tilt
/// was then changed from 0 to 8.7e-7 rad, which 0.69.0 refused to join, and it saved the two apart.
///
/// Joined, the block gains the pin's two ends, `2 * 9 pi`: the strip past the side is under 1e-6 mm³.
/// The design opens as saved, the note says it came out differently, and Undo shows it joined.
#[test]
fn a_join_of_a_tilted_pin_refused_by_0_69_0_builds_when_its_design_is_opened() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/pin-tilted-past-side-join-refused-0.69.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let saved = [("Block", 31.0 * 29.0 * 10.0, 6), ("Pin", 9.0 * PI * 12.0, 3)];
    holds(&mut s, "shown as saved", &saved);
    assert!(refusal(&s, "Join pin").is_some(), "0.69.0 refused it");
    let said = s.settle_recheck(true).join(" ");
    assert_eq!(refusal(&s, "Join pin"), None, "it builds now");
    assert!(said.contains("came out differently"), "{said}");
    holds(&mut s, "kept as saved", &saved);
    run(&mut s, "edit.undo", json!({}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()), "{:?}", s.model.results);
    holds(&mut s, "rebuilt", &[("Block", 31.0 * 29.0 * 10.0 + 2.0 * 9.0 * PI, 11)]);
}

/// #31835: `crossing-holes-a-hair-refused-0.69.0.sc`, saved by SolidCraft 0.69.0, is a 60 x 40 x 25
/// block with a hole of radius 5 along z (Cylinder1) and a cut of the size `Bore` along y
/// (Cylinder2), their axes 10 - 1.1e-5 apart. `Bore` was then changed from 4 to 5, so the two walls
/// run 1.1e-5 into each other, which 0.69.0 refused to cut, and it saved the block with one hole.
///
/// The holes take `25 pi (25 + 40)`, less what they share: at most `8 r gap^2`, under 5e-9 mm³.
/// What is left has the block's six faces and the two walls.
#[test]
fn a_cut_a_hair_into_a_crossing_hole_refused_by_0_69_0_builds_when_its_design_is_opened() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/crossing-holes-a-hair-refused-0.69.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let block = 60.0 * 40.0 * 25.0;
    let saved = [("Block", block - 25.0 * PI * 25.0, 7)];
    holds(&mut s, "shown as saved", &saved);
    assert!(refusal(&s, "Cylinder2").is_some(), "0.69.0 refused it");
    let said = s.settle_recheck(true).join(" ");
    assert!(said.contains("Block came out differently"), "{said}");
    holds(&mut s, "kept as saved", &saved);
    run(&mut s, "edit.undo", json!({}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()), "{:?}", s.model.results);
    holds(&mut s, "rebuilt", &[("Block", block - 25.0 * PI * (25.0 + 40.0), 8)]);
}
