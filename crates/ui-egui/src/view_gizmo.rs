//! The custom view navigator: a body of the user's choice drawn in place of the signed axes
//! (`viewport::body_gizmo` draws it). A right-click on any view navigator offers Axes and
//! Custom ([`menu_items`]); Custom opens the Custom View Navigator panel, a feature panel with OK
//! and Cancel ([`start`], [`rows`], [`run_dialog`]): the body is picked in the view, then its
//! texture (the colours, or the body's own) and whether the rotation arrows and
//! Home button go around it. The navigator previews the panel's choices while it is open. OK
//! runs `view.navigator` ([`command`]), which scripts and the control channel run too.
//!
//! The body is kept as a snapshot of its display mesh, stored with the preferences and in
//! settings profiles, so it stays across runs and designs and travels with an exported profile.
//! The snapshot is scaled so its longest side is 2 and packed as 16-bit whole numbers of
//! 1/10000 ([`Shape`]): every body is the same size in the gizmo, and the stored form stays
//! small. Faces and edges keep their identities, so the gizmo can light one face and outline it.
use serde_json::{Value, json};
pub use solidcraft_engine::navigator::Shape;
use solidcraft_engine::navigator::snapshot_of;
use std::sync::Arc;

use crate::SolveApp;
use crate::context_menu::act;
use crate::dialogs::Kind;
use crate::prefs::{NavigatorStyle, NavigatorTexture};
use crate::selection::{BODIES, SelInput};
use crate::ui_kit::Item;
use solidcraft_engine::Sel;

/// The custom navigator's body.
#[derive(Default)]
pub struct State {
    /// The body drawn in place of the signed axes (`None`: the axes are drawn).
    pub shape: Option<Shape>,
    /// The stored form of `shape`, made once when it is chosen.
    stored: Option<Value>,
}

impl State {
    /// What the preferences file keeps (`null`: no body).
    pub fn stored(&self) -> Value {
        self.stored.clone().unwrap_or(Value::Null)
    }

    /// Read what the preferences file kept; anything unreadable leaves no body.
    pub fn load(&mut self, v: Option<&Value>) {
        self.shape = v.and_then(Shape::from_json);
        self.stored = self.shape.as_ref().map(Shape::to_json);
    }

    fn set(&mut self, shape: Option<Shape>) {
        self.stored = shape.as_ref().map(Shape::to_json);
        self.shape = shape;
    }
}

/// The menu a right-click on the view navigator opens: Axes and Custom, the current one
/// marked. Custom opens the Custom View Navigator panel, which sets it on OK.
pub(crate) fn menu_items(app: &SolveApp) -> Vec<Item> {
    let mut items: Vec<Item> = NavigatorStyle::ALL
        .into_iter()
        .map(|style| {
            let (label, icon) = match style {
                NavigatorStyle::Axes => (tr!(app, "prefs.axes"), "origin"),
                NavigatorStyle::Custom => (solidcraft_ui_text::tr_label("Custom"), "body"),
                NavigatorStyle::Plugin(_) => ("", "body"),
            };
            act("ui.navigatorStyle", label, icon).with(json!({ "style": style })).key(if app.preferences.navigator_style == style {
                "current"
            } else {
                ""
            })
        })
        .collect();
    // The navigators packages carry, after Signed axes and Custom, by name with the package's name.
    for listed in crate::plugin_navigators::available(app) {
        let label = tr!(app, "view_gizmo.plugin_navigator", name = listed.name.as_str(), package = listed.package_name.as_str());
        items.push(
            act("ui.navigatorStyle", &label, "body")
                .with(json!({ "style": listed.key }))
                .key(if app.preferences.navigator_style.name() == listed.key { "current" } else { "" }),
        );
    }
    // The design's own Home view (#19972): the camera as it is now, and back to the iso view.
    items.push(Item::sep());
    items.push(act("ui.setHome", "Set Current View as Home", "home"));
    items.push(crate::context_menu::cmd(app, "view.reset_home", "Reset Home View"));
    items
}

/// Make the camera as it is now the design's Home view (`view.set_home`).
pub(crate) fn set_home(app: &mut SolveApp) {
    let done =
        serde_json::to_value(app.cam.captured()).map_err(|e| e.to_string()).and_then(|camera| app.run("view.set_home", json!({ "camera": camera })));
    if let Err(e) = done {
        app.set_status(e, true);
    }
}

/// A menu pick: Axes or a package's navigator at once; Custom opens its panel, as the toolbar would.
pub(crate) fn pick_style(app: &mut SolveApp, style: NavigatorStyle) {
    if style == NavigatorStyle::Custom {
        app.start("view.navigator");
    } else if let Err(e) = app.run("view.navigator", json!({ "style": style })) {
        app.set_status(e, true);
    }
}

/// Draw body `name` of the open design as the gizmo (`None`: no body, the signed axes again).
fn set_body(app: &mut SolveApp, name: Option<&str>) -> Result<(), String> {
    let shape = match name {
        None => None,
        Some(name) => Some(snapshot_of(&app.session, name).map_err(|reason| solidcraft_ui_text::tr_by_id(reason).to_string())?),
    };
    app.view_gizmo.set(shape);
    Ok(())
}

/// `view.navigator`, after the engine checked its parameters: set what it names, then reply with
/// the whole navigator. A refused body changes nothing.
pub(crate) fn command(app: &mut SolveApp, v: &Value) -> Result<Value, String> {
    let field = |key: &str| v.get(key).filter(|x| !x.is_null()).cloned();
    let style: Option<NavigatorStyle> = field("style").map(serde_json::from_value).transpose().map_err(|e| e.to_string())?;
    let texture: Option<NavigatorTexture> = field("texture").map(serde_json::from_value).transpose().map_err(|e| e.to_string())?;
    // A package's navigator that isn't available is refused before anything changes.
    let chosen = match style.and_then(NavigatorStyle::plugin) {
        Some(navigator) => {
            let key = navigator.key();
            Some(crate::plugin_navigators::resolve(app, &key).ok_or_else(|| tr!("view_gizmo.plugin_unavailable", name = key.as_str()).to_string())?)
        }
        None => None,
    };
    match v.get("body") {
        None => {}
        Some(Value::Null) => set_body(app, None)?,
        Some(Value::String(name)) => set_body(app, Some(name))?,
        Some(_) => return Err("`body` must be a body name or null".into()),
    }
    let p = &mut app.preferences;
    if let Some(style) = style {
        p.navigator_style = style;
    }
    // Choosing a package's navigator sets the texture it asks for, once, as if it had been picked in
    // the same step; a `texture` in the same call wins, and the person's own choice stands after.
    if let Some(loaded) = &chosen {
        p.navigator_texture = match loaded.texture {
            Some(solidcraft_engine::plugin::navigator::Texture::Themed) => NavigatorTexture::Themed,
            _ => NavigatorTexture::Modeled,
        };
    }
    if let Some(texture) = texture {
        p.navigator_texture = texture;
    }
    if let Some(on) = field("arrows").and_then(|x| x.as_bool()) {
        p.navigator_arrows = on;
    }
    if let Some(on) = field("home").and_then(|x| x.as_bool()) {
        p.navigator_home = on;
    }
    Ok(json!({
        "style": p.navigator_style,
        "body": app.view_gizmo.shape.as_ref().map(|s| s.name.clone()),
        "texture": p.navigator_texture,
        "arrows": p.navigator_arrows,
        "home": p.navigator_home,
    }))
}

/// The custom navigator's texture, arrows and Home, as a settings profile keeps them.
pub(crate) fn profile_settings(app: &SolveApp) -> Value {
    let p = &app.preferences;
    json!({"texture": p.navigator_texture, "arrows": p.navigator_arrows, "home": p.navigator_home})
}

/// A profile's navigator settings cut down to the ones this version reads.
pub(crate) fn checked_profile_settings(v: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(t) = v.get("texture").filter(|t| serde_json::from_value::<NavigatorTexture>((*t).clone()).is_ok()) {
        out.insert("texture".into(), t.clone());
    }
    for key in ["arrows", "home"] {
        if let Some(on) = v.get(key).and_then(Value::as_bool) {
            out.insert(key.into(), json!(on));
        }
    }
    Value::Object(out)
}

/// Apply a profile's (checked) navigator settings; a missing one keeps its current value.
pub(crate) fn apply_profile_settings(app: &mut SolveApp, v: &Value) {
    let p = &mut app.preferences;
    if let Some(t) = v.get("texture").and_then(|t| serde_json::from_value(t.clone()).ok()) {
        p.navigator_texture = t;
    }
    if let Some(on) = v.get("arrows").and_then(Value::as_bool) {
        p.navigator_arrows = on;
    }
    if let Some(on) = v.get("home").and_then(Value::as_bool) {
        p.navigator_home = on;
    }
}

/// The Custom View Navigator panel's settings; its body is the panel's selection input.
#[derive(Clone, Debug)]
pub struct Form {
    pub texture: NavigatorTexture,
    pub arrows: bool,
    pub home: bool,
    /// The picked body and its snapshot (or why it can't be the navigator), which the navigator
    /// previews while the panel is open.
    preview: Option<(String, Result<Shape, &'static str>)>,
}

/// The panel opened by `view.navigator` from the toolbar or the navigator's menu, filled with
/// the navigator as it is (its body picked when the open design has that very body, not just one
/// of the same name, so OK on a changed texture keeps the body).
pub(crate) fn start(app: &SolveApp, id: &str) -> Option<(Kind, Vec<SelInput>)> {
    (id == "view.navigator").then(|| {
        let mut body = SelInput::new("Body", BODIES, false);
        if let Some(shape) = &app.view_gizmo.shape
            && Shape::of_body(&app.session, &shape.name).is_some_and(|own| own.to_json() == app.view_gizmo.stored())
        {
            body.items.push(Sel::Body { name: shape.name.clone() });
        }
        let p = &app.preferences;
        (Kind::ViewNavigator(Form { texture: p.navigator_texture, arrows: p.navigator_arrows, home: p.navigator_home, preview: None }), vec![body])
    })
}

/// The body picked in the panel.
fn picked(inputs: &[SelInput]) -> Option<&str> {
    inputs.first()?.items.iter().find_map(|s| match s {
        Sel::Body { name } => Some(name.as_str()),
        _ => None,
    })
}

/// The panel's rows under its body input: why a picked body can't be the navigator, the
/// texture, the arrows and Home.
pub(crate) fn rows(app: &SolveApp, host: &mut impl crate::dialogs::tool_body::ToolBody, form: &mut Form, inputs: &[SelInput]) {
    let body = picked(inputs);
    if form.preview.as_ref().map(|(name, _)| name.as_str()) != body {
        form.preview = body.map(|name| (name.to_string(), snapshot_of(&app.session, name)));
    }
    use crate::tool_form::Field;
    let mut fields = Vec::new();
    if let Some((_, Err(reason))) = &form.preview {
        fields.push(Field::error_status("view_gizmo_refused", solidcraft_ui_text::tr_by_id(reason)));
    }
    let mut modeled = form.texture == NavigatorTexture::Modeled;
    fields.extend([
        Field::binary("texture", tr!("view_gizmo.texture"), &mut modeled, [tr!("view_gizmo.themed"), solidcraft_ui_text::tr_label("Modeled")]),
        Field::toggle("arrows", tr!("view_gizmo.arrows"), &mut form.arrows).target("view_gizmo:arrows"),
        Field::toggle("home", tr!("view_gizmo.home"), &mut form.home).target("view_gizmo:home"),
        Field::hint("view_gizmo_note", tr!("view_gizmo.note")),
    ]);
    host.show(fields);
    form.texture = if modeled { NavigatorTexture::Modeled } else { NavigatorTexture::Themed };
}

/// OK: the custom navigator with the panel's body (or the one it has), texture, arrows and Home.
pub(crate) fn run_dialog(app: &mut SolveApp, form: &Form, inputs: &[SelInput]) -> Result<(), String> {
    if let Some((_, Err(reason))) = &form.preview {
        return Err(solidcraft_ui_text::tr_by_id(reason).to_string());
    }
    let mut params = json!({"style": NavigatorStyle::Custom, "texture": form.texture, "arrows": form.arrows, "home": form.home});
    if let (Some(body), Some(o)) = (picked(inputs), params.as_object_mut()) {
        o.insert("body".into(), json!(body));
    }
    app.run("view.navigator", params).map(|_| ())
}

/// What the navigator shows now: while the Custom View Navigator panel is open, the custom
/// navigator as the panel stands (its picked body, else the kept one); otherwise as set.
pub(crate) struct Shown {
    pub style: NavigatorStyle,
    pub shape: Option<Shape>,
    /// The package's navigator drawn, when one is: its views say where a click on a face looks.
    pub loaded: Option<Arc<solidcraft_engine::navigator::Loaded>>,
    pub texture: NavigatorTexture,
    pub arrows: bool,
    pub home: bool,
}

/// The navigator the view lays out for: Custom stands as the signed axes until a body is chosen,
/// and a package's navigator while it is off or can't be read.
pub(crate) fn style(app: &SolveApp) -> NavigatorStyle {
    match app.preferences.navigator_style {
        NavigatorStyle::Custom if app.view_gizmo.shape.is_none() => NavigatorStyle::Axes,
        NavigatorStyle::Plugin(navigator) if crate::plugin_navigators::ready(app, &navigator.key()).is_none() => NavigatorStyle::Axes,
        style => style,
    }
}

pub(crate) fn shown(app: &SolveApp) -> Shown {
    let p = &app.preferences;
    match app.dialog.as_ref().map(|d| &d.kind) {
        Some(Kind::ViewNavigator(form)) => Shown {
            style: NavigatorStyle::Custom,
            loaded: None,
            shape: match &form.preview {
                Some((_, Ok(shape))) => Some(shape.clone()),
                _ => app.view_gizmo.shape.clone(),
            },
            texture: form.texture,
            arrows: form.arrows,
            home: form.home,
        },
        _ => {
            let package = p.navigator_style.plugin().and_then(|navigator| crate::plugin_navigators::ready(app, &navigator.key()));
            Shown {
                // A package's navigator that isn't available draws the signed axes.
                style: if p.navigator_style.plugin().is_some() && package.is_none() { NavigatorStyle::Axes } else { p.navigator_style },
                shape: match &package {
                    Some(loaded) => Some(loaded.shape.clone()),
                    None => app.view_gizmo.shape.clone(),
                },
                loaded: package,
                texture: p.navigator_texture,
                arrows: p.navigator_arrows,
                home: p.navigator_home,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cad_values::Vec3;
    use solidcraft_engine::geom::{Mesh, MeshGeom, Vec3Geom};
    use solidcraft_engine::navigator::{MAX_EDGE_POINTS, MAX_EDGES, MAX_NAME, MAX_TRIANGLES, NO_FACE, fits, refusal};
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn box_mesh() -> Arc<Mesh> {
        let mut s = solidcraft_engine_app::session();
        s.execute("solid.box", &json!({"length": 40, "width": 20, "height": 10})).unwrap();
        s.world_state().unwrap().bodies[0].mesh()
    }

    #[test]
    fn a_body_at_the_aspect_limit_is_still_accepted_once_packed() {
        let bar = |thin: f64| {
            let mut s = solidcraft_engine_app::session();
            s.execute("solid.box", &json!({"length": 50, "width": thin, "height": thin})).unwrap();
            // Turned 45 degrees about its length, so the packing rounds its thin widths.
            let mut mesh = (*s.world_state().unwrap().bodies[0].mesh()).clone();
            let r = std::f64::consts::FRAC_1_SQRT_2;
            for p in &mut mesh.positions {
                *p = Vec3::new(p.x, r * (p.y - p.z), r * (p.y + p.z));
            }
            Shape::of("Bar", &mesh, None, &BTreeMap::new())
        };
        assert!(bar(10.0001).is_some(), "just inside 5:1 stays inside after packing");
        assert!(bar(9.9).is_none(), "clearly past 5:1 is still refused");
    }

    #[test]
    fn snapshots_round_trip_at_the_same_size_whatever_the_body() {
        let m = box_mesh();
        let shape = Shape::of("Body1", &m, Some([200, 30, 40]), &BTreeMap::from([(2, [0, 128, 255])])).unwrap();
        let b = shape.mesh.bounds();
        let size = b.max - b.min;
        assert!((size.x.max(size.y).max(size.z) - 2.0).abs() < 1e-3, "longest side 2: {size:?}");
        assert!(b.center().len() < 1e-3);
        assert_eq!(shape.mesh.triangles.len(), m.triangles.len());
        assert_eq!(shape.mesh.edges.len(), 12);
        let again = Shape::from_json(&shape.to_json()).unwrap();
        assert_eq!(again.mesh.positions, shape.mesh.positions);
        assert_eq!(again.mesh.tri_face, shape.mesh.tri_face);
        assert_eq!(
            (again.colour_of(Some(2)), again.colour_of(Some(1)), again.colour_of(None)),
            (Some([0, 128, 255]), Some([200, 30, 40]), Some([200, 30, 40]))
        );
        // A box 25 times larger snapshots to the same shape.
        let mut s = solidcraft_engine_app::session();
        s.execute("solid.box", &json!({"length": 1000, "width": 500, "height": 250})).unwrap();
        let big = Shape::of("Big", &s.world_state().unwrap().bodies[0].mesh(), None, &BTreeMap::new()).unwrap();
        let bb = big.mesh.bounds();
        assert!((bb.max - bb.min).dist(b.max - b.min) < 1e-3);
    }

    #[test]
    fn face_normals_are_the_planar_face_normals() {
        let shape = Shape::of("Body1", &box_mesh(), None, &BTreeMap::new()).unwrap();
        for tri in 0..shape.mesh.triangles.len() {
            let n = shape.face_normal(tri).unwrap();
            let axes = [n.x.abs(), n.y.abs(), n.z.abs()];
            assert!(axes.iter().any(|a| (a - 1.0).abs() < 1e-9), "{n:?}");
        }
    }

    /// The largest body a navigator stores, its lists full of the widest numbers, fits in a
    /// settings profile with room to spare.
    #[test]
    fn the_largest_stored_body_fits_in_a_profile() {
        let wide = |n: usize, x: i64| json!(vec![x; n]);
        let largest = json!({
            "name": "x".repeat(MAX_NAME),
            "v": wide(9 * MAX_TRIANGLES, -10_000),
            "t": wide(3 * MAX_TRIANGLES, 29_999),
            "f": wide(MAX_TRIANGLES, i64::from(NO_FACE - 1)),
            "e": wide(3 * MAX_EDGE_POINTS, -10_000),
            "en": wide(MAX_EDGES, 50_000),
            "ef": wide(2 * MAX_EDGES, i64::from(NO_FACE)),
            "c": [255, 255, 255],
            "fc": vec![json!([65_534, 255, 255, 255]); MAX_TRIANGLES],
        });
        let written = largest.to_string().len();
        assert!(written + (256 << 10) < crate::settings_profiles::MAX_PROFILE_BYTES, "{written} bytes");
    }

    /// A stored body is plain numbers, never base64 text; one an older build stored as base64
    /// (little-endian 16-bit words) reads the same.
    #[test]
    fn a_stored_body_is_plain_numbers_and_an_older_base64_one_still_reads() {
        let shape = Shape::of("Body1", &box_mesh(), None, &BTreeMap::new()).unwrap();
        let stored = shape.to_json();
        for key in ["v", "t", "f", "e", "ef"] {
            assert!(stored[key].is_array(), "{key}: {}", stored[key]);
        }
        let mut older = stored.clone();
        for (key, signed) in [("v", true), ("t", false), ("f", false), ("e", true), ("ef", false)] {
            let bytes: Vec<u8> = stored[key]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|n| if signed { (n.as_i64().unwrap() as i16).to_le_bytes() } else { (n.as_u64().unwrap() as u16).to_le_bytes() })
                .collect();
            older[key] = json!(solidcraft_engine::doc::canvas::base64_encode(&bytes));
        }
        let read = Shape::from_json(&older).unwrap();
        assert_eq!(read.mesh.triangles.len(), shape.mesh.triangles.len());
        assert_eq!(read.to_json(), stored, "read back, it stores as plain numbers again");
    }

    #[test]
    fn hostile_snapshots_never_panic() {
        let good = Shape::of("Body1", &box_mesh(), None, &BTreeMap::new()).unwrap().to_json();
        let words = |w: &[u16]| json!(w);
        let triangle = words(&[0, 0, 0, 1, 0, 0, 0, 1, 0]);
        let mut cases = vec![
            json!(null),
            json!({}),
            json!({"name": 3}),
            json!({"name": "x", "v": "", "t": "", "f": ""}),
            json!({"name": "x", "v": [0, 0, 0], "t": [0, 1, 2], "f": [0]}),
            json!({"name": "x", "v": "not base64!", "t": words(&[0, 1, 2]), "f": words(&[0])}),
            json!({"name": "x", "v": triangle, "t": words(&[0, 1, 99]), "f": ""}),
            json!({"name": "x", "v": triangle, "t": words(&[0, 1]), "f": words(&[u16::MAX])}),
            json!({"name": "x", "v": "AAA", "t": words(&[0, 1, 2]), "f": words(&[0])}),
            json!({"name": "x", "v": triangle, "t": words(&[0, 1, 2]), "f": words(&[0]), "e": triangle, "en": [u64::MAX, 2], "ef": 7}),
            json!({"name": "x", "v": triangle, "t": words(&[0, 1, 2]), "f": words(&[0]), "e": "no", "en": ["no"], "ef": words(&[NO_FACE; 5])}),
            json!({"name": "x".repeat(10_000), "v": triangle, "t": words(&[0, 1, 2]), "f": words(&[0])}),
            json!({"name": "x", "v": triangle, "t": words(&[0, 1, 2]), "f": words(&[0]), "c": [300, -1, "r"], "fc": [[0], [1, 2], "no", [u64::MAX, 1, 2, 3]]}),
            // Readable, but the packer can't write them again: a face numbered NO_FACE, one point.
            json!({"name": "x", "v": triangle, "t": words(&[0, 1, 2]), "f": words(&[NO_FACE])}),
            json!({"name": "x", "v": words(&[0, 0, 0]), "t": words(&[0, 0, 0]), "f": words(&[0])}),
        ];
        let mut huge = good.clone();
        huge["t"] = json!(words(&vec![0; 3 * MAX_TRIANGLES + 3]));
        cases.push(huge);
        for c in &cases {
            if let Some(s) = Shape::from_json(c) {
                assert!(s.name.chars().count() <= MAX_NAME);
                assert!(s.mesh.triangles.len() <= MAX_TRIANGLES);
                for t in 0..s.mesh.triangles.len() {
                    let _ = s.face_normal(t);
                }
            }
            let mut state = State::default();
            state.load(Some(c));
            // A body that loads saves again, so a profile never carries a `null` body.
            assert_eq!(state.shape.is_some(), state.stored().is_object(), "{c}");
        }
        assert!(Shape::from_json(&json!({"name": "x", "v": [0, 0, 0], "t": [0, 1, 2], "f": [0]})).is_none());
        let mut damaged = good.clone();
        damaged["t"] = json!(words(&[0, 1, 2, 0, 1, 9999]));
        assert!(Shape::from_json(&damaged).is_none(), "one triangle past the points refuses the whole snapshot");
        let flat = json!({"name": "x", "v": words(&[0, 0, 0, 30000, 0, 0, 0, 30000, 0]), "t": words(&[0, 1, 2]), "f": words(&[0])});
        assert!(Shape::from_json(&flat).is_none(), "a stored sheet is refused as a picked one is");
        let mut over = good;
        over["t"] = json!(words(&vec![0; 3 * MAX_TRIANGLES + 3]));
        assert!(Shape::from_json(&over).is_none(), "more triangles than the limit are refused");
    }

    #[test]
    fn long_sticks_and_thin_sheets_are_refused_whichever_way_they_lie() {
        let mut s = solidcraft_engine_app::session();
        let mesh = |s: &mut solidcraft_engine::Session, params: Value| {
            s.execute("solid.box", &params).unwrap();
            s.world_state().unwrap().bodies.last().unwrap().mesh()
        };
        // A 4:2:1 block is fine; a 6:1:1 stick and a 6:6:1 sheet are not.
        assert_eq!(refusal(&mesh(&mut s, json!({"length": 40, "width": 20, "height": 10}))), None);
        assert_eq!(refusal(&mesh(&mut s, json!({"length": 60, "width": 10, "height": 10, "operation": "new"}))), Some("view_gizmo.too_thin"));
        assert_eq!(refusal(&mesh(&mut s, json!({"length": 60, "width": 60, "height": 10, "operation": "new"}))), Some("view_gizmo.too_thin"));
        // The same stick turned to lie along a diagonal: its bounding box is a cube.
        let mut stick = (*mesh(&mut s, json!({"length": 60, "width": 10, "height": 10, "operation": "new"}))).clone();
        let along = Vec3::new(1.0, 1.0, 1.0).normalized().unwrap();
        let side = Vec3::new(1.0, -1.0, 0.0).normalized().unwrap();
        let up = along.cross(side);
        for p in &mut stick.positions {
            *p = along * p.x + side * p.y + up * p.z;
        }
        assert_eq!(refusal(&stick), Some("view_gizmo.too_thin"));
        assert_eq!(refusal(&Mesh::default()), Some("view_gizmo.too_detailed"));
    }

    #[test]
    fn a_body_at_the_limit_fits_in_a_settings_profile_with_room_to_spare() {
        // A sphere close to the triangle limit: as many points as a smooth body has.
        let mut s = solidcraft_engine_app::session();
        s.execute("solid.sphere", &json!({"radius": 10})).unwrap();
        let mesh = s.world_state().unwrap().bodies[0].mesh();
        let mut big = (*mesh).clone();
        while big.triangles.len() < MAX_TRIANGLES {
            let offset = u32::try_from(big.positions.len()).unwrap();
            let shift = Vec3::new(0.0, 0.0, 0.001 * big.triangles.len() as f64);
            big.positions.extend(mesh.positions.iter().map(|p| *p + shift));
            big.normals.extend(mesh.normals.iter().copied());
            big.triangles.extend(mesh.triangles.iter().map(|t| t.map(|i| i + offset)));
            big.tri_face.extend(mesh.tri_face.iter().copied());
        }
        // Exactly at the limit, however finely the sphere is meshed.
        big.triangles.truncate(MAX_TRIANGLES);
        big.tri_face.truncate(MAX_TRIANGLES);
        assert!(fits(&big), "{} triangles", big.triangles.len());
        let shape = Shape::of("Sphere", &big, Some([1, 2, 3]), &BTreeMap::new()).expect("a body under the limit snapshots");
        let bytes = shape.to_json().to_string().len();
        assert!(bytes < 400 * 1024, "{bytes} bytes for {} triangles", big.triangles.len());
    }

    #[test]
    fn a_right_click_anywhere_on_the_navigator_offers_axes_and_custom() {
        use crate::context_menu::{Target, items};
        let mut h = crate::scenario::Harness::new();
        h.app.run("solid.box", json!({"length": 40, "width": 20, "height": 10})).unwrap();
        h.frames(2);
        let design = h.app.session.doc.to_json();
        for (from, pick, to) in [("axes", "Axes", NavigatorStyle::Axes)] {
            h.call("ui.prefs", json!({"navigator_style": from}));
            h.frames(2);
            let outer = crate::scenario::rect_of("axis_view:outer").expect("the navigator is shown");
            // The middle, a corner of its box, and its Home button.
            let mut spots = vec![outer.center(), outer.left_bottom() + egui::vec2(3.0, -3.0)];
            spots.extend(crate::scenario::handle_at("navigator:control:home"));
            for at in spots {
                crate::context_menu::close(&mut h.app);
                h.call("ui.click", json!({"x": at.x, "y": at.y, "button": "right"}));
                assert_eq!(h.app.menu.target, Target::ViewGizmo, "{from} at {at:?}: the navigator's own menu");
                assert!(h.app.viewport.context_menu.is_some());
            }
            let rows = items(&h.app, &Target::ViewGizmo);
            let labels: Vec<_> = rows.iter().map(|r| r.label.as_str()).collect();
            // Test change: Set as (#6455) and its separator now open the navigator's menu.
            assert_eq!(
                labels,
                ["Set as", "", "Axes", "Custom", "", "Set Current View as Home", "Reset Home View"],
                "Set as, the two types, then Home"
            );
            let current: Vec<_> = rows.iter().filter(|i| i.shortcut == "current").collect();
            assert_eq!(current.len(), 1);
            assert_eq!(current[0].params.as_ref().map(|p| p["style"].clone()), Some(json!(from)));
            assert_eq!(h.call("ui.menuPick", json!({"item": pick}))["ok"], true, "{pick}");
            assert_eq!(h.app.preferences.navigator_style, to, "Axes applies at once");
            assert!(h.app.dialog.is_none());
        }
        assert_eq!(h.app.session.doc.to_json(), design);
        assert!(!h.app.session.has_selection(), "a right-click on the navigator selects nothing");
    }

    /// The navigator's menu sets the camera as it is now as the design's Home view, and Home goes
    /// there instead of framing the model from the iso view, until Reset Home View (#19972).
    #[test]
    fn the_navigator_menu_sets_and_resets_the_home_view() {
        let mut h = crate::scenario::Harness::new();
        h.app.preferences.look_at_anim = false;
        h.app.run("solid.box", json!({"length": 40, "width": 20, "height": 10})).unwrap();
        h.frames(2);
        let menu = |h: &mut crate::scenario::Harness| {
            crate::context_menu::close(&mut h.app);
            let c = crate::scenario::rect_of("axis_view:outer").expect("the navigator is shown").center();
            h.call("ui.click", json!({"x": c.x, "y": c.y, "button": "right"}));
        };
        let home = |h: &mut crate::scenario::Harness| {
            h.app.run("view.home", json!({})).unwrap();
            h.frames(30);
            h.app.cam
        };
        let framed = home(&mut h);
        menu(&mut h);
        let reset = crate::context_menu::items(&h.app, &crate::context_menu::Target::ViewGizmo);
        assert!(reset.iter().any(|i| i.label == "Reset Home View" && !i.enabled), "nothing to reset yet");

        h.app.cam.yaw = 1.1;
        h.app.cam.pitch = -0.4;
        h.app.cam.distance = 333.0;
        let chosen = h.app.cam;
        menu(&mut h);
        assert_eq!(h.call("ui.menuPick", json!({"item": "Set Current View as Home"}))["ok"], true);
        assert!(h.app.session.doc.home_view.is_some(), "kept with the design");
        h.app.cam.yaw = -2.0;
        let back = home(&mut h);
        assert_eq!((back.yaw, back.pitch, back.distance), (chosen.yaw, chosen.pitch, chosen.distance), "Home goes to the chosen view, not fitted");
        h.app.cam.yaw = -2.0;
        h.call("ui.view", json!({"view": "home"}));
        assert_eq!(
            (h.app.cam.yaw, h.app.cam.pitch, h.app.cam.distance),
            (chosen.yaw, chosen.pitch, chosen.distance),
            "the control channel's Home too"
        );

        menu(&mut h);
        assert_eq!(h.call("ui.menuPick", json!({"item": "Reset Home View"}))["ok"], true);
        assert!(h.app.session.doc.home_view.is_none());
        let again = home(&mut h);
        assert_eq!((again.yaw, again.pitch, again.distance), (framed.yaw, framed.pitch, framed.distance), "the iso view framing the model again");
    }

    #[test]
    fn custom_opens_a_panel_whose_ok_sets_the_navigator_and_cancel_leaves_it() {
        let mut h = crate::scenario::Harness::new();
        h.app.preferences.look_at_anim = false;
        h.app.run("solid.box", json!({"length": 40, "width": 20, "height": 10})).unwrap();
        h.frames(2);
        let body = h.app.session.world_state().unwrap().bodies[0].name.clone();
        let open = |h: &mut crate::scenario::Harness| {
            let before = h.app.preferences.navigator_style;
            let c = crate::scenario::rect_of("axis_view:outer").unwrap().center();
            h.call("ui.click", json!({"x": c.x, "y": c.y, "button": "right"}));
            assert_eq!(h.call("ui.menuPick", json!({"item": "Custom"}))["ok"], true);
            h.frames(2);
            assert!(matches!(h.app.dialog.as_ref().map(|d| &d.kind), Some(Kind::ViewNavigator(_))), "the Custom View Navigator panel");
            assert_eq!(h.app.preferences.navigator_style, before, "nothing changes before OK");
        };
        // Pick the body as a click in the view would, turn Home off (it starts on) and pick Themed
        // (it starts Modeled).
        let fill = |h: &mut crate::scenario::Harness| {
            let d = h.app.dialog.as_mut().unwrap();
            d.inputs[0].items = vec![Sel::Body { name: body.clone() }];
            if let Kind::ViewNavigator(form) = &mut d.kind {
                assert!(form.home && form.arrows, "Home and the arrows start on");
                assert_eq!(form.texture, NavigatorTexture::Modeled, "the panel starts Modeled");
                form.home = false;
                form.texture = NavigatorTexture::Themed;
            }
            h.frames(2);
        };
        open(&mut h);
        fill(&mut h);
        assert!(crate::scenario::count_of("body_gizmo:faces").is_some_and(|n| n >= 3.0), "the navigator previews the picked body");
        assert!(crate::scenario::handle_at("navigator:control:home").is_none(), "and the panel's Home, off");
        assert!(crate::scenario::handle_at("navigator:control:left").is_some(), "with its arrows");
        h.step(&json!({"click": {"handle": "dialog:cancel"}})).unwrap();
        h.frames(2);
        assert!(h.app.dialog.is_none());
        assert_eq!(h.app.preferences.navigator_style, NavigatorStyle::Axes, "Cancel keeps the axes");
        assert!(h.app.view_gizmo.shape.is_none() && h.app.preferences.navigator_home, "Cancel keeps Home on");

        let undo = h.app.session.undo.len();
        open(&mut h);
        fill(&mut h);
        h.step(&json!({"click": {"handle": "dialog:ok"}})).unwrap();
        h.frames(2);
        assert!(h.app.dialog.is_none());
        assert_eq!(h.app.preferences.navigator_style, NavigatorStyle::Custom);
        assert_eq!(h.app.view_gizmo.shape.as_ref().map(|s| s.name.as_str()), Some(body.as_str()));
        assert!(!h.app.preferences.navigator_home && h.app.preferences.navigator_arrows);
        assert_eq!(h.app.preferences.navigator_texture, NavigatorTexture::Themed);
        assert_eq!(h.app.session.undo.len(), undo, "the navigator is never part of the design");

        // Opened again, the panel starts from the navigator as it is.
        open(&mut h);
        let d = h.app.dialog.as_ref().unwrap();
        assert_eq!(d.inputs[0].items, vec![Sel::Body { name: body.clone() }]);
        assert!(matches!(&d.kind, Kind::ViewNavigator(f) if !f.home && f.texture == NavigatorTexture::Themed));
    }

    #[test]
    fn the_body_is_kept_with_the_preferences_and_unreadable_ones_are_dropped() {
        let mut h = crate::scenario::Harness::new();
        h.app.run("solid.box", json!({"length": 40, "width": 20, "height": 10})).unwrap();
        let name = h.app.session.world_state().unwrap().bodies[0].name.clone();
        let reply = h.app.run("view.navigator", json!({"body": name})).unwrap();
        assert_eq!(reply["body"], json!(name), "{reply}");
        assert!(h.app.dialog.is_none(), "a programmatic call never opens the panel");
        let mut other = crate::scenario::Harness::new();
        other.app.load_prefs(&h.app.prefs());
        let kept = other.app.view_gizmo.shape.as_ref().expect("the body survives a restart");
        assert_eq!(kept.name, name);
        assert_eq!(kept.mesh.triangles.len(), h.app.view_gizmo.shape.as_ref().unwrap().mesh.triangles.len());
        let preselected = |app: &SolveApp| start(app, "view.navigator").map(|(_, inputs)| picked(&inputs).map(str::to_owned));
        assert_eq!(preselected(&h.app), Some(Some(name.clone())), "the panel picks the kept body in its own design");
        other.app.run("solid.box", json!({"length": 30, "width": 30, "height": 10})).unwrap();
        assert_eq!(other.app.session.world_state().unwrap().bodies[0].name, name);
        assert_eq!(preselected(&other.app), Some(None), "another design's body of the same name is not the kept one");
        assert!(h.app.run("view.navigator", json!({"body": "No such body"})).is_err());
        assert!(h.app.run("view.navigator", json!({"body": 3})).is_err());
        h.app.run("solid.box", json!({"length": 60, "width": 10, "height": 10, "operation": "new"})).unwrap();
        let stick = h.app.session.world_state().unwrap().bodies.last().unwrap().name.clone();
        assert!(h.app.run("view.navigator", json!({"body": stick})).is_err(), "a stick is refused");
        assert_eq!(h.app.view_gizmo.shape.as_ref().map(|s| s.name.clone()), Some(name), "a refused body changes nothing");
        assert_eq!(h.app.run("view.navigator", json!({"body": null})).unwrap()["body"], Value::Null);
        other.app.load_prefs(&json!({"view_gizmo": {"name": "x", "v": "broken"}}).to_string());
        assert!(other.app.view_gizmo.shape.is_none());
    }
}
