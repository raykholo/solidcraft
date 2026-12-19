//! Plugin navigators (`navigators@0.1`): listing, choosing, the offer, the fallback and the views.

use crate::scenario::Harness;
use serde_json::{Value, json};

const KEY: &str = "plugin:perch/box";

/// A navigator file for a box, as `view.navigator_export` writes it, with `extra` keys added.
fn navigator_file(extra: Value) -> Vec<u8> {
    let mut s = solidcraft_engine_app::session();
    s.execute("solid.box", &json!({"length": 40, "width": 20, "height": 10})).unwrap();
    let body = s.world_state().unwrap().bodies[0].name.clone();
    let out = std::env::temp_dir().join(format!("solidcraft-navigator-ui-{}.json", std::process::id()));
    s.execute("view.navigator_export", &json!({"body": body, "name": "Little box", "path": out.to_string_lossy()})).unwrap();
    let mut file: Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
    let _ = std::fs::remove_file(out);
    if let (Some(file), Some(extra)) = (file.as_object_mut(), extra.as_object()) {
        file.extend(extra.clone());
    }
    serde_json::to_vec(&file).unwrap()
}

fn manifest(offer: bool, version: &str) -> Value {
    json!({"id":"perch","name":"Perch","version":version,"capabilities":["navigators@0.1"],
        "navigators":[{"id":"box","source":"box.json","offer":offer}]})
}

/// A package `perch` in a plugins folder the app reads; its one navigator is `box`.
fn install(h: &mut Harness, offer: bool, extra: Value) -> std::path::PathBuf {
    let dir = h.dir.join("navigator-plugins");
    let folder = dir.join("perch");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("plugin.json"), serde_json::to_vec(&manifest(offer, "1")).unwrap()).unwrap();
    std::fs::write(folder.join("box.json"), navigator_file(extra)).unwrap();
    h.app.session.plugin_state.plugins_dir = Some(dir.clone());
    dir
}

fn tick(h: &mut Harness) {
    crate::plugins::tick(&mut h.app, &h.ctx, true);
}

fn listed(h: &Harness) -> Vec<String> {
    crate::plugin_navigators::available(&h.app).map(|listed| listed.key.clone()).collect()
}

fn choose(h: &mut Harness) -> Result<Value, String> {
    h.app.run("view.navigator", json!({"style": KEY}))
}

/// RFC 1 and 8: a package's navigator is listed while its package is on, chosen by
/// `view.navigator` without a window, and refused when it is not there.
#[test]
fn a_package_navigator_is_listed_while_on_and_chosen_by_the_command() {
    let mut h = Harness::new();
    assert!(choose(&mut h).is_err(), "no such package");
    install(&mut h, false, json!({}));
    tick(&mut h);
    assert_eq!(listed(&h), vec![KEY.to_string()]);
    let reply = choose(&mut h).unwrap();
    assert_eq!(reply["style"], KEY, "{reply}");
    assert_eq!(h.app.preferences.navigator_style.name(), KEY);
    assert!(h.app.run("view.navigator", json!({"style": "plugin:perch/other"})).is_err());
    assert!(h.app.run("view.navigator", json!({"style": "plugin:nobody/box"})).is_err());
    h.app.preferences.disabled_plugins.insert("perch".into());
    tick(&mut h);
    assert!(listed(&h).is_empty(), "not listed while the package is off");
    assert!(h.app.run("view.navigator", json!({"style": KEY})).is_err(), "an unavailable navigator is refused");
    h.app.preferences.disabled_plugins.remove("perch");
    tick(&mut h);
    assert_eq!(listed(&h), vec![KEY.to_string()]);
}

/// RFC 5: turning the package off draws the signed axes with one note; turning it back on lists
/// the navigator without choosing it.
#[test]
fn turning_the_package_off_falls_back_to_the_axes_once() {
    let mut h = Harness::new();
    install(&mut h, false, json!({}));
    tick(&mut h);
    choose(&mut h).unwrap();
    h.app.status = None;
    h.app.preferences.disabled_plugins.insert("perch".into());
    tick(&mut h);
    assert_eq!(h.app.preferences.navigator_style, crate::prefs::NavigatorStyle::Axes);
    let (message, _, _) = h.app.status.clone().expect("one status line");
    assert!(message.contains("box"), "{message}");
    h.app.status = None;
    tick(&mut h);
    assert!(h.app.status.is_none(), "said once");
    h.app.preferences.disabled_plugins.remove("perch");
    tick(&mut h);
    assert_eq!(listed(&h), vec![KEY.to_string()]);
    assert_eq!(h.app.preferences.navigator_style, crate::prefs::NavigatorStyle::Axes, "listed again, not chosen again");
}

/// RFC 5: removing the package, or breaking its file, falls back the same way.
#[test]
fn a_removed_package_or_a_broken_file_falls_back_to_the_axes() {
    let mut h = Harness::new();
    let dir = install(&mut h, false, json!({}));
    tick(&mut h);
    choose(&mut h).unwrap();
    std::fs::remove_dir_all(dir.join("perch")).unwrap();
    h.app.plugin_navigators.signature = None;
    tick(&mut h);
    assert_eq!(h.app.preferences.navigator_style, crate::prefs::NavigatorStyle::Axes);
    assert!(listed(&h).is_empty());
    let mut h = Harness::new();
    let dir = install(&mut h, false, json!({}));
    std::fs::write(dir.join("perch").join("box.json"), "{").unwrap();
    tick(&mut h);
    assert!(listed(&h).is_empty(), "a file that cannot be read is not offered");
    assert!(choose(&mut h).is_err());
}

/// RFC 6: a profile that names a package this machine does not have loads as signed axes.
#[test]
fn a_profile_naming_a_missing_package_loads_as_axes() {
    let mut h = Harness::new();
    h.app.load_prefs(&json!({"preferences": {"navigator_style": "plugin:gone/box"}}).to_string());
    tick(&mut h);
    tick(&mut h);
    assert_eq!(h.app.preferences.navigator_style, crate::prefs::NavigatorStyle::Axes);
}

/// RFC 3: choosing applies the file's texture once; the person's later texture stands, also after
/// a restart.
#[test]
fn choosing_applies_the_texture_once_and_the_persons_choice_stands() {
    let mut h = Harness::new();
    install(&mut h, false, json!({"texture": "themed"}));
    tick(&mut h);
    choose(&mut h).unwrap();
    assert_eq!(h.app.preferences.navigator_texture, crate::prefs::NavigatorTexture::Themed);
    h.app.run("view.navigator", json!({"texture": "modeled"})).unwrap();
    tick(&mut h);
    tick(&mut h);
    assert_eq!(h.app.preferences.navigator_texture, crate::prefs::NavigatorTexture::Modeled, "not applied again");
    let saved = h.app.prefs();
    let mut again = Harness::new();
    again.app.load_prefs(&saved);
    assert_eq!(again.app.preferences.navigator_texture, crate::prefs::NavigatorTexture::Modeled);
}

/// RFC 2: with no `offer` the navigator stays as it was; with one, the package asks once when it
/// is turned on in the window: "Use this navigator" chooses it, and it is not asked again, also
/// after an update.
#[test]
fn the_offer_comes_once_and_use_it_chooses_the_navigator() {
    let mut h = Harness::new();
    install(&mut h, false, json!({}));
    tick(&mut h);
    crate::plugin_navigators::turned_on(&mut h.app, "perch");
    tick(&mut h);
    assert_eq!(crate::plugin_navigators::offered(&h.app), None, "no offer declared");
    assert_eq!(h.app.preferences.navigator_style, crate::prefs::NavigatorStyle::Axes);

    let mut h = Harness::new();
    let dir = install(&mut h, true, json!({}));
    tick(&mut h);
    assert_eq!(crate::plugin_navigators::offered(&h.app), None, "found in the folder, not turned on in the window");
    crate::plugin_navigators::turned_on(&mut h.app, "perch");
    tick(&mut h);
    assert_eq!(crate::plugin_navigators::offered(&h.app), Some(KEY));
    assert_eq!(h.app.preferences.navigator_style, crate::prefs::NavigatorStyle::Axes, "asking changes nothing");
    h.frames(2);
    crate::plugin_navigators::answer(&mut h.app, true);
    assert_eq!(crate::plugin_navigators::offered(&h.app), None);
    assert_eq!(h.app.preferences.navigator_style.name(), KEY);
    h.app.run("view.navigator", json!({"style": "axes"})).unwrap();
    crate::plugin_navigators::turned_on(&mut h.app, "perch");
    tick(&mut h);
    assert_eq!(crate::plugin_navigators::offered(&h.app), None, "not asked again");
    std::fs::write(dir.join("perch").join("plugin.json"), serde_json::to_vec(&manifest(true, "2")).unwrap()).unwrap();
    crate::plugin_navigators::turned_on(&mut h.app, "perch");
    tick(&mut h);
    assert_eq!(crate::plugin_navigators::offered(&h.app), None, "nor after an update");
}

/// RFC 2: "Not now" leaves the navigator as it was and the package is not asked again.
#[test]
fn not_now_leaves_the_navigator_and_is_not_asked_again() {
    let mut h = Harness::new();
    install(&mut h, true, json!({}));
    tick(&mut h);
    crate::plugin_navigators::turned_on(&mut h.app, "perch");
    tick(&mut h);
    assert_eq!(crate::plugin_navigators::offered(&h.app), Some(KEY));
    crate::plugin_navigators::answer(&mut h.app, false);
    assert_eq!(h.app.preferences.navigator_style, crate::prefs::NavigatorStyle::Axes);
    crate::plugin_navigators::turned_on(&mut h.app, "perch");
    tick(&mut h);
    assert_eq!(crate::plugin_navigators::offered(&h.app), None);
    assert!(h.app.preferences.navigator_offered.contains("perch"));
}

/// RFC 2: a package installed by the command line, MCP or a script never offers.
#[test]
fn a_package_installed_by_command_never_offers() {
    let mut h = Harness::new();
    let dir = h.dir.join("navigator-plugins");
    h.app.session.plugin_state.plugins_dir = Some(dir.clone());
    let text = serde_json::to_vec(&manifest(true, "1")).unwrap();
    let file = navigator_file(json!({}));
    let zip = solidcraft_io::safe_zip::write(&[("plugin.json", &text[..]), ("box.json", &file[..])]).unwrap();
    std::fs::create_dir_all(&h.dir).unwrap();
    let path = h.dir.join("perch.zip");
    std::fs::write(&path, zip).unwrap();
    h.app.run("plugin.install", json!({"path": path.to_string_lossy()})).unwrap();
    tick(&mut h);
    tick(&mut h);
    assert_eq!(listed(&h), vec![KEY.to_string()], "it is installed and listed");
    assert_eq!(crate::plugin_navigators::offered(&h.app), None);
    assert_eq!(h.app.preferences.navigator_style, crate::prefs::NavigatorStyle::Axes);
}

/// The faces of a box the isometric view shows, as the Custom navigator draws them.
fn visible_faces() -> Vec<u32> {
    let mut h = Harness::new();
    h.app.preferences.look_at_anim = false;
    h.app.run("solid.box", json!({"length": 40, "width": 20, "height": 10})).unwrap();
    let body = h.app.session.world_state().unwrap().bodies[0].name.clone();
    h.call("ui.prefs", json!({"navigator_style": "custom"}));
    h.app.run("view.navigator", json!({"body": body})).unwrap();
    h.frames(2);
    h.call("ui.view", json!({"view": "iso"}));
    (0..6_u32).filter(|f| crate::scenario::handle_at(&format!("body_gizmo:face:{f}")).is_some()).collect()
}

/// RFC 3: a click on a face the file gave a view looks along its `look` with its `up` up; a face
/// it did not list looks straight at itself.
#[test]
fn a_click_on_a_listed_face_uses_its_view_and_an_unlisted_face_looks_at_itself() {
    let faces = visible_faces();
    assert!(faces.len() >= 2, "{faces:?}");
    let (listed_face, plain_face) = (faces[0], faces[1]);
    let views = json!({listed_face.to_string(): {"look": [0.0, -1.0, 0.0], "up": [0.0, 0.0, 1.0]}});
    let mut h = Harness::new();
    install(&mut h, false, json!({"views": views}));
    h.app.preferences.look_at_anim = false;
    tick(&mut h);
    choose(&mut h).unwrap();
    h.app.run("solid.box", json!({"length": 40, "width": 20, "height": 10})).unwrap();
    h.frames(2);
    h.call("ui.view", json!({"view": "iso"}));
    let p = crate::scenario::handle_at(&format!("body_gizmo:face:{listed_face}")).expect("the listed face shows");
    h.call("ui.click", json!({"x": p.x, "y": p.y}));
    h.frames(2);
    let (right, up, back) = h.app.cam.basis();
    let _ = right;
    assert!(near(back, cad_values::Vec3::new(0.0, -1.0, 0.0)), "looks from -y: {back:?}");
    assert!(near(up, cad_values::Vec3::new(0.0, 0.0, 1.0)), "with z up: {up:?}");
    h.call("ui.view", json!({"view": "iso"}));
    let q = crate::scenario::handle_at(&format!("body_gizmo:face:{plain_face}")).expect("the other face shows");
    h.call("ui.click", json!({"x": q.x, "y": q.y}));
    h.frames(2);
    let body = h.app.session.world_state().unwrap().bodies[0].name.clone();
    let (_, normal) = crate::dialogs::planar_face(&h.app.session, &body, plain_face as usize).expect("planar");
    assert!(near(h.app.cam.back(), normal), "an unlisted face looks along its own normal");
}

/// RFC 9: the install review lists a package's navigators by their ids.
#[test]
fn the_install_review_lists_a_packages_navigators() {
    crate::i18n::install();
    let lines = crate::plugin_install::permission_lines(&json!({"id": "perch", "navigators": [{"id": "box", "source": "box.json"}]}));
    assert!(lines.iter().any(|line| line.contains("box")), "{lines:?}");
}

/// Two directions agree to 1e-6 in every component.
fn near(a: cad_values::Vec3, b: cad_values::Vec3) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6 && (a.z - b.z).abs() < 1e-6
}
