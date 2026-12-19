//! The navigator snapshot: a body kept as the Custom view navigator draws it, and the view
//! navigators a package carries (`navigators@0.1`, RFC 0017 Amendment 1).
//!
//! The body is a snapshot of its display mesh, centred and scaled so its longest side is 2 and
//! packed as 16-bit whole numbers of 1/10000 ([`Shape`]): every body is the same size in the
//! navigator, and the stored form stays small. Faces and edges keep their identities, so the
//! navigator can light one face and outline it. Preferences, settings profiles, navigator files
//! and the app read and write it through the one reader here, so a body is held to the same
//! limits wherever it comes from: this module never draws and never decides a model.
//!
//! A package's navigator is read by [`load`]: a `.json` navigator file, or a `.sc` design whose
//! named body is snapshotted exactly as the Custom navigator's picker does ([`snapshot_of`]).
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use cad_values::Vec3;
use craft_plugin::navigator::{self as declared, NavigatorDecl, Source, Texture, View};
use serde_json::{Value, json};

use crate::Session;
use crate::geom::{Mesh, MeshGeom};

/// Bodies with more triangles cannot be the gizmo: the snapshot of one at the limit stays well
/// inside a settings profile (about 300 KiB of its 1 MiB), and the gizmo redraws every triangle
/// while the view turns.
pub const MAX_TRIANGLES: usize = 10_000;
/// Caps on what a stored snapshot may hold (the preferences file is input like any other).
pub const MAX_EDGES: usize = 10_000;
pub const MAX_EDGE_POINTS: usize = 50_000;
/// The most a body's widest way across may be to its thinnest: a long stick or a thin sheet is
/// a line from some sides, too thin to see or click.
pub const MAX_ASPECT: f64 = 5.0;
/// Slack on [`MAX_ASPECT`] for the packing's rounding (at most about 2e-4 of a width), so a body
/// at the limit is still at it once stored and read back.
pub const ASPECT_SLACK: f64 = 1e-3;
/// A face number that names no face, in a packed snapshot.
pub const NO_FACE: u16 = u16::MAX;
pub const MAX_NAME: usize = 256;
/// Stored units per half longest side.
pub const UNIT: f64 = cad_geom::navigator::UNIT;

/// A body's shape as the gizmo draws it.
#[derive(Clone, Debug)]
pub struct Shape {
    /// The body it was taken from (for the window and automation).
    pub name: String,
    /// Different for every snapshot read or taken (what the gizmo's drawing is cached by).
    pub id: u64,
    /// Centred, longest side 2; one vertex per triangle corner, normals smooth within a face.
    pub mesh: Arc<Mesh>,
    /// The body's colour (appearance, material or imported); `None`: the theme's body colour.
    pub colour: Option<[u8; 3]>,
    /// Faces with colours of their own (B-rep face index → colour).
    pub face_colours: BTreeMap<u32, [u8; 3]>,
}

impl Shape {
    /// The snapshot of `mesh` with its colours (`None` when it is empty, flat to a point, or
    /// too large).
    pub fn of(name: &str, mesh: &Mesh, colour: Option<[u8; 3]>, face_colours: &BTreeMap<u32, [u8; 3]>) -> Option<Shape> {
        if !fits(mesh) {
            return None;
        }
        Shape::from_json(&snapshot(name, mesh, colour, face_colours)?)
    }

    /// The snapshot of a body of the session's design, in the colours the viewport draws it.
    pub fn of_body(session: &crate::Session, name: &str) -> Option<Shape> {
        let st = session.world_state().ok()?;
        let b = st.body(name)?;
        let to8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
        let colour = session.doc.body_color(b).map(|c| c.map(to8));
        let faces =
            session.doc.face_colors(b).into_iter().filter_map(|(f, look)| Some((u32::try_from(f).ok()?, look.color))).take(MAX_TRIANGLES).collect();
        Shape::of(name, &b.mesh(), colour, &faces)
    }

    /// The stored form, as [`Shape::from_json`] reads it.
    pub fn to_json(&self) -> Value {
        snapshot(&self.name, &self.mesh, self.colour, &self.face_colours).unwrap_or(Value::Null)
    }

    /// The colour of face `face` (`None`: the theme's body colour).
    pub fn colour_of(&self, face: Option<u32>) -> Option<[u8; 3]> {
        face.and_then(|f| self.face_colours.get(&f).copied()).or(self.colour)
    }

    /// Read a stored snapshot ([`snapshot`] packs it); `None` for anything malformed or over the
    /// caps.
    pub fn from_json(v: &Value) -> Option<Shape> {
        Shape::read(v).ok()
    }

    /// [`Shape::from_json`], with the reason a snapshot is refused.
    pub fn read(v: &Value) -> Result<Shape, &'static str> {
        let name: String = v.get("name").and_then(Value::as_str).ok_or("the snapshot has no name")?.chars().take(MAX_NAME).collect();
        let lists = "its points, triangles or faces are missing, damaged or too many (at most 10,000 triangles)";
        let points: Vec<i16> = numbers(v, "v", 9 * MAX_TRIANGLES).ok_or(lists)?;
        let words = |key: &str, cap: usize| -> Option<Vec<u16>> { numbers(v, key, cap) };
        let tris = words("t", 3 * MAX_TRIANGLES).ok_or(lists)?;
        let faces = words("f", MAX_TRIANGLES).ok_or(lists)?;
        let point = cad_geom::navigator::unpack_point;
        let points = points.as_chunks::<3>().0;
        let mut corners: Vec<([Vec3; 3], u32)> = Vec::new();
        for (t, face) in tris.as_chunks::<3>().0.iter().zip(faces.iter().chain(std::iter::repeat(&0))) {
            let at = |i: u16| points.get(usize::from(i)).map(point);
            // A corner past the points is a damaged snapshot: refuse it rather than draw part of it.
            let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) else {
                return Err("a triangle names a point the snapshot does not have");
            };
            corners.push(([a, b, c], u32::from(*face)));
        }
        if corners.is_empty() {
            return Err("the snapshot has no triangles");
        }
        let mut mesh = cad_geom::navigator::shaded_mesh(&corners);
        // Edges are optional: a snapshot without readable ones is drawn without its lines.
        let edge_points: Vec<i16> = numbers(v, "e", MAX_EDGE_POINTS * 3).unwrap_or_default();
        let mut edge_points = edge_points.as_chunks::<3>().0.iter().map(point);
        let edge_faces = words("ef", 2 * MAX_EDGES).unwrap_or_default();
        let lengths = v.get("en").and_then(Value::as_array).map(|a| a.iter().take(MAX_EDGES).collect::<Vec<_>>()).unwrap_or_default();
        for (i, n) in lengths.into_iter().enumerate() {
            let Some(n) = n.as_u64().and_then(|n| usize::try_from(n).ok()) else { break };
            let line: Vec<Vec3> = edge_points.by_ref().take(n).collect();
            if line.len() < n {
                break;
            }
            let faces = [2 * i, 2 * i + 1].into_iter().filter_map(|j| edge_faces.get(j).filter(|f| **f != NO_FACE).map(|f| u32::from(*f))).collect();
            mesh.edges.push(line);
            mesh.edge_faces.push(faces);
        }
        let colour = v.get("c").and_then(rgb);
        let face_colours = v
            .get("fc")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .take(MAX_TRIANGLES)
                    .filter_map(|e| {
                        let e = e.as_array()?;
                        let face = u32::try_from(e.first()?.as_u64()?).ok()?;
                        Some((face, rgb(&Value::from(e.get(1..)?.to_vec()))?))
                    })
                    .collect()
            })
            .unwrap_or_default();
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let shape = Shape { name, id, mesh: Arc::new(mesh), colour, face_colours };
        // A stored body meets the limits a picked one does (a hand-edited file or an imported
        // profile could hold a stick), and is kept only if it saves again: a face number or
        // bounds the packer refuses would be drawn now and dropped at the next save.
        if let Some(id) = refusal(&shape.mesh) {
            return Err(refusal_text(id));
        }
        if !shape.to_json().is_object() {
            return Err("the snapshot cannot be stored again (a face number or size the packing refuses)");
        }
        Ok(shape)
    }

    /// The direction to look from to see the face of triangle `tri` straight on: a planar
    /// face's normal, or a curved face's at that triangle.
    pub fn face_normal(&self, tri: usize) -> Option<Vec3> {
        cad_geom::navigator::face_normal(&self.mesh, tri)
    }
}

/// A mesh the gizmo can draw: some triangles, not too many, and not too long and thin.
pub fn fits(mesh: &Mesh) -> bool {
    refusal(mesh).is_none()
}

/// Why a body can't be the gizmo, as a message id (`None`: it can).
pub fn refusal(mesh: &Mesh) -> Option<&'static str> {
    if !(1..=MAX_TRIANGLES).contains(&cad_geom::navigator::triangle_count(mesh)) {
        return Some("view_gizmo.too_detailed");
    }
    let (thinnest, widest) = cad_geom::navigator::widths(&mesh.positions);
    (!(widest > 0.0 && thinnest * MAX_ASPECT * (1.0 + ASPECT_SLACK) >= widest)).then_some("view_gizmo.too_thin")
}

fn rgb(c: &Value) -> Option<[u8; 3]> {
    let a = c.as_array()?;
    let ch = |i: usize| a.get(i).and_then(Value::as_u64).and_then(|x| u8::try_from(x).ok());
    Some([ch(0)?, ch(1)?, ch(2)?])
}

/// The 16-bit numbers of a stored list, at most `cap` of them (`None`: missing, not numbers of
/// that kind, or over the cap). A list is plain numbers; one an older build stored as base64 text
/// (little-endian words) still reads.
fn numbers<T: TryFrom<i64> + Word>(v: &Value, key: &str, cap: usize) -> Option<Vec<T>> {
    match v.get(key)? {
        Value::Array(list) if list.len() <= cap => list.iter().map(|n| T::try_from(n.as_i64()?).ok()).collect(),
        Value::String(text) if text.len() <= (cap * 2).div_ceil(3) * 4 => {
            let bytes = crate::doc::canvas::base64_decode(text)?;
            Some(bytes.as_chunks::<2>().0.iter().map(|b| T::from_le(*b)).collect())
        }
        _ => None,
    }
}

/// A 16-bit word as an older build stored it, little-endian.
trait Word {
    fn from_le(bytes: [u8; 2]) -> Self;
}
impl Word for i16 {
    fn from_le(bytes: [u8; 2]) -> Self {
        i16::from_le_bytes(bytes)
    }
}
impl Word for u16 {
    fn from_le(bytes: [u8; 2]) -> Self {
        u16::from_le_bytes(bytes)
    }
}

/// The stored form of `mesh`, centred and scaled to longest side 2, in whole 1/10000s. Each
/// list is plain 16-bit numbers: `v` the points (x, y, z), `t` three point indices per triangle, `f` each triangle's B-rep
/// face, `e` the points of every edge one after another with `en` the count of each, and `ef`
/// the two faces each edge bounds ([`NO_FACE`]: none). `None` when the mesh is empty or flat to
/// a point, or has a face number too large to store.
fn snapshot(name: &str, mesh: &Mesh, colour: Option<[u8; 3]>, faces: &BTreeMap<u32, [u8; 3]>) -> Option<Value> {
    let b = mesh.bounds();
    let cad_geom::navigator::Packed { v, t, f, e, en, ef } =
        cad_geom::navigator::pack(mesh, b.min, b.max, b.is_empty(), MAX_TRIANGLES, MAX_EDGES, MAX_EDGE_POINTS, NO_FACE)?;
    let fc: Vec<Value> = faces.iter().map(|(f, c)| json!([f, c[0], c[1], c[2]])).collect();
    Some(json!({
        "name": name,
        "v": v,
        "t": t,
        "f": f,
        "e": e,
        "en": en,
        "ef": ef,
        "c": colour,
        "fc": fc,
    }))
}

/// The text for a refusal id of [`refusal`] or [`snapshot_of`].
pub fn refusal_text(id: &str) -> &'static str {
    match id {
        "view_gizmo.too_detailed" => "has no triangles, or more than 10,000",
        "view_gizmo.too_thin" => "is too thin: its thinnest width is under a fifth of its widest",
        "view_gizmo.no_such_body" => "names a body the design does not have",
        _ => "cannot be a navigator",
    }
}

/// The snapshot of body `name`, or why it can't be the navigator (a message id).
pub fn snapshot_of(session: &Session, name: &str) -> Result<Shape, &'static str> {
    let st = session.world_state().map_err(|_| "view_gizmo.no_such_body")?;
    let body = st.body(name).ok_or("view_gizmo.no_such_body")?;
    if let Some(reason) = refusal(&body.mesh()) {
        return Err(reason);
    }
    Shape::of_body(session, name).ok_or("view_gizmo.too_detailed")
}

/// A package's navigator, read: what the picker lists and the view draws.
#[derive(Clone, Debug)]
pub struct Loaded {
    /// What the navigator list shows: the file's `name`, or a `.sc` source's body name.
    pub name: String,
    /// The snapshot drawn in place of the signed axes.
    pub shape: Shape,
    /// How it is coloured when chosen (`None`: the default, modeled).
    pub texture: Option<Texture>,
    /// A face and where a click on it looks (a face not listed looks straight at itself).
    pub views: BTreeMap<u32, View>,
    /// Named points in the body's own coordinates; kept and listed only.
    pub anchors: BTreeMap<String, [f64; 3]>,
}

/// Reads the navigator `decl` names. `read` gives a file of the package by name, refusing one over
/// the byte limit it is given. The reason a navigator is refused is a sentence for the package's
/// log and `plugin check`; nothing in a design runs and nothing is written back.
pub fn load(decl: &NavigatorDecl, read: &dyn Fn(&str, usize) -> Result<Vec<u8>, String>) -> Result<Loaded, String> {
    let source = &decl.source;
    let loaded = match declared::source_kind(source) {
        Some(Source::Json) => {
            let bytes = read(source, declared::MAX_JSON_BYTES).map_err(|e| format!("{source}: {e}"))?;
            let file = declared::parse_file(&bytes).map_err(|e| format!("{source}: {e}"))?;
            let shape = Shape::read(&file.body).map_err(|e| format!("{source}: {e}"))?;
            Loaded { name: file.name, shape, texture: file.texture, views: file.views, anchors: file.anchors }
        }
        Some(Source::Design) => {
            let bytes = read(source, declared::MAX_SC_BYTES).map_err(|e| format!("{source}: {e}"))?;
            let doc = solidcraft_io::read_design(&bytes).map_err(|e| format!("{source}: cannot be read as a design: {e}"))?;
            let session = Session::opened(doc, None);
            let body = decl.body.as_deref().ok_or_else(|| format!("{source}: no body is named"))?;
            let shape = snapshot_of(&session, body).map_err(|id| format!("{source}: body `{body}` {}", refusal_text(id)))?;
            let views = declared::check_views(&decl.views).map_err(|e| format!("{source}: {e}"))?;
            Loaded { name: shape.name.clone(), shape, texture: decl.texture, views, anchors: decl.anchors.clone() }
        }
        None => return Err(format!("{source}: not a .json navigator file or a .sc design")),
    };
    // A view names a face the snapshot has.
    let faces: BTreeSet<u32> = loaded.shape.mesh.tri_face.iter().copied().collect();
    if let Some(face) = loaded.views.keys().find(|face| !faces.contains(face)) {
        return Err(format!("{source}: `views` names face {face}, which the snapshot does not have"));
    }
    Ok(loaded)
}

/// Every navigator a package declares, read from its files: each with its id, read or refused
/// with the reason. They are independent: one refused leaves the rest offered.
pub fn load_all(navigators: &[NavigatorDecl], read: &dyn Fn(&str, usize) -> Result<Vec<u8>, String>) -> Vec<(String, Result<Loaded, String>)> {
    navigators.iter().map(|decl| (decl.id.clone(), load(decl, read))).collect()
}

/// The `.json` navigator file for `shape`, as `view.navigator_export` writes it: the snapshot
/// the Custom navigator stores, under `name`, with `texture` when one is asked for.
pub fn file_bytes(name: &str, shape: &Shape, texture: Option<Texture>) -> Result<Vec<u8>, String> {
    declared::check_name(name)?;
    let body = shape.to_json();
    if !body.is_object() {
        return Err("the body cannot be stored as a navigator".into());
    }
    let mut file = json!({"format": declared::FORMAT, "name": name, "body": body});
    if let (Some(texture), Some(object)) = (texture, file.as_object_mut()) {
        object.insert("texture".into(), json!(texture));
    }
    let bytes = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    if bytes.len() > declared::MAX_JSON_BYTES {
        return Err("the navigator file would be larger than 1 MiB".into());
    }
    Ok(bytes)
}

/// The file `name` of a package's `files`, within `max` bytes (the `read` of [`load`]).
pub fn read_from_files(files: &[solidcraft_io::safe_zip::File]) -> impl Fn(&str, usize) -> Result<Vec<u8>, String> + '_ {
    move |name, max| {
        let file = files.iter().find(|file| file.path == name).ok_or_else(|| "the package has no such file".to_string())?;
        if file.bytes.len() > max {
            return Err(format!("is larger than {} MiB", max >> 20));
        }
        Ok(file.bytes.clone())
    }
}

/// The navigators of a package that are refused, each as its id and the reason: what `plugin
/// check` reports.
pub fn problems(navigators: &[NavigatorDecl], files: &[solidcraft_io::safe_zip::File]) -> Vec<(String, String)> {
    let read = read_from_files(files);
    load_all(navigators, &read).into_iter().filter_map(|(id, result)| result.err().map(|reason| (id, reason))).collect()
}

#[cfg(test)]
mod tests;
