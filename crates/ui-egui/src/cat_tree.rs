//! Cat edition: the 3D view's navigator is a cat tree, or a cube.
//!
//! Both are ordinary custom view navigators ([`crate::view_gizmo`]): the snapshot of one body each,
//! kept in `assets/cat/` (the tree by `make_snapshot.py` from `cattree.sc`; the cube's is made
//! from a simplified Viewcube design). Both meet the rule a picked body meets: at most
//! 10,000 triangles. They are saved by name (`{"cat_builtin": "CatTree"}`), not as a mesh.
//!
//! The tree is the navigator until the person chooses another one: the default is applied at start
//! ([`apply_default`]) only while nothing was ever chosen, and any later change of style or body
//! ([`tick`]) is the person's choice, saved with the preferences (`cat_navigator`), so it wins
//! from then on. The style menu and Preferences > Navigation offer "Cat tree" and "Cube"
//! ([`choose`]).
//!
//! A click on a face of either looks along the nearest of the 26 directions to the face's normal
//! ([`snap`]); a click on what is part of a face ([`parts`]) is a click on that face. Browser tests
//! find the faces, edges, and corners through `cat_nav:*` handles (and the same under
//! `cat_tree:*` or `cat_cube:*` for that navigator), and the cat finds the
//! perch, the door, and the hook through [`Tree::anchors`].
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use cad_values::Vec3;
use egui::Pos2;
use serde_json::{Value, json};
use solidcraft_engine::geom::Mesh;
#[cfg(test)]
use solidcraft_engine::geom::Vec3Geom;

use crate::SolveApp;
use crate::context_menu::act;
use crate::prefs::{NavigatorStyle, NavigatorTexture};
use crate::ui_kit::Item;
use crate::view_gizmo::Shape;

/// The cat tree's name (its body in the snapshot, and what is saved).
pub const TREE: &str = "CatTree";
/// The cube's name.
pub const CUBE: &str = "Cube";

/// One navigator of the app's own.
pub struct Builtin {
    pub name: &'static str,
    /// The stored snapshot ([`Shape::from_builtin_json`] reads it).
    pub snapshot: &'static str,
    /// The message id of its label in the style menu and Preferences.
    pub label: &'static str,
    /// Handle and count prefix of this one alone.
    tag: &'static str,
}

pub static BUILTINS: [Builtin; 2] = [
    Builtin { name: TREE, snapshot: include_str!("../assets/cat/cattree_navigator.json"), label: "cat.nav.cat_tree", tag: "cat_tree" },
    Builtin { name: CUBE, snapshot: include_str!("../assets/cat/cube_navigator.json"), label: "cat.nav.cube", tag: "cat_cube" },
];

fn find(name: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|b| b.name == name)
}

/// The shape of built-in navigator `name`.
pub fn builtin(name: &str) -> Option<Shape> {
    let b = find(name)?;
    Shape::from_builtin_json(&serde_json::from_str::<Value>(b.snapshot).ok()?, b.name)
}

/// The anchors in the tree snapshot's own units (longest side 2, centred), from `anchors.json`.
pub const PERCH: [f64; 3] = [0.0, 0.0, 1.0];
pub const DOOR: [f64; 3] = [0.0, -0.66667, -0.03667];
pub const HOOK: [f64; 3] = [0.35, 0.0, 0.84];
/// One model millimetre in those units: the tree is 60 mm tall, its longest side, so half of it is 30 mm.
pub const MM: f64 = 1.0 / 30.0;
/// The door faces Front: -Y.
pub const DOOR_NORMAL: [f64; 3] = [0.0, -1.0, 0.0];

/// What the navigators remember.
pub struct Tree {
    /// The person chose a navigator (a style or a body): the default never applies again.
    pub chosen: bool,
    /// Style and body the last frame saw, to tell a change from outside ours.
    last: Option<(NavigatorStyle, Option<u64>)>,
    // values channel: the overlay values channel (not in this tree yet) sends these to the cat, in
    // slot order: 0 perch.x, 1 perch.y, 2 door.x, 3 door.y, 4 door_visible (1 or 0), 5 hook.x,
    // 6 hook.y, 7 zu (view points per model millimetre along screen-vertical). Screen positions in view points, from the navigator's own camera and
    // raster mapping; every slot is -1 when the tree is not drawn this frame.
    pub anchors: [f32; 8],
    /// Per flat face of the shape with this id: the snapped direction of its normal and its area.
    table: Option<(u64, Arc<HashMap<u32, (Vec3, f64)>>)>,
}

impl Default for Tree {
    fn default() -> Self {
        Tree { chosen: false, last: None, anchors: [-1.0; 8], table: None }
    }
}

impl Tree {
    /// What the preferences file keeps.
    pub fn stored(&self) -> Value {
        json!({ "chosen": self.chosen })
    }

    /// Read what the preferences file kept (a missing entry changes nothing), and take the
    /// navigator as it now stands as the baseline for [`tick`].
    pub fn loaded(&mut self, v: &Value, style: NavigatorStyle, shape: Option<u64>) {
        if v.pointer("/cat_navigator/chosen").and_then(Value::as_bool) == Some(true) {
            self.chosen = true;
        }
        self.last = Some((style, shape));
    }

    /// The faces' snapped directions and areas of `shape`, worked out once per shape, in one pass.
    fn table(&mut self, shape: &Shape) -> Arc<HashMap<u32, (Vec3, f64)>> {
        if let Some((id, t)) = &self.table
            && *id == shape.id
        {
            return Arc::clone(t);
        }
        let table = cad_geom::navigator::face_directions(&shape.mesh);
        let table = Arc::new(table);
        self.table = Some((shape.id, Arc::clone(&table)));
        table
    }
}

/// The 26 directions a click looks along: 6 axes, 12 edge diagonals, 8 corner diagonals.
#[cfg(test)]
pub fn directions() -> Vec<Vec3> {
    cad_geom::navigator::directions()
}

/// The nearest of the 26 directions to `normal`.
pub fn snap(normal: Vec3) -> Vec3 {
    cad_geom::navigator::snap(normal)
}

/// Above this height the tree is its lid: the top of the box is just over it.
const LID_FROM: f64 = 0.8;

/// The faces of a built-in navigator that are part of another face, each with that face: what is cut into a face and
/// coloured (the words and the door), the islands inside its letters, and on the `tree` the whole lid, which is all a
/// straight side view shows of the top. Without this the walls of a cut word look along their own sides.
pub fn parts(mesh: &Mesh, colours: &BTreeMap<u32, [u8; 3]>, tree: bool) -> BTreeMap<u32, u32> {
    // Each flat face's direction and area.
    let flat = cad_geom::navigator::face_directions(mesh);
    let area = |f: u32| flat.get(&f).map_or(0.0, |f| f.1);
    // Per face, its lowest and highest point; per point, the faces that meet there.
    let mut heights: BTreeMap<u32, (f64, f64)> = BTreeMap::new();
    let mut points: HashMap<[u64; 3], BTreeSet<u32>> = HashMap::new();
    for (t, &face) in mesh.triangle_indices().iter().zip(&mesh.tri_face) {
        let Some(p) = mesh.tri(t) else { continue };
        let height = heights.entry(face).or_insert((f64::INFINITY, f64::NEG_INFINITY));
        for v in p {
            *height = (height.0.min(v.z), height.1.max(v.z));
            points.entry([v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]).or_default().insert(face);
        }
    }
    let mut near: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for meeting in points.values() {
        for &face in meeting {
            near.entry(face).or_default().extend(meeting);
        }
    }
    let mut parts = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for &start in colours.keys() {
        if !seen.insert(start) {
            continue;
        }
        // The coloured faces that touch make one marking; `around` is what it is cut into.
        let mut marking = vec![start];
        let mut around = BTreeSet::new();
        let mut i = 0;
        while let Some(&face) = marking.get(i) {
            i += 1;
            for &next in near.get(&face).into_iter().flatten() {
                if !colours.contains_key(&next) {
                    around.insert(next);
                } else if seen.insert(next) {
                    marking.push(next);
                }
            }
        }
        let Some(host) = around.iter().copied().filter(|f| flat.contains_key(f)).max_by(|a, b| area(*a).total_cmp(&area(*b))) else { continue };
        // Only small islands beside it: what joins two large faces (the post) is a thing of its own.
        if around.iter().all(|&f| f == host || area(f) < area(host) * 0.25) {
            // A curved face beside it (an edge of the box the word reaches) stays clickable.
            let islands = around.iter().filter(|&&f| f != host && flat.contains_key(&f));
            parts.extend(marking.iter().chain(islands).map(|&f| (f, host)));
        }
    }
    if tree {
        let lid = || heights.iter().filter(|(_, h)| h.0 > LID_FROM && h.1 > LID_FROM + 0.02);
        // The disc's top: the highest flat plain face, the largest of those as high.
        let plain = lid().filter(|(f, _)| !colours.contains_key(*f) && flat.contains_key(*f));
        if let Some((&top, _)) = plain.max_by(|a, b| a.1.0.total_cmp(&b.1.0).then(area(*a.0).total_cmp(&area(*b.0)))) {
            parts.extend(lid().map(|(&f, _)| (f, top)));
            parts.remove(&top);
        }
    }
    parts
}

/// What a snapped direction is called by browser tests: `("face", "front")`, `("edge", "front-right")`,
/// `("corner", "front-right-top")`. The words go depth (front, back), then side (left, right), then
/// height (top, bottom); Front is -Y, Right +X, Top +Z.
pub fn direction_name(d: Vec3) -> Option<(&'static str, String)> {
    let sign = |x: f64| {
        if x > 0.1 {
            1
        } else if x < -0.1 {
            -1
        } else {
            0
        }
    };
    let words: Vec<&str> = [
        match sign(d.y) {
            -1 => Some("front"),
            1 => Some("back"),
            _ => None,
        },
        match sign(d.x) {
            -1 => Some("left"),
            1 => Some("right"),
            _ => None,
        },
        match sign(d.z) {
            1 => Some("top"),
            -1 => Some("bottom"),
            _ => None,
        },
    ]
    .into_iter()
    .flatten()
    .collect();
    let kind = match words.len() {
        1 => "face",
        2 => "edge",
        3 => "corner",
        _ => return None,
    };
    Some((kind, words.join("-")))
}

/// Built-in navigator `name` as the navigator: its shape, the Custom style, the body's own colours.
fn set_builtin(app: &mut SolveApp, name: &str) {
    let Some(shape) = builtin(name) else { return };
    app.view_gizmo.set_shape(shape);
    app.preferences.navigator_style = NavigatorStyle::Custom;
    app.preferences.navigator_texture = NavigatorTexture::Modeled;
    let id = app.view_gizmo.shape.as_ref().map(|s| s.id);
    app.cat_tree.last = Some((app.preferences.navigator_style, id));
}

/// Start: the tree is the navigator unless the person chose one (a saved style or body of their
/// own). Call after the saved preferences are loaded, before the first frame.
pub fn apply_default(app: &mut SolveApp) {
    if app.cat_tree.chosen {
        return;
    }
    if app.view_gizmo.shape.is_some() {
        // A body of their own, saved before this existed.
        app.cat_tree.chosen = true;
        return;
    }
    set_builtin(app, TREE);
    app.preferences.navigator_arrows = true;
    app.preferences.navigator_home = true;
}

/// The menu and Preferences pick a built-in navigator: the person's choice, kept from now on.
pub fn choose(app: &mut SolveApp, name: &str) {
    set_builtin(app, name);
    app.cat_tree.chosen = true;
}

/// The built-in navigator drawn now, if one is.
pub fn shown_builtin(app: &SolveApp) -> Option<&'static str> {
    if app.preferences.navigator_style != NavigatorStyle::Custom {
        return None;
    }
    app.view_gizmo.shape.as_ref().and_then(|s| s.builtin)
}

pub fn builtin_shown(app: &SolveApp) -> bool {
    shown_builtin(app).is_some()
}

/// Whether the navigator now is the cat tree.
pub fn is_tree(app: &SolveApp) -> bool {
    shown_builtin(app) == Some(TREE)
}

/// The style menu's picks for the built-ins, the one shown marked.
pub fn menu_items(app: &SolveApp) -> Vec<Item> {
    let shown = shown_builtin(app);
    BUILTINS
        .iter()
        .map(|b| {
            act("ui.navigatorStyle", solidcraft_ui_text::tr_by_id(b.label), "body")
                .with(json!({ "style": NavigatorStyle::Custom, "builtin": b.name }))
                .key(if shown == Some(b.name) { "current" } else { "" })
        })
        .collect()
}

/// Every frame, before the navigator is drawn: a change of style or body that was not ours is the
/// person's choice; the anchors read -1 until the tree is drawn.
pub fn tick(app: &mut SolveApp) {
    let now = (app.preferences.navigator_style, app.view_gizmo.shape.as_ref().map(|s| s.id));
    let t = &mut app.cat_tree;
    if t.last.is_some_and(|last| last != now) {
        t.chosen = true;
    }
    t.last = Some(now);
    t.anchors = [-1.0; 8];
    crate::scenario::publish_count("cat_nav:on", 0.0);
    for b in &BUILTINS {
        crate::scenario::publish_count(&format!("{}:on", b.tag), 0.0);
    }
    publish_anchors(&app.cat_tree.anchors);
}

const ANCHOR_NAMES: [&str; 3] = ["perch", "door", "hook"];

/// The anchors as counts (`cat_tree:anchor:<perch|door|hook>:<x|y>`, `cat_tree:anchor:door:visible`)
/// and handles (`cat_tree:anchor:<perch|door|hook>`: where they are on screen).
fn publish_anchors(a: &[f32; 8]) {
    for (name, slots) in ANCHOR_NAMES.into_iter().zip([[0, 1], [2, 3], [5, 6]]) {
        let [x, y] = slots.map(|i| a[i]);
        crate::scenario::publish_count(&format!("cat_tree:anchor:{name}:x"), f64::from(x));
        crate::scenario::publish_count(&format!("cat_tree:anchor:{name}:y"), f64::from(y));
        if x >= 0.0 && y >= 0.0 {
            crate::scenario::publish_handle(&format!("cat_tree:anchor:{name}"), Pos2::new(x, y));
        }
    }
    crate::scenario::publish_count("cat_tree:anchor:door:visible", f64::from(a[4]));
}

/// A built-in navigator was drawn: for the tree its anchors (view points, in slot order), and the
/// test handles. `faces` is each visible face's handle point on screen (`body_gizmo:face:<n>`).
pub fn drawn(app: &mut SolveApp, shape: &Shape, centre: Pos2, anchors: Option<[f32; 8]>, faces: &[(u32, Pos2)]) {
    let Some(builtin) = shape.builtin.and_then(find) else { return };
    if let Some(a) = anchors {
        app.cat_tree.anchors = a;
        publish_anchors(&a);
    }
    let table = app.cat_tree.table(shape);
    // One handle per direction: the visible face of it with the most area.
    let mut best: HashMap<String, (f64, Pos2)> = HashMap::new();
    // A part's handle would name its face's direction from a place off that face.
    for (face, at) in faces.iter().filter(|(face, _)| shape.whole(*face) == *face) {
        let Some((direction, area)) = table.get(face) else { continue };
        let Some((kind, name)) = direction_name(*direction) else { continue };
        let slot = best.entry(format!("{kind}:{name}")).or_insert((-1.0, *at));
        if *area > slot.0 {
            *slot = (*area, *at);
        }
    }
    for (name, (_, at)) in best {
        crate::scenario::publish_handle(&format!("cat_nav:{name}"), at);
        crate::scenario::publish_handle(&format!("{}:{name}", builtin.tag), at);
    }
    crate::scenario::publish_handle("cat_nav:on", centre);
    crate::scenario::publish_handle(&format!("{}:on", builtin.tag), centre);
    crate::scenario::publish_count("cat_nav:on", 1.0);
    crate::scenario::publish_count(&format!("{}:on", builtin.tag), 1.0);
}

#[cfg(test)]
mod tests {
    use solidcraft_engine::geom::MeshGeom;

    use super::*;

    fn shape(name: &str) -> Shape {
        builtin(name).unwrap_or_else(|| panic!("the built-in {name} loads"))
    }

    /// The view from the front, right, and top.
    fn iso(h: &mut crate::scenario::Harness) {
        h.app.cam.yaw = -std::f64::consts::FRAC_PI_4;
        h.app.cam.pitch = 0.615_479_7;
        h.app.cam.roll = 0.0;
    }

    #[test]
    fn cat_the_embedded_snapshots_parse_within_the_10000_triangle_limit() {
        for b in &BUILTINS {
            let s = shape(b.name);
            assert_eq!(s.builtin, Some(b.name));
            let n = s.mesh.triangles.len();
            assert!((12..=crate::view_gizmo::MAX_TRIANGLES).contains(&n), "{} has {n} triangles", b.name);
            if b.name == TREE {
                assert!(!s.mesh.edges.is_empty() && n > 1000, "the tree has outline edges");
            }
            assert!(s.colour.is_some() && !s.face_colours.is_empty(), "{}: body and face colours", b.name);
            // Saved by name, and read back as the same built-in.
            assert_eq!(s.to_json(), json!({ "cat_builtin": b.name }));
            assert_eq!(Shape::from_json(&s.to_json()).map(|a| a.mesh.triangles.len()), Some(n));
        }
        let tree = shape(TREE);
        let b = tree.mesh.bounds();
        let size = b.max - b.min;
        // Normalised to 2 tall, the condo with navigator-size labels is 1.5384 wide.
        assert!((size.z - 2.0).abs() < 1e-3 && (size.x - 1.5384).abs() < 1e-3, "{size:?}");
    }

    #[test]
    fn cat_a_body_over_the_picked_limit_is_still_refused() {
        let mut s = solidcraft_engine::Session::default();
        s.execute("solid.box", &json!({"length": 40, "width": 20, "height": 10})).unwrap();
        let mesh = s.world_state().unwrap().bodies[0].mesh();
        let mut big = (*mesh).clone();
        while big.triangles.len() <= crate::view_gizmo::MAX_TRIANGLES {
            let offset = u32::try_from(big.positions.len()).unwrap();
            let shift = Vec3::new(0.0, 0.0, 0.001 * big.triangles.len() as f64);
            big.positions.extend(mesh.positions.iter().map(|p| *p + shift));
            big.normals.extend(mesh.normals.iter().copied());
            big.triangles.extend(mesh.triangles.iter().map(|t| t.map(|i| i + offset)));
            big.tri_face.extend(mesh.tri_face.iter().copied());
        }
        assert!(big.triangles.len() > crate::view_gizmo::MAX_TRIANGLES);
        assert!(Shape::of("Big", &big, None, &std::collections::BTreeMap::new()).is_none(), "a picked body keeps the 10,000 limit");
    }

    #[test]
    fn cat_the_default_navigator_is_the_tree_until_a_choice() {
        let mut h = crate::scenario::Harness::new();
        assert_eq!(h.app.preferences.navigator_style, NavigatorStyle::Axes, "the harness starts stock");
        apply_default(&mut h.app);
        assert!(is_tree(&h.app) && !h.app.cat_tree.chosen);
        assert_eq!(h.app.preferences.navigator_texture, NavigatorTexture::Modeled);
        assert!(h.app.preferences.navigator_arrows && h.app.preferences.navigator_home);
        assert_eq!(crate::view_gizmo::style(&h.app), NavigatorStyle::Custom);
        h.frames(2);
        assert!(!h.app.cat_tree.chosen, "applying the default is not a choice");
        assert_eq!(crate::scenario::count_of("cat_tree:on"), Some(1.0), "the tree is drawn");
        assert_eq!(crate::scenario::count_of("cat_nav:on"), Some(1.0));
    }

    #[test]
    fn a_saved_cat_tree_body_is_drawn_from_this_builds_model() {
        let saved: serde_json::Value = serde_json::from_str(BUILTINS[0].snapshot).expect("the tree snapshot");
        let shape = crate::view_gizmo::Shape::from_json(&saved).expect("the saved tree reads");
        let expected = if crate::edition::SOLIDCAT { Some(TREE) } else { None };
        assert_eq!(shape.builtin, expected, "SolidCat treats a saved Cat Tree as its built-in one");
    }

    #[test]
    fn cat_drawn_navigator_handles_follow_the_current_frame() {
        let mut h = crate::scenario::Harness::new();
        apply_default(&mut h.app);
        h.frames(2);
        let outer = crate::scenario::rect_of("axis_view:outer").expect("the tree navigator rect");
        let tree = crate::scenario::handle_at("cat_tree:on").expect("the drawn tree has a handle");
        assert!(outer.contains(tree));
        assert_eq!(tree, outer.center());
        assert_eq!(crate::scenario::handle_at("cat_nav:on"), Some(tree));
        assert!(crate::scenario::handle_at("cat_cube:on").is_none());

        choose(&mut h.app, CUBE);
        h.frames(2);
        let outer = crate::scenario::rect_of("axis_view:outer").expect("the cube navigator rect");
        let cube = crate::scenario::handle_at("cat_cube:on").expect("the drawn cube has a handle");
        assert!(outer.contains(cube));
        assert_eq!(cube, outer.center());
        assert_eq!(crate::scenario::handle_at("cat_nav:on"), Some(cube));
        assert!(crate::scenario::handle_at("cat_tree:on").is_none(), "the previous frame's tree handle is cleared");
        assert_eq!(crate::scenario::count_of("cat_cube:on"), Some(1.0));
        assert_eq!(crate::scenario::count_of("cat_tree:on"), Some(0.0));

        h.call("ui.prefs", json!({"navigator_style": "axes"}));
        h.frames(2);
        for tag in ["cat_nav:on", "cat_tree:on", "cat_cube:on"] {
            assert!(crate::scenario::handle_at(tag).is_none(), "{tag} is absent when no built-in is drawn");
            assert_eq!(crate::scenario::count_of(tag), Some(0.0));
        }
    }

    #[test]
    fn cat_a_users_choice_persists_and_wins() {
        let mut h = crate::scenario::Harness::new();
        apply_default(&mut h.app);
        h.frames(2);
        h.call("ui.prefs", json!({"navigator_style": "axes"}));
        h.frames(2);
        assert!(h.app.cat_tree.chosen, "a style picked is a choice");
        let saved = h.app.prefs();
        let mut other = crate::scenario::Harness::new();
        other.app.load_prefs(&saved);
        apply_default(&mut other.app);
        other.frames(2);
        assert_eq!(other.app.preferences.navigator_style, NavigatorStyle::Axes, "the choice survives a restart");
        assert!(!is_tree(&other.app));
        // Cat tree again, and the cube: each kept by name.
        for name in [TREE, CUBE] {
            choose(&mut other.app, name);
            assert_eq!(shown_builtin(&other.app), Some(name));
            assert!(other.app.cat_tree.chosen);
            let mut third = crate::scenario::Harness::new();
            third.app.load_prefs(&other.app.prefs());
            apply_default(&mut third.app);
            assert_eq!(shown_builtin(&third.app), Some(name), "{name} comes back");
        }
        // Never chosen and no body: the default, also over the stock axes saved by an older build.
        let mut fresh = crate::scenario::Harness::new();
        fresh.app.load_prefs(r#"{"preferences":{"navigator_style":"axes"}}"#);
        apply_default(&mut fresh.app);
        assert!(is_tree(&fresh.app));
        // The cube chosen stays the cube, not the tree.
        let mut cube = crate::scenario::Harness::new();
        apply_default(&mut cube.app);
        choose(&mut cube.app, CUBE);
        cube.frames(2);
        assert_eq!(shown_builtin(&cube.app), Some(CUBE));
        assert_eq!(crate::scenario::count_of("cat_cube:on"), Some(1.0));
        assert_eq!(crate::scenario::count_of("cat_tree:on"), Some(0.0));
    }

    #[test]
    fn cat_a_body_of_the_users_own_is_kept() {
        let mut h = crate::scenario::Harness::new();
        h.app.run("solid.box", json!({"length": 40, "width": 20, "height": 10})).unwrap();
        let name = h.app.session.world_state().unwrap().bodies[0].name.clone();
        h.app.run("view.navigator", json!({"style": "custom", "body": name})).unwrap();
        let mut other = crate::scenario::Harness::new();
        other.app.load_prefs(&h.app.prefs());
        apply_default(&mut other.app);
        assert_eq!(other.app.view_gizmo.shape.as_ref().map(|s| s.name.clone()), Some(name));
        assert!(!builtin_shown(&other.app) && other.app.cat_tree.chosen);
    }

    #[test]
    fn cat_clicks_snap_to_one_of_26_directions() {
        assert_eq!(directions().len(), 26);
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let t = 1.0 / 3.0_f64.sqrt();
        for (normal, want) in [
            (Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, -1.0, 0.0)),
            (Vec3::new(0.02, -0.99, 0.1), Vec3::new(0.0, -1.0, 0.0)),
            (Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)),
            (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, 1.0)),
            (Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 0.0, -1.0)),
            (Vec3::new(r, -r, 0.0), Vec3::new(r, -r, 0.0)),
            (Vec3::new(0.0, r, r), Vec3::new(0.0, r, r)),
            (Vec3::new(-r, 0.0, -r), Vec3::new(-r, 0.0, -r)),
            (Vec3::new(t, -t, t), Vec3::new(t, -t, t)),
            (Vec3::new(-t, -t, -t), Vec3::new(-t, -t, -t)),
            // A cylinder's side (the post, the doorway) facing between two axes.
            (Vec3::new(0.95, -0.2, 0.0), Vec3::new(1.0, 0.0, 0.0)),
            (Vec3::new(0.6, -0.8, 0.0), Vec3::new(r, -r, 0.0)),
        ] {
            let got = snap(normal);
            assert!((got - want).len() < 1e-9, "{normal:?} -> {got:?}, wanted {want:?}");
        }
        assert_eq!(direction_name(Vec3::new(0.0, -1.0, 0.0)), Some(("face", "front".to_string())));
        assert_eq!(direction_name(Vec3::new(r, -r, 0.0)), Some(("edge", "front-right".to_string())));
        assert_eq!(direction_name(Vec3::new(-t, t, t)), Some(("corner", "back-left-top".to_string())));
    }

    #[test]
    fn cat_clicking_a_face_looks_along_the_snapped_direction_and_publishes_handles() {
        for name in [TREE, CUBE] {
            let mut h = crate::scenario::Harness::new();
            h.app.preferences.look_at_anim = false;
            choose(&mut h.app, name);
            iso(&mut h);
            h.frames(3);
            assert_eq!(crate::scenario::count_of("cat_nav:on"), Some(1.0), "{name} drawn");
            // The iso view shows the front, right, and top faces, and no back one.
            for face in ["front", "right", "top"] {
                assert!(crate::scenario::handle_at(&format!("cat_nav:face:{face}")).is_some(), "{name}: {face} handle");
            }
            assert!(crate::scenario::handle_at("cat_nav:face:back").is_none(), "{name}: hidden");
            let front = crate::scenario::handle_at("cat_nav:face:front").unwrap();
            h.call("ui.click", json!({"x": front.x, "y": front.y}));
            h.frames(3);
            let cam = h.app.cam;
            assert!(cam.pitch.abs() < 1e-6 && cam.yaw.abs() < 1e-6, "{name}: front view: yaw {} pitch {}", cam.yaw, cam.pitch);
        }
    }

    #[test]
    fn cat_the_words_the_door_and_the_lid_give_their_own_face() {
        let mut h = crate::scenario::Harness::new();
        h.app.preferences.look_at_anim = false;
        choose(&mut h.app, TREE);
        let tree = shape(TREE);
        // A marking lies on the side its points are furthest out on; the post (tan) is not one.
        let side = |face: u32| -> Option<Vec3> {
            let t = tree.mesh.tri_face.iter().position(|f| *f == face)?;
            let p = tree.mesh.tri(tree.mesh.triangles.get(t)?)?;
            let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
            let (x, y, z) = (c.x.abs(), c.y.abs(), c.z.abs());
            Some(if x > y && x > z {
                Vec3::new(c.x.signum(), 0.0, 0.0)
            } else if y > z {
                Vec3::new(0.0, c.y.signum(), 0.0)
            } else {
                Vec3::new(0.0, 0.0, c.z.signum())
            })
        };
        let mut sides = BTreeSet::new();
        for (&face, _) in tree.face_colours.iter().filter(|(_, c)| **c != [185, 138, 78]) {
            let want = side(face).expect("a coloured face has a triangle");
            let t = tree.mesh.tri_face.iter().position(|f| *f == face).unwrap();
            let got = tree.face_normal(tree.whole_triangle(t)).map(snap).unwrap();
            assert!((got - want).len() < 1e-9, "face {face}: {got:?}, wanted {want:?}");
            sides.insert(direction_name(want).unwrap().1);
        }
        assert_eq!(sides.len(), 6, "words on all six sides: {sides:?}");
        // With the pointer: every word and door face seen from a corner, then the lid seen from the front.
        let click = |h: &mut crate::scenario::Harness, face: u32| -> Option<Vec3> {
            let p = crate::scenario::handle_at(&format!("body_gizmo:face:{face}"))?;
            h.call("ui.click", json!({"x": p.x, "y": p.y}));
            h.frames(3);
            Some(h.app.cam.back())
        };
        let mut clicked = BTreeSet::new();
        for &face in tree.face_colours.keys().filter(|f| tree.whole(**f) != **f) {
            iso(&mut h);
            h.frames(3);
            let Some(back) = click(&mut h, face) else { continue };
            let want = side(face).unwrap();
            assert!(back.dist(want) < 1e-6, "face {face}: looks from {back:?}, not {want:?}");
            clicked.insert(direction_name(want).unwrap().1);
        }
        assert_eq!(clicked, ["front", "right", "top"].map(String::from).into());
        h.call("ui.view", json!({"view": "front"}));
        h.frames(3);
        let of_lid = |f: &u32| tree.whole(*f) != *f && !tree.face_colours.contains_key(f) && side(*f) == Some(Vec3::Z);
        let seen = |f: &u32| crate::scenario::handle_at(&format!("body_gizmo:face:{f}")).is_some();
        let shown = tree.mesh.tri_face.iter().copied().filter(of_lid).find(seen);
        let back = click(&mut h, shown.expect("the lid shows from the front")).unwrap();
        assert!(back.dist(Vec3::Z) < 1e-6, "the lid seen from the front looks from the top: {back:?}");
        // The plain cube's faces are each their own.
        let cube = shape(CUBE);
        assert!(cube.mesh.tri_face.iter().all(|f| cube.whole(*f) == *f));
    }

    #[test]
    fn cat_anchors_sit_inside_the_navigator_for_the_iso_view_and_are_minus_one_when_hidden() {
        let mut h = crate::scenario::Harness::new();
        assert_eq!(h.app.cat_tree.anchors, [-1.0; 8], "not drawn yet");
        apply_default(&mut h.app);
        iso(&mut h);
        h.frames(3);
        let outer = crate::scenario::rect_of("axis_view:outer").expect("the navigator is shown");
        let a = h.app.cat_tree.anchors;
        for (x, y) in [(a[0], a[1]), (a[2], a[3]), (a[5], a[6])] {
            assert!(outer.contains(Pos2::new(x, y)), "({x}, {y}) in {outer:?}");
        }
        assert!(a[7] > 0.0 && a[7] < 10.0, "slot 7: view points per model millimetre, {a:?}");
        // Seen from the front, right, and top: the perch is above the door on screen, and the door shows.
        assert!(a[1] < a[3], "the perch is above the door on screen: {a:?}");
        assert_eq!(a[4], 1.0, "the door faces the viewer in the iso view");
        assert!(crate::scenario::handle_at("cat_tree:anchor:perch").is_some());
        // From behind the door is out of sight.
        h.app.cam.yaw = std::f64::consts::PI;
        h.frames(3);
        assert_eq!(h.app.cat_tree.anchors[4], 0.0, "the door is on the far side");
        // The cube has no cat anchors, and Axes draws nothing: every slot -1.
        for (style, name) in [("custom", Some(CUBE)), ("axes", None)] {
            if let Some(name) = name {
                choose(&mut h.app, name);
            }
            h.call("ui.prefs", json!({"navigator_style": style}));
            h.frames(2);
            assert_eq!(h.app.cat_tree.anchors, [-1.0; 8], "{style}");
        }
        assert_eq!(crate::scenario::count_of("cat_nav:on"), Some(0.0));
    }
}
