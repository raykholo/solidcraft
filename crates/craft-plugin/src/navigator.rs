//! Capability `navigators@0.1`: a package adds view navigators to SolidCraft's navigator picker
//! (RFC 0017, Amendment 1). A navigator is a body drawn in place of the signed axes: the snapshot
//! the Custom navigator keeps, in a `solidcraft-navigator/1` file, or a design (`.sc`) the host
//! reads for one of its bodies. The package is data only: it runs no code and asks for nothing.
//!
//! ```json
//! "capabilities": ["navigators@0.1"],
//! "navigators": [{"id": "cat-tree", "source": "cat-tree.sc", "body": "Cat tree", "offer": true}]
//! ```
//!
//! This module holds what needs no geometry: the manifest entries, their limits, and the
//! navigator file's outer layer. The host reads the snapshot inside (`body`) with the Custom
//! navigator's own reader.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Result, invalid, plain, valid_id};

/// The most navigators one package declares.
pub const MAX_NAVIGATORS: usize = 8;
/// The largest `.json` navigator file, in bytes.
pub const MAX_JSON_BYTES: usize = 1 << 20;
/// The largest `.sc` design a navigator reads, in bytes.
pub const MAX_SC_BYTES: usize = 16 << 20;
/// The longest navigator name, in characters.
pub const MAX_NAME_CHARS: usize = 80;
/// The most anchors a navigator names.
pub const MAX_ANCHORS: usize = 16;
/// The longest anchor name, in characters.
pub const MAX_ANCHOR_CHARS: usize = 32;
/// The navigator file format.
pub const FORMAT: &str = "solidcraft-navigator/1";

/// How a navigator is coloured when it is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Texture {
    /// The theme's navigator colours.
    Themed,
    /// The body's own colours (the default for a shared navigator).
    Modeled,
}

/// What a click on one face looks along, in the body's own axes.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// The side the view is taken from: the camera goes to this side of the body, as it goes to
    /// the outside of a face that looks straight at itself. A finite, nonzero vector.
    pub look: [f64; 3],
    /// Which way is up on screen. Optional; not along `look`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<[f64; 3]>,
}

/// One navigator in a package's manifest (`"navigators": [...]`).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NavigatorDecl {
    /// Unique within the package; the preference names it `plugin:<package-id>/<id>`.
    pub id: String,
    /// A file name in the package's folder: a `.json` navigator file, or a `.sc` design.
    pub source: String,
    /// With a `.sc` source: the name of the body in the design to draw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// With a `.sc` source: a face (by its number in the snapshot) and where a click on it looks.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub views: BTreeMap<String, View>,
    /// With a `.sc` source: named points in the body's own coordinates. Kept and listed only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub anchors: BTreeMap<String, [f64; 3]>,
    /// With a `.sc` source: how it is coloured when chosen. Default: `modeled`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<Texture>,
    /// `true` on at most one navigator: offer it when the package is first turned on.
    #[serde(default, skip_serializing_if = "is_false")]
    pub offer: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// A navigator file (`solidcraft-navigator/1`), read as far as this crate can: the snapshot in
/// `body` is the host's to read.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub name: String,
    pub body: Value,
    pub texture: Option<Texture>,
    pub views: BTreeMap<u32, View>,
    pub anchors: BTreeMap<String, [f64; 3]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    format: String,
    name: String,
    body: Value,
    #[serde(default)]
    texture: Option<Texture>,
    #[serde(default)]
    views: BTreeMap<String, View>,
    #[serde(default)]
    anchors: BTreeMap<String, [f64; 3]>,
}

/// Checks a manifest's `navigators` list: at most [`MAX_NAVIGATORS`], distinct ids, plain file
/// names, a body with a `.sc` source, views and anchors within their rules, at most one `offer`.
pub fn validate(navigators: &[NavigatorDecl]) -> Result<()> {
    if navigators.len() > MAX_NAVIGATORS {
        return Err(invalid("navigators", format!("at most {MAX_NAVIGATORS} navigators")));
    }
    let mut ids = BTreeSet::new();
    for navigator in navigators {
        if !valid_id(&navigator.id) || !ids.insert(&navigator.id) {
            return Err(invalid("navigators", "each navigator needs a distinct lowercase id"));
        }
        let field = format!("navigators.{}", navigator.id);
        let Some(kind) = source_kind(&navigator.source) else {
            return Err(invalid(format!("{field}.source"), "must be one lowercase .json or .sc file name in the package's folder"));
        };
        match kind {
            Source::Json => {
                if navigator.body.is_some() || !navigator.views.is_empty() || !navigator.anchors.is_empty() || navigator.texture.is_some() {
                    return Err(invalid(&field, "body, views, anchors and texture go in the .json file itself, not in the manifest"));
                }
            }
            Source::Design => {
                if !navigator.body.as_deref().is_some_and(|body| plain(body, 256)) {
                    return Err(invalid(format!("{field}.body"), "a .sc source needs the name of the body to draw"));
                }
                check_views(&navigator.views).map_err(|reason| invalid(format!("{field}.views"), reason))?;
                check_anchors(&navigator.anchors).map_err(|reason| invalid(format!("{field}.anchors"), reason))?;
            }
        }
    }
    if navigators.iter().filter(|navigator| navigator.offer).count() > 1 {
        return Err(invalid("navigators", "at most one navigator may set \"offer\""));
    }
    Ok(())
}

/// What a navigator's `source` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A `.json` navigator file.
    Json,
    /// A `.sc` design and the body in it.
    Design,
}

/// The kind of a plain, lowercase, folder-less source name (`None`: not one).
pub fn source_kind(name: &str) -> Option<Source> {
    let (stem, extension) = name.rsplit_once('.')?;
    let kind = match extension {
        "json" => Source::Json,
        "sc" => Source::Design,
        _ => return None,
    };
    ((1..=64).contains(&stem.len())
        && stem.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
        && !stem.starts_with(['-', '_']))
    .then_some(kind)
}

/// Reads and checks one navigator file's outer layer: its size, the format, a name of at most
/// [`MAX_NAME_CHARS`] characters on one line, the texture, the `views` and the `anchors`. The
/// reason is a sentence for the package log and `plugin check`.
pub fn parse_file(bytes: &[u8]) -> std::result::Result<File, String> {
    if bytes.len() > MAX_JSON_BYTES {
        return Err("the navigator file is larger than 1 MiB".into());
    }
    let raw: RawFile = serde_json::from_slice(bytes).map_err(|error| format!("not a navigator file: {error}"))?;
    if raw.format != FORMAT {
        return Err(format!("not a navigator file: `format` must be \"{FORMAT}\""));
    }
    check_name(&raw.name)?;
    let views = check_views(&raw.views)?;
    check_anchors(&raw.anchors)?;
    Ok(File { name: raw.name, body: raw.body, texture: raw.texture, views, anchors: raw.anchors })
}

/// A navigator's name: 1 to [`MAX_NAME_CHARS`] characters on one line.
pub fn check_name(name: &str) -> std::result::Result<(), String> {
    if !plain(name, MAX_NAME_CHARS) {
        return Err(format!("`name` must be 1 to {MAX_NAME_CHARS} characters on one line"));
    }
    Ok(())
}

/// The faces of a `views` table by number, each look finite and nonzero and each `up` finite,
/// nonzero and not along its look.
pub fn check_views(views: &BTreeMap<String, View>) -> std::result::Result<BTreeMap<u32, View>, String> {
    let mut checked = BTreeMap::new();
    for (face, view) in views {
        let number: u32 = face.parse().map_err(|_| format!("`{face}` is not a face number"))?;
        if face != &number.to_string() {
            return Err(format!("`{face}` is not a plain face number"));
        }
        let look = direction(view.look).ok_or_else(|| format!("face {face}: `look` must be a finite, nonzero direction"))?;
        if let Some(up) = view.up {
            let up = direction(up).ok_or_else(|| format!("face {face}: `up` must be a finite, nonzero direction"))?;
            let along = up[0] * look[0] + up[1] * look[1] + up[2] * look[2];
            if along.abs() > 1.0 - 1e-9 {
                return Err(format!("face {face}: `up` must not be along `look`"));
            }
        }
        checked.insert(number, *view);
    }
    Ok(checked)
}

/// The unit vector along `v` (`None`: not finite, or no length).
fn direction(v: [f64; 3]) -> Option<[f64; 3]> {
    if !v.iter().all(|c| c.is_finite()) {
        return None;
    }
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (length.is_finite() && length > 1e-12).then(|| [v[0] / length, v[1] / length, v[2] / length])
}

/// At most [`MAX_ANCHORS`] anchors, named 1 to [`MAX_ANCHOR_CHARS`] lowercase letters, digits, `-`
/// and `_`, each at a finite point.
pub fn check_anchors(anchors: &BTreeMap<String, [f64; 3]>) -> std::result::Result<(), String> {
    if anchors.len() > MAX_ANCHORS {
        return Err(format!("at most {MAX_ANCHORS} anchors"));
    }
    for (name, point) in anchors {
        let fine = (1..=MAX_ANCHOR_CHARS).contains(&name.chars().count())
            && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'));
        if !fine {
            return Err(format!("anchor `{name}`: a name is 1 to {MAX_ANCHOR_CHARS} lowercase letters, digits, `-` and `_`"));
        }
        if !point.iter().all(|c| c.is_finite()) {
            return Err(format!("anchor `{name}`: the point must be finite"));
        }
    }
    Ok(())
}

/// The preference's name for a package's navigator: `plugin:<package-id>/<id>`.
pub fn key(package: &str, id: &str) -> String {
    format!("plugin:{package}/{id}")
}

/// A preference's package and navigator ids (`None`: not a well-formed `plugin:<id>/<id>`).
pub fn split_key(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("plugin:")?;
    let (package, id) = rest.split_once('/')?;
    (valid_id(package) && valid_id(id)).then_some((package, id))
}
