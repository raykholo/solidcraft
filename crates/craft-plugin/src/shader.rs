//! Capability `shaders@0.2` (and 0.1, backgrounds only): a plugin writes one WGSL function,
//! `background`, `tint`, `panel` or `screen`; the host checks it and adds the entry points, uniforms, samplers,
//! textures, settings and a loop cap.
//!
//! A background shader is source like this, in the plugin's folder and named in its manifest:
//!
//! ```wgsl
//! fn background(px: ScPixel) -> vec4<f32> {
//!     let glow = 0.5 + 0.5 * px.ray.z;
//!     return mix(sc.bottom, sc.top, glow);
//! }
//! ```

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{HostError, Result, invalid, valid_id};

pub mod values;
pub use values::{MAX_VALUES, VALUE_LIMIT};

pub const MAX_SHADERS: usize = 8;
/// The largest shader source, in bytes.
pub const MAX_SOURCE_BYTES: usize = 64 * 1024;
pub const MAX_TEXTURES: usize = 4;
/// The most sliders one shader has on its plugin's card (`sc.settings`).
pub const MAX_SETTINGS: usize = 4;
/// The largest texture file, in bytes.
pub const MAX_TEXTURE_BYTES: usize = 16 * 1024 * 1024;
/// The longest side of a texture after the host loads it; larger pictures are scaled down.
pub const MAX_TEXTURE_SIDE: u32 = 8192;
/// The largest side of a `state` grid, in texels.
pub const MAX_STATE_SIDE: u32 = 1024;
/// Loop iterations and calls of the plugin's own functions one pixel may make, all together. A
/// loop that reaches the cap ends as if its condition had failed, and a call returns zero at once,
/// so the work per pixel is bounded by the budget times the size of the source.
pub const LOOP_BUDGET: u32 = 1024;

/// What a shader draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShaderKind {
    /// Behind the model in the 3D view, over the theme's background.
    Background,
    /// Small sprites over the view (`shaders@0.3`).
    Overlay,
    /// A colour for each ribbon icon, button block and panel the host asks about (`shaders@0.2`).
    Tint,
    /// Each see-through panel's background, from what is behind the panel (`shaders@0.2`).
    Panel,
    /// The picture of a live screen (`screen@0.1` with `shaders@0.2`): drawn from the plugin's
    /// latest frame (`sc_frame`), or alone for a screen without frames.
    Screen,
}

impl ShaderKind {
    /// The function the plugin's source must define.
    fn function(self) -> &'static str {
        match self {
            ShaderKind::Background => "background",
            ShaderKind::Overlay => "overlay",
            ShaderKind::Tint => "tint",
            ShaderKind::Panel => "panel",
            ShaderKind::Screen => "screen",
        }
    }

    fn signature(self) -> &'static str {
        match self {
            ShaderKind::Overlay => "needs fn overlay(px: ScSpritePixel) -> vec4<f32> and fn place(i: u32) -> ScSprite",
            ShaderKind::Background => "needs fn background(px: ScPixel) -> vec4<f32>",
            ShaderKind::Tint => "needs fn tint(r: ScRegion) -> vec4<f32>",
            ShaderKind::Panel => "needs fn panel(px: ScPanel) -> vec4<f32>",
            ShaderKind::Screen => "needs fn screen(px: ScScreen) -> vec4<f32>",
        }
    }
}

/// A grid kept between frames: `fn state` writes it from `sc_state_prev`, the background reads `sc_state`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShaderState {
    /// Texels across, 1 to [`MAX_STATE_SIDE`].
    pub width: u32,
    /// Texels down, 1 to [`MAX_STATE_SIDE`].
    pub height: u32,
}

/// A picture a shader samples: one shipped in the plugin's folder, one the person chooses, or
/// both (the shipped one until a person picks another).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShaderTexture {
    /// The name the shader uses for it, a WGSL identifier (`sky`, `city_lights`).
    pub name: String,
    /// A `.png` or `.jpg` file name in the plugin's folder. Needed unless `choose` is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Makes the texture one the person chooses: the label shown beside it, 1..40 printable
    /// characters. Needs `shaders@0.2` and a background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choose: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shader {
    /// Unique within the plugin; the app names it `<plugin-id>/<id>`.
    pub id: String,
    pub name: String,
    pub kind: ShaderKind,
    /// A `.wgsl` file name in the plugin's folder.
    pub source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<ShaderTexture>,
    /// Redrawn by itself, about 30 times a second, while it is shown. Off: drawn only when the
    /// view changes, and `sc.time` stays at 0.
    #[serde(default)]
    pub animated: bool,
    /// A grid stepped by `fn state` every frame; needs `animated`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<ShaderState>,
    /// Sliders on the plugin's card, read as `sc.settings` in order (`shaders@0.2`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<ShaderSetting>,
    /// A panel shader's blur radius in pixels (1 to 60), for `sc_blurred`; default 12.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur: Option<f32>,
    /// Number of overlay sprites, 1 to 4; absent for other kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprites: Option<u32>,
    /// One package PNG used by overlay sprites.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atlas: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub palette: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<String>,
    /// An overlay that may turn the view slowly while nobody is at the app, by way of its
    /// `fn idle_turn() -> f32` (`shaders@0.3`, `docs/plugin-shaders.md`). Overlays only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub idle_turn: bool,
    /// An overlay that asks for the coarse depth picture of the model, `sc_depth`. It only gets
    /// one while the person has turned on "Let it see the shape of the model" (`overlay_depth`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub depth: bool,
}

/// A panel shader's blur radius when its manifest names none.
pub const DEFAULT_BLUR: f32 = 12.0;

/// A slider on the plugin's card; the shader reads its value as one component of `sc.settings`.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShaderSetting {
    pub id: String,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

// The blur radius is never NaN (validation), so equality is total.
impl Eq for Shader {}

impl Eq for ShaderSetting {}

impl Shader {
    /// The blur radius the host prepares a panel shader's `sc_blurred` with.
    pub fn blur_radius(&self) -> f32 {
        self.blur.unwrap_or(DEFAULT_BLUR)
    }

    /// The values for `sc.settings`: each setting's value from `value` (by id) within its range,
    /// else its default; 0 past the last setting.
    pub fn setting_values(&self, value: impl Fn(&str) -> Option<f32>) -> [f32; MAX_SETTINGS] {
        let mut out = [0.0; MAX_SETTINGS];
        for (slot, s) in out.iter_mut().zip(&self.settings) {
            *slot = value(&s.id).filter(|v| v.is_finite()).map_or(s.default, |v| v.clamp(s.min, s.max));
        }
        out
    }
}

fn plain_file(name: &str, extensions: &[&str]) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else { return false };
    extensions.contains(&extension)
        && (1..=64).contains(&stem.len())
        && stem.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
        && !stem.starts_with(['-', '_'])
}

/// A WGSL identifier the host does not reserve: lowercase, digits and `_`, not starting with
/// `sc_` or a digit, at most 32 characters.
pub fn texture_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && !name.starts_with("sc_")
        && !matches!(name, "sc" | "background" | "tint" | "panel" | "screen" | "state")
}

/// Checks a manifest's `shaders` list: count, distinct ids, file names and texture names.
pub fn validate(shaders: &[Shader]) -> Result<()> {
    if shaders.len() > MAX_SHADERS {
        return Err(invalid("shaders", format!("at most {MAX_SHADERS} shaders")));
    }
    let mut ids = BTreeSet::new();
    for shader in shaders {
        let field = format!("shaders.{}", shader.id);
        if !valid_id(&shader.id) || !ids.insert(&shader.id) {
            return Err(invalid("shaders", "each shader needs a distinct lowercase id"));
        }
        if !crate::plain(&shader.name, 80) {
            return Err(invalid(format!("{field}.name"), "requires 1..80 printable characters"));
        }
        if !plain_file(&shader.source, &["wgsl"]) {
            return Err(invalid(format!("{field}.source"), "must be one lowercase .wgsl file name in the plugin's folder"));
        }
        if (shader.kind == ShaderKind::Overlay && !shader.sprites.is_some_and(|n| (1..=4).contains(&n)))
            || (shader.kind != ShaderKind::Overlay && shader.sprites.is_some())
        {
            return Err(invalid(format!("{field}.sprites"), "overlays require 1 to 4 sprites; other kinds have none"));
        }
        if let Some(state) = shader.state {
            if !matches!(shader.kind, ShaderKind::Background | ShaderKind::Overlay) {
                return Err(invalid(format!("{field}.state"), "only a background keeps a state grid"));
            }
            if !shader.animated {
                return Err(invalid(format!("{field}.state"), "needs \"animated\": true, the state is stepped every frame"));
            }
            if !(1..=MAX_STATE_SIDE).contains(&state.width) || !(1..=MAX_STATE_SIDE).contains(&state.height) {
                return Err(invalid(format!("{field}.state"), format!("width and height 1 to {MAX_STATE_SIDE} texels")));
            }
        }
        if shader.palette && shader.kind != ShaderKind::Overlay {
            return Err(invalid(format!("{field}.palette"), "only overlays may request a palette"));
        }
        if let Some(mask) = &shader.mask {
            if shader.atlas.is_none() {
                return Err(invalid(format!("{field}.mask"), "mask needs an atlas"));
            }
            if shader.kind != ShaderKind::Overlay || !plain_file(mask, &["png"]) {
                return Err(invalid(format!("{field}.mask"), "use one lowercase .png file"));
            }
        }
        if let Some(atlas) = &shader.atlas
            && (shader.kind != ShaderKind::Overlay || !plain_file(atlas, &["png"]))
        {
            return Err(invalid(format!("{field}.atlas"), "only overlays may name one lowercase .png file"));
        }
        if shader.idle_turn && shader.kind != ShaderKind::Overlay {
            return Err(invalid(format!("{field}.idle_turn"), "only overlays may ask to turn the view while it is idle"));
        }
        if shader.depth && shader.kind != ShaderKind::Overlay {
            return Err(invalid(format!("{field}.depth"), "only overlays may ask for the depth picture"));
        }
        if shader.textures.len() > MAX_TEXTURES {
            return Err(invalid(format!("{field}.textures"), format!("at most {MAX_TEXTURES} textures")));
        }
        let mut names = BTreeSet::new();
        for texture in &shader.textures {
            if !texture_name(&texture.name) || !names.insert(&texture.name) {
                return Err(invalid(
                    format!("{field}.textures"),
                    "each texture needs a distinct WGSL name: lowercase letters, digits and _, not starting with sc_",
                ));
            }
            if texture.file.is_none() && texture.choose.is_none() {
                return Err(invalid(format!("{field}.textures.{}", texture.name), "needs a file, a choose label, or both"));
            }
            if let Some(file) = &texture.file
                && !plain_file(file, &["png", "jpg", "jpeg"])
            {
                return Err(invalid(format!("{field}.textures.{}", texture.name), "must be one lowercase .png or .jpg file name"));
            }
            if let Some(label) = &texture.choose
                && !crate::plain(label, 40)
            {
                return Err(invalid(format!("{field}.textures.{}", texture.name), "choose must be a label of 1..40 printable characters"));
            }
            if texture.choose.is_some() && shader.kind != ShaderKind::Background {
                return Err(invalid(format!("{field}.textures.{}", texture.name), "only a background's textures may be chosen"));
            }
        }
        if shader.blur.is_some_and(|b| shader.kind != ShaderKind::Panel || !(b.is_finite() && (1.0..=60.0).contains(&b))) {
            return Err(invalid(format!("{field}.blur"), "belongs to a panel shader, 1 to 60 pixels"));
        }
        if shader.settings.len() > MAX_SETTINGS {
            return Err(invalid(format!("{field}.settings"), format!("at most {MAX_SETTINGS} settings")));
        }
        let mut setting_ids = BTreeSet::new();
        for s in &shader.settings {
            let range = s.min.is_finite() && s.max.is_finite() && s.min < s.max && (s.min..=s.max).contains(&s.default);
            if !valid_id(&s.id) || !setting_ids.insert(&s.id) || !crate::plain(&s.name, 80) || !range {
                return Err(invalid(
                    format!("{field}.settings"),
                    "each setting needs a distinct lowercase id, a name, and min < max with the default between them",
                ));
            }
        }
    }
    Ok(())
}

/// The host's uniforms, samplers and textures, the same for every kind. `{textures}` becomes one
/// binding per declared texture.
macro_rules! host_declarations {
    () => {
        r"
// ---- SolidCraft host (shaders@0.2) ----
struct ScHost {
    // The view's size in pixels (a tint: the window's; a screen: its picture's).
    size: vec2<f32>,
    // Seconds, for an animated shader; 0 otherwise. Comes back to 0 each hour. A screen's: the
    // seconds it has run, whether or not the shader is animated.
    time: f32,
    // Pixels per point (the display's scale).
    scale: f32,
    // The camera's right, up and forward axes in world space (Z up), right and up scaled to the
    // view's half width and half height at distance 1.
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // The theme's colours, linear (not the sRGB numbers of a colour picker), alpha 1: the view's
    // background at its top and bottom, the accent, and text.
    top: vec4<f32>,
    bottom: vec4<f32>,
    accent: vec4<f32>,
    text: vec4<f32>,
    // 1 for a dark theme, 0 for a light one.
    dark: f32,
    // The step of a shader's `state` this frame: 0 on the first and after a reset.
    frame: f32,
    // The `state` grid's size in texels; 0 for a shader without one.
    state_size: vec2<f32>,
    // The values of the shader's settings, in the order its manifest lists them; 0 past the last.
    settings: vec4<f32>,
}

struct ScPixel {
    // 0..1 across the view, from its top left.
    uv: vec2<f32>,
    // In pixels from the view's top left.
    position: vec2<f32>,
    // The direction this pixel looks along, in world space, unit length.
    ray: vec3<f32>,
}

@group(0) @binding(0) var<uniform> sc: ScHost;
@group(0) @binding(1) var sc_clamp: sampler;
@group(0) @binding(2) var sc_repeat: sampler;
{textures}
"
    };
}

/// What the host declares around a background shader's source. The plugin's source comes first,
/// so the line numbers in an error are the plugin's own.
pub const PRELUDE: &str = concat!(
    host_declarations!(),
    r"struct ScVarying {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) ray: vec3<f32>,
}

@vertex
fn sc_vertex(@builtin(vertex_index) index: u32) -> ScVarying {
    let ndc = vec2<f32>(f32((index << 1u) & 2u) * 2.0 - 1.0, f32(index & 2u) * 2.0 - 1.0);
    var out: ScVarying;
    out.clip = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    out.ray = sc.forward.xyz + ndc.x * sc.right.xyz + ndc.y * sc.up.xyz;
    return out;
}

// The view shows the stored texel as a screen (sRGB) value and blends premultiplied colour on
// screen values, as egui does: store srgb(rgb) * a in a plain (not sRGB) target.
fn sc_encode(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

@fragment
fn sc_fragment(v: ScVarying) -> @location(0) vec4<f32> {
    let colour = clamp(background(ScPixel(v.uv, v.uv * sc.size, normalize(v.ray))), vec4<f32>(0.0), vec4<f32>(1.0));
    return vec4<f32>(sc_encode(colour.rgb) * colour.a, colour.a);
}
{state}"
);

/// What the host declares around a tint shader's source: the region it asks about and the compute
/// entry point that answers a list of them.
pub const TINT_PRELUDE: &str = concat!(
    host_declarations!(),
    r"
const SC_ICON: u32 = 0u;
const SC_BUTTON: u32 = 1u;
const SC_PANEL: u32 = 2u;

struct ScRegion {
    // Left, top, right and bottom, in points from the window's top left.
    rect: vec4<f32>,
    // The region's own colour, linear.
    base: vec4<f32>,
    // The point asked about, in points: an icon's or button's centre, or a point on a panel.
    position: vec2<f32>,
    // SC_ICON, SC_BUTTON or SC_PANEL.
    kind: u32,
    // 1 for an enabled control, less for a disabled one.
    enabled: f32,
}

@group(1) @binding(0) var<storage, read> sc_regions: array<ScRegion>;
@group(1) @binding(1) var<storage, read_write> sc_tints: array<vec4<f32>>;

@compute @workgroup_size(64)
fn sc_tint_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&sc_tints) {
        return;
    }
    sc_tints[id.x] = clamp(tint(sc_regions[id.x]), vec4<f32>(0.0), vec4<f32>(1.0));
}
"
);

/// The bytes of one `ScRegion` in the host's list.
pub const TINT_REGION_BYTES: usize = 48;
/// The most regions the host asks about in one frame; more are left untinted.
pub const MAX_TINT_REGIONS: usize = 8192;
/// Threads in one `sc_tint_main` workgroup.
pub const TINT_WORKGROUP: u32 = 64;

/// What the host declares around a panel shader's source (`shaders@0.2`). One draw per see-through
/// panel, over the whole window with the panel's rect as the scissor; the host masks the result to
/// the panel's rounded rect and blends it under the panel's own fill.
pub const PANEL_PRELUDE: &str = concat!(
    host_declarations!(),
    r"
struct ScPanelRect {
    rect: vec4<f32>,
    corners: vec4<f32>,
    state: vec4<f32>,
    info: vec4<f32>,
}

struct ScPanel {
    // In pixels from the window's top left; sc_backdrop and sc_blurred take this.
    position: vec2<f32>,
    // In pixels from the panel's top left, and the panel's size.
    local: vec2<f32>,
    size: vec2<f32>,
    // 0..1 across the panel.
    uv: vec2<f32>,
    // The outward normal of the panel's rounded edge nearest this pixel.
    normal: vec2<f32>,
    // The corner radius in pixels, and the distance to the edge: negative inside.
    radius: f32,
    edge: f32,
    // 1 while the pointer is over the panel.
    hovered: f32,
    // 1 while the keyboard focus is in the panel.
    focused: f32,
    // 1 for a window or dialog over the others, 0 for a docked panel or bar.
    floating: f32,
    // The blur radius of sc_blurred, in pixels.
    blur: f32,
}

@group(0) @binding(7) var<uniform> sc_panel: ScPanelRect;
@group(0) @binding(8) var sc_scene: texture_2d<f32>;
@group(0) @binding(9) var sc_scene_blurred: texture_2d<f32>;

@vertex
fn sc_vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

fn sc_linear(c: vec3<f32>) -> vec3<f32> {
    return select(c / 12.92, pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), c > vec3<f32>(0.04045));
}

fn sc_gamma(c: vec3<f32>) -> vec3<f32> {
    return select(c * 12.92, 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055), c > vec3<f32>(0.0031308));
}

// What is behind the panels at window pixel p, linear: the 3D view and everything drawn before.
fn sc_backdrop(p: vec2<f32>) -> vec4<f32> {
    let c = textureSampleLevel(sc_scene, sc_clamp, p / vec2<f32>(textureDimensions(sc_scene)), 0.0);
    return vec4<f32>(select(sc_linear(c.rgb), c.rgb, sc_panel.info.y > 0.5), c.a);
}

// The same, blurred by sc_panel.info.x pixels. Valid within about two blur radii of a panel.
fn sc_blurred(p: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(sc_scene_blurred, sc_clamp, p / vec2<f32>(textureDimensions(sc_scene_blurred)), 0.0);
}

@fragment
fn sc_fragment(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let lo = sc_panel.rect.xy;
    let hi = sc_panel.rect.zw;
    let half = (hi - lo) * 0.5;
    let rel = at.xy - (lo + hi) * 0.5;
    let c = sc_panel.corners;
    let corner = select(select(c.w, c.z, rel.x < 0.0), select(c.y, c.x, rel.x < 0.0), rel.y < 0.0);
    let radius = min(corner, min(half.x, half.y));
    let q = abs(rel) - half + vec2<f32>(radius);
    let edge = min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - radius;
    var normal = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), q.x > q.y);
    if q.x > 0.0 && q.y > 0.0 {
        normal = normalize(q);
    }
    normal = normal * select(vec2<f32>(-1.0), vec2<f32>(1.0), rel >= vec2<f32>(0.0));
    let size = max(hi - lo, vec2<f32>(1.0));
    let s = sc_panel.state;
    let px = ScPanel(at.xy, at.xy - lo, hi - lo, (at.xy - lo) / size, normal, radius, edge, s.x, s.y, s.z, sc_panel.info.x);
    let colour = clamp(panel(px), vec4<f32>(0.0), vec4<f32>(1.0));
    // Premultiplied on screen values as egui blends; a linear (sRGB) target encodes it back.
    let alpha = colour.a * clamp(0.5 - edge, 0.0, 1.0);
    let premultiplied = sc_gamma(colour.rgb) * alpha;
    return vec4<f32>(select(premultiplied, sc_linear(premultiplied), sc_panel.info.y > 0.5), alpha);
}
"
);

/// What the host declares around a screen shader's source (`screen@0.1`, `shaders@0.2`). One draw
/// over the whole picture, `sc.size` pixels, each time the screen shows a new frame or, for an
/// animated shader, at the screen's rate. `sc.time` is the seconds the screen has run.
pub const SCREEN_PRELUDE: &str = concat!(
    host_declarations!(),
    r"
struct ScScreen {
    // 0..1 across the picture, from its top left.
    uv: vec2<f32>,
    // In the picture's pixels from its top left; sc.size is the picture's size.
    position: vec2<f32>,
    // The live frame's size in pixels: 1 x 1 (and transparent) for a screen its shader draws alone.
    frame_size: vec2<f32>,
}

// The plugin's latest frame, linear, straight alpha.
@group(0) @binding(7) var sc_frame_texture: texture_2d<f32>;

// The frame at uv (0..1 from its top left), filtered between its pixels; transparent black
// outside it.
fn sc_frame(uv: vec2<f32>) -> vec4<f32> {
    let inside = all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0));
    return select(vec4<f32>(0.0), textureSampleLevel(sc_frame_texture, sc_clamp, uv, 0.0), inside);
}

// The frame's pixel p (0, 0 top left) as it is; transparent black outside it.
fn sc_frame_texel(p: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(sc_frame_texture));
    let q = clamp(p, vec2<i32>(0), size - vec2<i32>(1));
    return select(vec4<f32>(0.0), textureLoad(sc_frame_texture, q, 0), all(p == q));
}

struct ScVarying {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn sc_vertex(@builtin(vertex_index) index: u32) -> ScVarying {
    let ndc = vec2<f32>(f32((index << 1u) & 2u) * 2.0 - 1.0, f32(index & 2u) * 2.0 - 1.0);
    var out: ScVarying;
    out.clip = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    return out;
}

// The target is sRGB: the colour is stored as the shader returns it, linear and straight.
@fragment
fn sc_fragment(v: ScVarying) -> @location(0) vec4<f32> {
    let frame_size = vec2<f32>(textureDimensions(sc_frame_texture));
    return clamp(screen(ScScreen(v.uv, v.uv * sc.size, frame_size)), vec4<f32>(0.0), vec4<f32>(1.0));
}
"
);

/// A screen shader's frame (`sc_frame_texture`), after the most textures a shader may have.
pub const SCREEN_FRAME_BINDING: u32 = FIRST_TEXTURE_BINDING + MAX_TEXTURES as u32;

/// A panel shader's per-panel uniform binding, after the most textures a shader may have.
pub const PANEL_RECT_BINDING: u32 = FIRST_TEXTURE_BINDING + MAX_TEXTURES as u32;
/// The size of `ScPanelRect`, one per panel.
pub const PANEL_RECT_UNIFORM_BYTES: usize = 64;
/// Added with a `state` grid: `sc_state` and `sc_state_prev` (bound per pass by the app) and `sc_state_fragment`.
pub const STATE_PRELUDE: &str = r"
@group(0) @binding(7) var sc_state: texture_2d<f32>;
@group(0) @binding(8) var sc_state_prev: texture_2d<f32>;

struct ScStatePixel {
    // The texel's position in the grid, from its top left.
    texel: vec2<u32>,
    // The texel's centre, 0..1 across the grid.
    uv: vec2<f32>,
}

@fragment
fn sc_state_fragment(v: ScVarying) -> @location(0) vec4<f32> {
    let texel = vec2<u32>(v.clip.xy);
    return state(ScStatePixel(texel, (vec2<f32>(texel) + 0.5) / sc.state_size));
}
";

/// The binding of a shader's `sc_state` grid (`sc_state_prev` is the next one).
pub const STATE_BINDING: u32 = FIRST_TEXTURE_BINDING + MAX_TEXTURES as u32;

/// The first texture's binding; the textures follow in manifest order.
pub const FIRST_TEXTURE_BINDING: u32 = 3;
/// The size of `ScHost` in bytes, as the host writes it.
pub const HOST_UNIFORM_BYTES: usize = 160;

/// A shader, checked and ready for the GPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compiled {
    /// The whole module: the plugin's source with the loop cap, and the host's declarations.
    /// Entry points `sc_vertex` and `sc_fragment` for a background, `sc_tint_main` for a tint.
    pub wgsl: String,
    /// What the module binds in group 0, in binding order, for the host to match its layout.
    pub bindings: Vec<(u32, Resource)>,
}

/// One resource a compiled shader binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    /// A uniform buffer of this many bytes.
    Uniform(u64),
    Sampler,
    /// A filterable 2D float texture.
    Texture,
    /// Anything else (a tint's storage buffers).
    Other,
}

fn bindings(module: &naga::Module) -> Vec<(u32, Resource)> {
    let mut out: Vec<(u32, Resource)> = module
        .global_variables
        .iter()
        .filter_map(|(_, g)| {
            let binding = g.binding.as_ref().filter(|b| b.group == 0)?;
            let resource = match (&module.types[g.ty].inner, g.space) {
                (naga::TypeInner::Sampler { .. }, _) => Resource::Sampler,
                (naga::TypeInner::Image { .. }, _) => Resource::Texture,
                (inner, naga::AddressSpace::Uniform) => Resource::Uniform(u64::from(inner.size(module.to_ctx()))),
                _ => Resource::Other,
            };
            Some((binding.binding, resource))
        })
        .collect();
    out.sort_by_key(|(binding, _)| *binding);
    out
}

/// The host's own functions in a kind's prelude (besides its entry points). They spend no budget,
/// so a pixel that spent it all still gets its colour encoded for the screen.
fn host_functions(kind: ShaderKind) -> &'static [&'static str] {
    match kind {
        ShaderKind::Background | ShaderKind::Tint => &["sc_encode"],
        ShaderKind::Overlay => &["sc_encode", "sc_atlas_sample", "sc_edge", "sc_value", "sc_palette", "sc_mask_load"],
        ShaderKind::Panel => &["sc_linear", "sc_gamma", "sc_backdrop", "sc_blurred"],
        ShaderKind::Screen => &["sc_frame", "sc_frame_texel"],
    }
}

const NO_STATE_GRID: &str = "uses the state (ScStatePixel, sc_state), but its manifest has no state grid: add \"state\" to the shader";
const NEEDS_IDLE_TURN: &str = "needs fn idle_turn() -> f32, since its manifest has \"idle_turn\": true";
const NO_DEPTH: &str = "uses sc_depth, but its manifest does not ask for the depth picture: add \"depth\": true to the shader";
const NEEDS_STATE: &str = "needs fn state(px: ScStatePixel) -> vec4<f32>, since its manifest has a state grid";

fn refuse(shader: &Shader, reason: impl Into<String>) -> HostError {
    invalid(format!("shaders.{}", shader.id), format!("{}: {}", shader.source, reason.into()))
}

/// Refuses entry points, resource bindings or overrides of the plugin's own, and a missing
/// `background` or `tint` function (by the shader's kind).
pub fn compile(shader: &Shader, source: &str) -> Result<Compiled> {
    compile_inner(shader, source, shader.kind == ShaderKind::Overlay, PlacePath::Compute)
}

/// Compile with the appended 0.3 frame uniforms. Old `compile` callers keep their 160-byte ABI.
pub fn compile_with_frame(shader: &Shader, source: &str) -> Result<Compiled> {
    compile_inner(shader, source, true, PlacePath::Compute)
}

/// How an overlay's `place` runs on the GPU. Plugins write the same `fn place(i: u32) -> ScSprite`
/// for both; only the host's own entry points and declarations differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacePath {
    /// One compute invocation per sprite, writing a storage buffer (`sc_place_main`).
    Compute,
    /// One fragment per texel of a small `Rgba32Uint` target (`sc_place_vertex`,
    /// `sc_place_fragment`), for graphics APIs with no compute shaders or storage buffers (WebGL2).
    Render,
}

/// [`compile_with_frame`] for an overlay placed by `path`. Other kinds ignore the path.
pub fn compile_placed(shader: &Shader, source: &str, path: PlacePath) -> Result<Compiled> {
    compile_inner(shader, source, true, path)
}

/// The `Rgba32Uint` texels a render-path placement takes per sprite: the box (four float bit
/// patterns), then show, clicks, and two zeros.
pub const PLACE_TEXELS_PER_SPRITE: usize = 2;

/// The element of a render-path placement target that holds the answer to `idle_turn` (in the
/// compute path it follows the sprites; here it is always after the four a shader may have).
pub const PLACE_IDLE_ELEMENT: usize = 4;

/// One sprite as the render path's fragment stage writes it: [`PLACE_TEXELS_PER_SPRITE`] texels of
/// four words.
pub fn pack_sprite(sprite: &Sprite) -> [[u32; 4]; PLACE_TEXELS_PER_SPRITE] {
    let [x, y, w, h] = sprite.rect.map(f32::to_bits);
    [[x, y, w, h], [u32::from(sprite.show), u32::from(sprite.clicks), 0, 0]]
}

/// The sprite in `texels` (as [`pack_sprite`] wrote them; nonzero flags are true).
pub fn unpack_sprite(texels: [[u32; 4]; PLACE_TEXELS_PER_SPRITE]) -> Sprite {
    let [[x, y, w, h], [show, clicks, _, _]] = texels;
    Sprite { rect: [x, y, w, h].map(f32::from_bits), show: show != 0, clicks: clicks != 0 }
}

const OVERLAY_PATCHES: &[(&str, &str, &str)] = &[
    (
        "premultiplied colour",
        "return vec4<f32>(sc_encode(colour.rgb) * colour.a, colour.a);",
        "return vec4<f32>(sc_encode(colour.rgb / max(colour.a, 0.000001)) * colour.a, colour.a);",
    ),
    (
        "fragment entry",
        "let colour = clamp(background(ScPixel(v.uv, v.uv * sc.size, normalize(v.ray))),",
        "let colour = clamp(overlay(ScSpritePixel(v.uv, v.clip.xy, sc_sprite.index)),",
    ),
    (
        "sprite position",
        "out.clip = vec4<f32>(ndc, 0.0, 1.0);",
        "let local = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);\n    let pixel = (sc_sprite.rect.xy + local * sc_sprite.rect.zw) * sc.scale;\n    out.clip = vec4<f32>(pixel / sc.size * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);",
    ),
    (
        "six vertices",
        "let ndc = vec2<f32>(f32((index << 1u) & 2u) * 2.0 - 1.0, f32(index & 2u) * 2.0 - 1.0);",
        "let corners = array<vec2<f32>, 6>(vec2<f32>(-1.0,-1.0), vec2<f32>(1.0,-1.0), vec2<f32>(-1.0,1.0), vec2<f32>(-1.0,1.0), vec2<f32>(1.0,-1.0), vec2<f32>(1.0,1.0));\n    let ndc = corners[index % 6u];",
    ),
];

fn overlay_prelude(shader: &Shader, prelude: &str, path: PlacePath) -> Result<String> {
    let mut prelude = prelude.to_string();
    for &(name, anchor, replacement) in OVERLAY_PATCHES {
        let matches = prelude.matches(anchor).count();
        if matches != 1 {
            return Err(refuse(shader, format!("overlay prelude patch {name}: expected exactly one anchor, found {matches}")));
        }
        prelude = prelude.replace(anchor, replacement);
    }
    prelude.push_str(OVERLAY_PRELUDE);
    if shader.palette {
        prelude.push_str(PALETTE_PRELUDE);
    }
    if shader.mask.is_some() {
        prelude.push_str(MASK_PRELUDE);
    }
    // The answer to `idle_turn` is one element after the sprites, whichever path places them.
    let idle = if shader.idle_turn { "idle_turn()" } else { "0.0" };
    prelude.push_str(
        &match path {
            PlacePath::Compute => OVERLAY_PLACE_COMPUTE,
            PlacePath::Render => OVERLAY_PLACE_RENDER,
        }
        .replace("{idle}", idle),
    );
    Ok(prelude)
}

fn compile_inner(shader: &Shader, source: &str, frame: bool, path: PlacePath) -> Result<Compiled> {
    validate(std::slice::from_ref(shader))?;
    if source.len() > MAX_SOURCE_BYTES {
        return Err(refuse(shader, format!("larger than {} KiB", MAX_SOURCE_BYTES / 1024)));
    }
    let textures: String = shader
        .textures
        .iter()
        .enumerate()
        .map(|(i, t)| format!("@group(0) @binding({}) var {}: texture_2d<f32>;\n", FIRST_TEXTURE_BINDING as usize + i, t.name))
        .collect();
    let state = if shader.state.is_some() { STATE_PRELUDE } else { "" };
    let lines = source.lines().count();
    let prelude = match shader.kind {
        ShaderKind::Background => PRELUDE,
        ShaderKind::Overlay => PRELUDE,
        ShaderKind::Tint => TINT_PRELUDE,
        ShaderKind::Panel => PANEL_PRELUDE,
        ShaderKind::Screen => SCREEN_PRELUDE,
    };
    let mut prelude = prelude.to_string();
    if shader.kind == ShaderKind::Overlay {
        prelude = overlay_prelude(shader, &prelude, path)?;
        if shader.depth {
            prelude.push_str(OVERLAY_DEPTH_PRELUDE);
        }
    }
    if frame {
        let pointer = if matches!(shader.kind, ShaderKind::Background | ShaderKind::Overlay) { "pointer" } else { "sc_pointer_unused" };
        prelude = prelude
            .replace("settings: vec4<f32>,", &format!("settings: vec4<f32>,\n    {pointer}: vec2<f32>,\n    clicks: u32,\n    reduced_motion: f32,\n    activity: u32,\n    edge_count: u32,\n    unsaved: u32,\n    unsaved_minutes: f32,\n    sc_edges: array<vec4<f32>, 16>,\n    sc_edge_kinds: array<vec4<u32>, 4>,\n    sc_values: array<vec4<f32>, 4>,\n    buttons: u32,"));
    }
    if frame && !matches!(shader.kind, ShaderKind::Background | ShaderKind::Overlay) {
        prelude = prelude.replace("    activity:", "    sc_activity_unused:");
    }
    if frame && shader.kind != ShaderKind::Overlay {
        // Only an overlay is told where the host's panels, bars, and menus are.
        prelude = prelude
            .replace("    unsaved:", "    sc_unsaved_unused:")
            .replace("    unsaved_minutes:", "    sc_unsaved_minutes_unused:")
            .replace("    edge_count:", "    sc_edge_count_unused:")
            .replace("    sc_edges:", "    sc_edges_unused:")
            .replace("    sc_edge_kinds:", "    sc_edge_kinds_unused:")
            .replace("    sc_values:", "    sc_values_unused:");
    }
    let (function, needs) = (shader.kind.function(), shader.kind.signature());
    let full = format!(
        "{source}
{}",
        prelude.replace("{textures}", &textures).replace("{state}", state)
    );
    let at = |location: Option<naga::SourceLocation>| match location {
        Some(l) if l.line_number as usize <= lines => format!("line {}: ", l.line_number),
        Some(_) => "where it meets the host's declarations (a name starting sc or ScHost?): ".to_string(),
        None => String::new(),
    };
    let mut module = naga::front::wgsl::parse_str(&full).map_err(|e| {
        // Without the plugin's own function, the host's call to it is what fails to parse.
        let in_host = e.location(&full).is_some_and(|l| l.line_number as usize > lines);
        if in_host && e.message().contains(function) {
            refuse(shader, needs)
        } else if in_host && shader.idle_turn && e.message().contains("idle_turn") {
            refuse(shader, NEEDS_IDLE_TURN)
        } else if in_host && shader.state.is_some() && e.message().contains("state") {
            refuse(shader, NEEDS_STATE)
        } else if shader.state.is_none() && (e.message().contains("ScStatePixel") || e.message().contains("sc_state")) {
            refuse(shader, NO_STATE_GRID)
        } else if !shader.depth && e.message().contains("sc_depth") {
            refuse(shader, NO_DEPTH)
        } else {
            refuse(shader, format!("{}{}", at(e.location(&full)), e.message()))
        }
    })?;
    if !module.functions.iter().any(|(_, f)| f.name.as_deref() == Some(function)) {
        return Err(refuse(shader, needs));
    }
    let mut host: BTreeSet<&str> = ["sc", "sc_clamp", "sc_repeat"].into_iter().chain(shader.textures.iter().map(|t| t.name.as_str())).collect();
    if shader.kind == ShaderKind::Overlay {
        host.extend(["sc_sprite", "sc_atlas"]);
        if shader.palette {
            host.insert("sc_coat_palette");
        }
        if shader.mask.is_some() {
            host.insert("sc_mask");
        }
        if path == PlacePath::Compute {
            host.insert("sc_sprites");
        }
        if shader.depth {
            host.insert("sc_depth");
        }
    }
    if shader.kind == ShaderKind::Tint {
        host.extend(["sc_regions", "sc_tints"]);
    }
    if shader.kind == ShaderKind::Panel {
        host.extend(["sc_panel", "sc_scene", "sc_scene_blurred"]);
    }
    if shader.kind == ShaderKind::Screen {
        host.insert("sc_frame_texture");
    }
    if shader.state.is_some() && !module.functions.iter().any(|(_, f)| f.name.as_deref() == Some("state")) {
        return Err(refuse(shader, NEEDS_STATE));
    }
    let mut entries = vec!["sc_vertex", "sc_fragment", "sc_tint_main"];
    if shader.kind == ShaderKind::Overlay {
        match path {
            PlacePath::Compute => entries.push("sc_place_main"),
            PlacePath::Render => entries.extend(["sc_place_vertex", "sc_place_fragment"]),
        }
    } else {
        entries.push("sc_place_main");
    }
    if shader.state.is_some() {
        host.extend(["sc_state", "sc_state_prev"]);
        entries.push("sc_state_fragment");
    }
    if module.entry_points.iter().any(|e| !entries.contains(&e.name.as_str())) {
        return Err(refuse(shader, "declares an entry point (@vertex, @fragment or @compute); the host supplies them"));
    }
    // A global the host does not bind is refused; with a state grid, so is a private one named sc_.
    let grid = shader.state.is_some();
    if let Some((_, global)) = module.global_variables.iter().find(|(_, g)| {
        let name = g.name.as_deref().unwrap_or("");
        let private = g.space == naga::AddressSpace::Private && g.binding.is_none();
        (!private || (grid && name.starts_with("sc_"))) && !host.contains(name)
    }) {
        return Err(refuse(
            shader,
            format!(
                "declares the resource `{}`; a shader reads only what the host binds: sc, sc_clamp, sc_repeat, the textures its manifest names, a state grid's sc_state and sc_state_prev, a tint's sc_regions and sc_tints, a panel's sc_panel, sc_scene and sc_scene_blurred, and a screen's sc_frame_texture",
                global.name.as_deref().unwrap_or("?")
            ),
        ));
    }
    // The host's names start with sc_: a plugin function taking one could pass for the host's.
    if let Some((_, function)) = module
        .functions
        .iter()
        .find(|(_, f)| f.name.as_deref().is_some_and(|name| name.starts_with("sc_") && !host_functions(shader.kind).contains(&name)))
    {
        return Err(refuse(
            shader,
            format!("declares the function `{}`; names starting sc_ belong to the host", function.name.as_deref().unwrap_or("?")),
        ));
    }
    // The region list and the answers are the entry point's: a plugin function reading or writing
    // them would see or change other regions.
    let entry_only: Vec<_> = module
        .global_variables
        .iter()
        .filter(|(_, g)| matches!(g.name.as_deref(), Some("sc_regions" | "sc_tints" | "sc_sprites")))
        .map(|(h, _)| h)
        .collect();
    for (_, function) in module.functions.iter() {
        let used = function.expressions.iter().find(|(_, e)| matches!(e, naga::Expression::GlobalVariable(g) if entry_only.contains(g)));
        if let Some((handle, naga::Expression::GlobalVariable(global))) = used {
            let name = module.global_variables[*global].name.as_deref().unwrap_or("?");
            let span = function.expressions.get_span(handle);
            let location = span.is_defined().then(|| span.location(&full));
            return Err(refuse(shader, format!("{}uses `{name}`; the host passes the region to tint and keeps its answer", at(location))));
        }
    }
    if !module.overrides.is_empty() {
        return Err(refuse(shader, "declares an override; use a const"));
    }
    budget_loops(&mut module, host_functions(shader.kind));
    let info =
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).map_err(|e| {
            // The innermost span is the expression or statement at fault, not its whole function.
            let location = e.spans().filter(|(span, _)| span.is_defined()).last().map(|(span, _)| span.location(&full));
            refuse(shader, format!("{}{}", at(location), error_chain(&e)))
        })?;
    let wgsl = naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty())
        .map_err(|e| refuse(shader, format!("could not be prepared: {e}")))?;
    Ok(Compiled { wgsl, bindings: bindings(&module) })
}

fn error_chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(e) = source {
        text.push_str(": ");
        text.push_str(&e.to_string());
        source = e.source();
    }
    text
}

/// One shared per-pixel [`LOOP_BUDGET`] for every loop and plugin function call in `module`; a
/// loop in a loop shares the same count, so nesting does not multiply it.
fn budget_loops(module: &mut naga::Module, host_functions: &[&str]) {
    use naga::{Expression, Literal, Scalar, Span, Type, TypeInner};
    let u32_ty = module.types.insert(Type { name: None, inner: TypeInner::Scalar(Scalar::U32) }, Span::UNDEFINED);
    let init = module.global_expressions.append(Expression::Literal(Literal::U32(LOOP_BUDGET)), Span::UNDEFINED);
    let counter = module.global_variables.append(
        naga::GlobalVariable {
            name: Some("sc_loop_budget".into()),
            space: naga::AddressSpace::Private,
            binding: None,
            ty: u32_ty,
            init: Some(init),
            memory_decorations: Default::default(),
        },
        Span::UNDEFINED,
    );
    for (_, function) in module.functions.iter_mut() {
        budget_function(function, counter);
        // Calls spend the budget too, so fan-out without loops stays bounded. Host helpers don't,
        // so a spent pixel still gets encoded; `compile` refuses plugin functions named sc_.
        if function.name.as_deref().is_some_and(|name| host_functions.contains(&name)) {
            continue;
        }
        let zero = function.result.as_ref().map(|result| function.expressions.append(Expression::ZeroValue(result.ty), Span::UNDEFINED));
        let entry = spend(&mut function.expressions, counter, naga::Statement::Return { value: zero });
        function.body.splice(0..0, entry);
    }
    for entry in &mut module.entry_points {
        budget_function(&mut entry.function, counter);
    }
}

fn budget_function(function: &mut naga::Function, counter: naga::Handle<naga::GlobalVariable>) {
    let mut body = std::mem::take(&mut function.body);
    budget_block(&mut body, &mut function.expressions, counter);
    function.body = body;
}

fn budget_block(block: &mut naga::Block, expressions: &mut naga::Arena<naga::Expression>, counter: naga::Handle<naga::GlobalVariable>) {
    use naga::Statement;
    for statement in block.iter_mut() {
        match statement {
            Statement::Block(inner) => budget_block(inner, expressions, counter),
            Statement::If { accept, reject, .. } => {
                budget_block(accept, expressions, counter);
                budget_block(reject, expressions, counter);
            }
            Statement::Switch { cases, .. } => {
                for case in cases {
                    budget_block(&mut case.body, expressions, counter);
                }
            }
            Statement::Loop { body, continuing, .. } => {
                budget_block(body, expressions, counter);
                budget_block(continuing, expressions, counter);
                body.splice(0..0, spend(expressions, counter, Statement::Break));
            }
            _ => {}
        }
    }
}

/// `if sc_loop_budget == 0u { <out> } sc_loop_budget = sc_loop_budget - 1u;`, where `out` is
/// `break` at the top of a loop and `return` (zero) at the top of a function.
fn spend(expressions: &mut naga::Arena<naga::Expression>, counter: naga::Handle<naga::GlobalVariable>, out: naga::Statement) -> naga::Block {
    use naga::{BinaryOperator, Expression, Literal, Span, Statement};
    let pointer = expressions.append(Expression::GlobalVariable(counter), Span::UNDEFINED);
    let zero = expressions.append(Expression::Literal(Literal::U32(0)), Span::UNDEFINED);
    let one = expressions.append(Expression::Literal(Literal::U32(1)), Span::UNDEFINED);
    let left = expressions.append(Expression::Load { pointer }, Span::UNDEFINED);
    let spent = expressions.append(Expression::Binary { op: BinaryOperator::Equal, left, right: zero }, Span::UNDEFINED);
    let less = expressions.append(Expression::Binary { op: BinaryOperator::Subtract, left, right: one }, Span::UNDEFINED);
    let mut block = naga::Block::new();
    block.push(Statement::Emit(naga::Range::new_from_bounds(left, less)), Span::UNDEFINED);
    block.push(Statement::If { condition: spent, accept: naga::Block::from_vec(vec![out]), reject: naga::Block::new() }, Span::UNDEFINED);
    block.push(Statement::Store { pointer, value: less }, Span::UNDEFINED);
    block
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests;

/// Appended frame data follows the legacy 160 bytes: pointer (two floats), clicks (u32),
/// reduced_motion (f32), activity and edge count (u32), then unsaved (u32) at byte 184 and unsaved minutes (f32) at byte 188, sixteen edge
/// rectangles in points aligned at byte 192 and sixteen edge kinds (u32, four to a 16-byte row)
/// at byte 448, then the plugin's sixteen values (f32, four 16-byte rows) at byte 512. Use (-1,-1)
/// outside/unfocused. Buttons (u32) follow at byte 576 with twelve padding bytes.
/// Never upload view inputs for other kinds.
pub const FRAME_HOST_UNIFORM_BYTES: usize = 592;

/// The most host UI outlines (`sc_edge`) an overlay is told about.
pub const MAX_EDGES: usize = 16;

/// Placement readback from the GPU, in points (left, top, width, height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    pub rect: [f32; 4],
    pub show: bool,
    pub clicks: bool,
}

/// Validate a complete placement readback before drawing or routing clicks.
pub fn validate_sprites(sprites: &[Sprite]) -> Result<()> {
    if sprites.len() > 4 || sprites.iter().filter(|s| s.clicks).count() > 1 {
        return Err(invalid("sprites", "at most four sprites and one click target"));
    }
    for s in sprites {
        if !s.rect.iter().all(|v| v.is_finite()) || !(0.0..=256.0).contains(&s.rect[2]) || !(0.0..=256.0).contains(&s.rect[3]) {
            return Err(invalid("sprites", "finite boxes with width and height 0 to 256 points"));
        }
    }
    Ok(())
}

const OVERLAY_PRELUDE: &str = r"
@group(0) @binding(10) var sc_atlas: texture_2d<f32>;
fn sc_atlas_sample(cell: vec4<f32>, uv: vec2<f32>) -> vec4<f32> {
    let pixel = cell.xy + clamp(uv * cell.zw, vec2<f32>(0.5), max(vec2<f32>(0.5), cell.zw - vec2<f32>(0.5)));
    let colour = textureSampleLevel(sc_atlas, sc_clamp, pixel / vec2<f32>(textureDimensions(sc_atlas)), 0.0);
    return vec4<f32>(colour.rgb * colour.a, colour.a);
}
struct ScSpriteDraw { rect: vec4<f32>, index: u32, }
@group(0) @binding(9) var<uniform> sc_sprite: ScSpriteDraw;
struct ScSprite { rect: vec4<f32>, show: u32, clicks: u32, }
struct ScSpritePixel { uv: vec2<f32>, position: vec2<f32>, index: u32, }
struct ScEdge { rect: vec4<f32>, kind: u32, }
fn sc_edge(i: u32) -> ScEdge {
    if i >= min(sc.edge_count, 16u) { return ScEdge(vec4<f32>(0.0), 0u); }
    return ScEdge(sc.sc_edges[i], sc.sc_edge_kinds[i / 4u][i % 4u]);
}
fn sc_value(i: u32) -> f32 {
    if i >= 16u { return 0.0; }
    return sc.sc_values[i / 4u][i % 4u];
}
";

/// Compute path: `place` once per sprite into a storage buffer.
const OVERLAY_PLACE_COMPUTE: &str = r"
@group(1) @binding(0) var<storage, read_write> sc_sprites: array<ScSprite>;
@compute @workgroup_size(1)
fn sc_place_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = arrayLength(&sc_sprites) - 1u;
    if id.x < min(n, 4u) { sc_sprites[id.x] = place(id.x); }
    if id.x == n { sc_sprites[n] = ScSprite(vec4<f32>({idle}, 0.0, 0.0, 0.0), 0u, 0u); }
}
";

/// Render path: no compute and no storage buffers. One fragment per texel of an `Rgba32Uint`
/// target (`PLACE_TEXELS_PER_SPRITE` texels per sprite, see `pack_sprite`).
const OVERLAY_PLACE_RENDER: &str = r"
@vertex
fn sc_place_vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}
@fragment
fn sc_place_fragment(@builtin(position) at: vec4<f32>) -> @location(0) vec4<u32> {
    let texel = u32(at.x);
    let index = texel / 2u;
    var sprite = ScSprite(vec4<f32>(0.0), 0u, 0u);
    if index < 4u { sprite = place(index); }
    if index == 4u { sprite = ScSprite(vec4<f32>({idle}, 0.0, 0.0, 0.0), 0u, 0u); }
    if texel % 2u == 0u { return bitcast<vec4<u32>>(sprite.rect); }
    return vec4<u32>(sprite.show, sprite.clicks, 0u, 0u);
}
";

/// The binding of an overlay's `sc_depth`, after the sprite box (9) and the atlas (10).
pub const DEPTH_BINDING: u32 = 11;

/// The depth picture, declared only for an overlay whose manifest asks (`"depth": true`).
const OVERLAY_DEPTH_PRELUDE: &str = r"
@group(0) @binding(11) var sc_depth: texture_2d<f32>;
";

/// Texels of the depth picture each way for a view of `points` (width, height): one per 4 points,
/// rounded up, at least 1, and at most `max` (the graphics card's texture size). A 1920 by 1080
/// point view is 480 by 270.
pub fn depth_size(points: [f32; 2], max: u32) -> [u32; 2] {
    let side = |p: f32| if p.is_finite() && p > 0.0 { ((p / 4.0).ceil().min(f32::from(u16::MAX)) as u32).clamp(1, max.max(1)) } else { 1 };
    [side(points[0]), side(points[1])]
}

/// One texel of the depth picture. `depth` is the visible model's distance there, `None` where
/// there is no model (0); `near` and `far` are the nearest and farthest depth of this frame. The
/// nearest model point is 1 (1/255), the farthest 255 (1.0), the rest in between, so the picture
/// has no scale: the same part at any size gives the same bytes. A frame whose model is all at one
/// depth is all 1. The depth picture's last render pass in `viewport-gpu` does the same sum.
pub fn depth_byte(depth: Option<f32>, near: f32, far: f32) -> u8 {
    let Some(depth) = depth.filter(|d| d.is_finite()) else { return 0 };
    let span = far - near;
    let t = if span.is_finite() && span > 0.0 { ((depth - near) / span).clamp(0.0, 1.0) } else { 0.0 };
    1 + (t * 254.0 + 0.5) as u8
}

/// A whole frame's depth picture from each texel's depth (`None`: no model), normalised by its own
/// nearest and farthest depth. All zero when no texel has a model.
pub fn depth_bytes(depths: &[Option<f32>]) -> Vec<u8> {
    let seen = || depths.iter().flatten().copied().filter(|d| d.is_finite());
    let near = seen().fold(f32::INFINITY, f32::min);
    let far = seen().fold(f32::NEG_INFINITY, f32::max);
    depths.iter().map(|d| depth_byte(*d, near, far)).collect()
}

/// Frame values appended by `compile_with_frame` (or an overlay's `compile`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameValues {
    pub pointer: [f32; 2],
    pub clicks: u32,
    /// Primary held (bit 0); overlay input only.
    pub buttons: u32,
    pub reduced_motion: bool,
    pub activity: u32,
    /// Whether the open design has unsaved changes; overlays only.
    pub unsaved: u32,
    /// Minutes since the first unsaved change; zero when saved.
    pub unsaved_minutes: f32,
    /// The host UI outlines, topmost first, in points from the view's top left.
    pub edges: [[f32; 4]; MAX_EDGES],
    /// What each outline is: 0 docked panel, 1 floating bar, 2 open menu, 3 the view gizmo.
    pub edge_kinds: [u32; MAX_EDGES],
    /// How many of `edges` are listed (at most [`MAX_EDGES`]); overlays only.
    pub edge_count: u32,
    /// The plugin's values, in the order its manifest declares them (`sc_value`); overlays only.
    pub values: [f32; MAX_VALUES],
}

impl FrameValues {
    /// Extend the existing host buffer without changing any legacy offsets.
    pub fn uniforms(self, legacy: &[u8], kind: ShaderKind) -> Result<Vec<u8>> {
        if legacy.len() != HOST_UNIFORM_BYTES {
            return Err(invalid("shader uniforms", "requires 160 legacy bytes"));
        }
        let mut out = legacy.to_vec();
        let pointer = if matches!(kind, ShaderKind::Background | ShaderKind::Overlay) && self.pointer.iter().all(|v| v.is_finite()) {
            self.pointer
        } else {
            [-1.0; 2]
        };
        for value in pointer {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&if kind == ShaderKind::Overlay { self.clicks } else { 0 }.to_le_bytes());
        out.extend_from_slice(&(if self.reduced_motion { 1.0_f32 } else { 0.0_f32 }).to_le_bytes());
        let view = matches!(kind, ShaderKind::Background | ShaderKind::Overlay);
        out.extend_from_slice(&(if view { self.activity & 15 } else { 0 }).to_le_bytes());
        let listed = if kind == ShaderKind::Overlay { self.edge_count.min(MAX_EDGES as u32) as usize } else { 0 };
        out.extend_from_slice(&(listed as u32).to_le_bytes());
        let unsaved = kind == ShaderKind::Overlay && self.unsaved != 0;
        out.extend_from_slice(&u32::from(unsaved).to_le_bytes());
        let minutes = if unsaved && self.unsaved_minutes.is_finite() { self.unsaved_minutes.max(0.0) } else { 0.0 };
        out.extend_from_slice(&minutes.to_le_bytes());
        for (index, rect) in self.edges.into_iter().enumerate() {
            let rect = if index < listed && rect.iter().all(|v| v.is_finite()) { rect } else { [0.0; 4] };
            for value in rect {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        for (index, edge_kind) in self.edge_kinds.into_iter().enumerate() {
            let edge_kind = if edge_kind <= 4 { edge_kind } else { 3 };
            out.extend_from_slice(&(if index < listed { edge_kind } else { 0 }).to_le_bytes());
        }
        for value in self.values {
            let value = if kind == ShaderKind::Overlay && value.is_finite() { value.clamp(-VALUE_LIMIT, VALUE_LIMIT) } else { 0.0 };
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&(if kind == ShaderKind::Overlay { self.buttons & 1 } else { 0 }).to_le_bytes());
        out.extend_from_slice(&[0; 12]);
        Ok(out)
    }
}

/// Decode an atlas with strict encoded and decoded bounds before allocating pixels.
pub fn decode_atlas(bytes: &[u8]) -> std::result::Result<([u32; 2], Vec<u8>), String> {
    decode_atlas_within(bytes, MAX_TEXTURE_SIDE)
}

/// [`decode_atlas`] with the most pixels on a side given: the documented ceiling
/// ([`MAX_TEXTURE_SIDE`]) or less, as the graphics card allows.
pub fn decode_atlas_within(bytes: &[u8], side: u32) -> std::result::Result<([u32; 2], Vec<u8>), String> {
    use image::ImageDecoder;
    let side = side.clamp(1, MAX_TEXTURE_SIDE);
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("atlas exceeds 4 MiB".into());
    }
    let decoder = image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| format!("atlas is not a valid PNG: {e}"))?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w > side || h > side {
        return Err(format!("atlas must be at most {side} × {side} pixels"));
    }
    let rgba = image::DynamicImage::from_decoder(decoder).map_err(|e| format!("atlas PNG: {e}"))?.into_rgba8();
    Ok(([w, h], rgba.into_raw()))
}

/// Optional overlay palette binding (16 RGBA vectors).
pub const PALETTE_BINDING: u32 = 12;
pub const MASK_BINDING: u32 = 13;
const PALETTE_PRELUDE: &str = r"
@group(0) @binding(12) var<uniform> sc_coat_palette: array<vec4<f32>, 16>;
fn sc_palette(i: u32) -> vec4<f32> { return sc_coat_palette[min(i, 15u)]; }
";
const MASK_PRELUDE: &str = r"
@group(0) @binding(13) var sc_mask: texture_2d<f32>;
fn sc_mask_load(cell: vec4<f32>, uv: vec2<f32>) -> vec4<u32> {
    let pixel = cell.xy + clamp(uv * cell.zw, vec2<f32>(0.5), max(vec2<f32>(0.5), cell.zw - vec2<f32>(0.5)));
    return vec4<u32>(round(textureLoad(sc_mask, vec2<i32>(pixel), 0) * 255.0));
}
";

/// Decode mask IDs without resampling, checking the atlas dimensions first.
pub fn decode_mask(bytes: &[u8], atlas: [u32; 2], limit: u32) -> std::result::Result<([u32; 2], Vec<u8>), String> {
    let mask = decode_atlas_within(bytes, limit).map_err(|e| format!("mask: {e}"))?;
    if mask.0 != atlas {
        return Err("mask: dimensions must match atlas".into());
    }
    Ok(mask)
}
