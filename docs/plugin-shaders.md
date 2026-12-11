# Plugin shaders: backgrounds, tints, and view overlays (`shaders@0.3`)

A plugin can draw the background behind the model in the 3D view: a sky, a picture that turns with
the camera, a pattern that moves. It ships a small WGSL fragment shader as text. SolidCraft checks the
shader when the plugin is installed and again when it is drawn, wraps it in its own entry points
and bindings, caps how long any pixel may loop, and compiles it for the graphics card. If anything
fails, the theme's own background stays and the status bar says why.

A shader plugin needs no WebAssembly component and runs no code on the CPU. It can also live in
the same plugin as commands (`commands@0.1`). [RFC 0015, amendment 1](rfcs/0015-plugin-ui-workspaces.md#amendment-1-shaders)
gives the design and the reasons for it.

## Using one

1. Install the plugin's `.zip` from Preferences › Plugins › Install plugin…, or with
   `plugin.install {"path": "dusk.zip"}`.
2. Turn it on under its plugin's card in Preferences › Plugins: each background the plugin offers
   has a switch there. One background is on at a time, so turning one on turns any other off.

The choice is the `background_shader` preference, `"<plugin-id>/<shader-id>"`, so a script or agent
sets it with `ui.prefs {"background_shader": "dusk/dusk"}`. `""` (the default) is none. Turning
the plugin off in Preferences › Plugins, or removing it, stops it being drawn.

The background is drawn over the theme's background and under the model, the grid and everything
else, like the Background picture preference. It is desktop only for now, as plugins are.

## Worked example 1: Dusk, a sky in the theme's colours

[`plugin-examples/dusk/`](plugin-examples/dusk/) holds two files.

`plugin.json`:

```json
{
  "id": "dusk",
  "name": "Dusk",
  "version": "1.0.0",
  "description": "A sky in the theme's colours behind the model, with a glow drifting along the horizon.",
  "capabilities": ["shaders@0.1"],
  "shaders": [
    {
      "id": "dusk",
      "name": "Dusk",
      "kind": "background",
      "source": "dusk.wgsl",
      "animated": true
    }
  ]
}
```

`dusk.wgsl`:

```wgsl
fn background(px: ScPixel) -> vec4<f32> {
    // How far above the horizon this pixel looks: -1 straight down, 1 straight up.
    let height = px.ray.z;
    let sky = mix(sc.bottom.rgb, sc.top.rgb, smoothstep(-0.2, 0.6, height));
    // A band of the theme's accent just above the horizon, moving round it once a minute.
    let heading = atan2(px.ray.y, px.ray.x);
    let drift = 0.5 + 0.5 * cos(heading - sc.time * 6.2831853 / 60.0);
    let offset = (height - 0.05) / 0.08;
    let band = exp(-offset * offset) * mix(0.15, 0.4, drift);
    return vec4<f32>(mix(sky, sc.accent.rgb, band), 1.0);
}
```

Zip the two files (at the top of the `.zip`, or in one folder) and install the `.zip`. The sky
uses the theme's view colours and accent, so it suits light and dark themes alike, and the horizon
tilts as you orbit because it follows the world's Z axis.

## Worked example 2: Panorama, a picture that turns with the view

[`plugin-examples/panorama/`](plugin-examples/panorama/) adds a texture. Put a 360° picture
(equirectangular, twice as wide as tall, horizon across the middle) beside the files as
`panorama.jpg`.

```json
"shaders": [
  {
    "id": "panorama",
    "name": "Panorama",
    "kind": "background",
    "source": "panorama.wgsl",
    "textures": [{"name": "picture", "file": "panorama.jpg"}]
  }
]
```

```wgsl
const TAU: f32 = 6.2831853;
const PI: f32 = 3.1415927;

fn background(px: ScPixel) -> vec4<f32> {
    let ray = px.ray;
    let uv = vec2<f32>(atan2(ray.y, ray.x) / TAU + 0.5, 0.5 - asin(clamp(ray.z, -1.0, 1.0)) / PI);
    // Pick the mip level by hand: where u wraps from 1 back to 0 the GPU's own choice is a tiny
    // level and draws a seam.
    let texels = f32(textureDimensions(picture, 0).y);
    let view = 2.0 * atan(length(sc.up.xyz));
    let level = max(log2(texels / PI * view / max(sc.size.y, 1.0)), 0.0);
    return vec4<f32>(textureSampleLevel(picture, sc_repeat, uv, level).rgb, 1.0);
}
```

The texture's `name` is the name the shader uses. The host loads the picture, scales it down to at
most 8192 pixels on a side (or the graphics card's limit), and builds its mipmaps.

## The manifest

`capabilities` must list `"shaders@0.3"` for overlays, or `"shaders@0.2"` for earlier kinds (or `"shaders@0.1"`, for backgrounds with no settings, chosen
pictures or state grid, as before). Each entry of `shaders`:

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Lowercase letters, digits and `-`, unique in the plugin. The preference names it `<plugin-id>/<id>`. |
| `name` | yes | What people pick it by, 1 to 80 characters. |
| `kind` | yes | `"background"`, `"tint"`, `"panel"`, `"screen"` (0.2), or `"overlay"` (0.3). |
| `source` | yes | A `.wgsl` file name in the plugin's folder (lowercase, no folders). |
| `textures` | no | Up to 4 pictures: `{"name": "<wgsl name>", "file": "<file>.png"}` or `.jpg`, and/or `"choose": "<label>"` for a picture the person picks (see below). |
| `animated` | no | `true`: redrawn about 30 times a second while shown (10 behind another window), with `sc.time` running. `false` (the default): drawn again only when the view turns or resizes or the theme changes; `sc.time` is 0. Active overlays still refresh for pointer input. |
| `settings` | no | 0.2: up to 4 sliders on the plugin's card, `{"id", "name", "min", "max", "default"}`; the shader reads their values, in order, as `sc.settings.x` to `.w`. |
| `sprites` | overlays only | Required for overlays: 1 to 4 boxes. Refused on other kinds. |
| `idle_turn` | overlays only | `true` asks the host to turn the view while nobody is at the app, from the overlay's `fn idle_turn() -> f32` (see "Turning the view while idle"). Default `false`; refused on other kinds. |
| `depth` | no | Overlays only: `true` asks for `sc_depth`, a coarse picture of the model's depth (see "The shape of the model"). Refused on other kinds. |
| `state` | no | Backgrounds (0.2) and overlays (0.3): `{"width": w, "height": h}`, 1 to 1024 texels a side: a grid the shader keeps from frame to frame. Needs `animated: true`, and then a `fn state` (below). |

A plugin declares at most 8 shaders. A plugin with shaders and no `runtime` is fine.

### Pictures the person chooses

A texture with `choose` is picked by the person, not only shipped. The label (1 to 40 printable
characters) is shown on the plugin's card under the background's switch, with the picked file's
name (or "Default") and Choose… and Clear buttons:

```json
"textures": [{"name": "picture", "choose": "Picture", "file": "default.png"}]
```

`file` is optional for a chosen texture: it is the picture used until the person picks one, and
a chosen picture that cannot be read or decoded falls back to it, with one status line naming it. A texture needs `file`,
`choose`, or both. The pictures are kept in the preferences as `background_shader_pictures`
(`"plugin/shader/<texture name>"` to an absolute path, at most 64 entries, paths of at most 1024
characters), and `ui.prefs` sets them the same way, except from a request whose file access is
confined: the picture is read again on later frames, so such a request can only remove pictures.
A picture belongs to the texture's name, so reordering the textures in an update keeps each
picture with its texture. Choosing a picture loads the background again. Removing a plugin, or
deleting its folder, drops its pictures; turning it off keeps them.
A chosen picture needs `shaders@0.2`, and only a background's textures may be chosen.

## What a shader can use

Write one function:

```wgsl
fn background(px: ScPixel) -> vec4<f32>
```

It returns a colour with alpha. The host clamps it to 0..1 and blends it over the theme's
background on the screen's values, so alpha below 1 lets the theme show through as it does in any
picture editor.

**Colours are linear.** The theme colours in `sc` and every texture sample are linear light, not the
sRGB numbers you see in a colour picker, and the colour you return is linear too. The host converts
for the screen. To do maths on screen values, raise to `1.0 / 2.2` first and to `2.2` at the end.

`px: ScPixel`, the pixel being drawn:

| Field | Type | Meaning |
|---|---|---|
| `uv` | `vec2<f32>` | 0..1 across the view, from its top left. |
| `position` | `vec2<f32>` | Pixels from the view's top left. |
| `ray` | `vec3<f32>` | The direction this pixel looks along in world space (Z up), unit length. It turns with the camera and ignores zoom and pan. |

`sc: ScHost`, the host's uniforms:

| Field | Type | Meaning |
|---|---|---|
| `size` | `vec2<f32>` | The view's size in pixels. |
| `time` | `f32` | Seconds, for an animated shader (comes back to 0 each hour); 0 otherwise. |
| `scale` | `f32` | Pixels per point (the display's scaling). |
| `right`, `up`, `forward` | `vec4<f32>` | The camera's axes in world space (`.xyz`). `right` and `up` are scaled to half the view's width and height at distance 1; `px.ray` is `normalize(forward + x * right + y * up)`. |
| `top`, `bottom` | `vec4<f32>` | The theme's view background at its top and bottom. |
| `accent`, `text` | `vec4<f32>` | The theme's accent and text colours. |
| `dark` | `f32` | 1 for a dark view background, 0 for a light one. |
| `frame` | `f32` | 0.2, with a `state` grid: the step this frame, 0 on the first and after a reset; 0 without a grid. |
| `state_size` | `vec2<f32>` | 0.2: the `state` grid's size in texels; 0 without a grid. |
| `settings` | `vec4<f32>` | 0.2: the values of the shader's `settings` sliders, in order; 0 past the last. |

Samplers: `sc_clamp` (clamps at the edges) and `sc_repeat` (wraps), both linear with mipmaps.
Textures: each `textures` entry is a `texture_2d<f32>` by its `name`.

Constants, helper functions, structs and `var<private>` variables of your own are fine. Names
starting with `sc` and `Sc` belong to the host.

## Rules and limits

The host refuses a shader, at install and at draw time, that:

- is over 64 KiB, or is not UTF-8 WGSL that parses and validates;
- lacks the functions required by its kind;
- declares an entry point (`@vertex`, `@fragment`, `@compute`): the host supplies them;
- declares a binding or a `uniform`, `storage` or `workgroup` variable: it reads only `sc`, the two
  samplers and its own textures;
- declares an `override`, or needs a WGSL extension (`enable`);
- declares a function whose name starts with `sc_`: those names belong to the host.

Errors name the file and the line, for example
`invalid manifest field shaders.dusk: dusk.wgsl: line 3: ...`.

**Loops and calls.** Every pixel gets a budget of 1024, spent by each loop iteration and each
call of a function of your own, nested or not. A loop that reaches the cap ends as if its
condition had failed, and a call returns zero. Write loops with a fixed count that fits
(`for (var i = 0; i < 16; i++)`) and keep helper calls out of deep loops; an ordinary shader
spends well under 100. The cap bounds the work per pixel; it cannot promise that a slow
graphics card never resets. If the graphics device is lost while a plugin background is drawn,
SolidCraft turns the background off before it restarts and says so when it starts again.

**Sampling in a loop.** Use `textureSampleLevel` inside loops and in code that only some pixels
run. `textureSample` needs every neighbouring pixel to take the same path, which WGSL's uniformity
rules check and refuse there.

**Pictures.** `.png` or `.jpg`, at most 16 MiB each, 4 per shader; scaled down to 8192 pixels on a
side.

**When it fails.** A shader that this graphics card will not compile, a picture that does not
decode, or a plugin that is removed or turned off leaves the theme's background, writes one line in
the status bar ("Couldn't draw the background effect dusk/dusk: ...") and is not tried again until
the choice changes, the app restarts, or (when it was turned off) its plugin is turned on again.
Nothing is drawn halfway.

## A grid that remembers: `state`

A background that needs memory (drops that slide, trails that fade, anything that depends on the
last frame) asks for a grid with `"state"`. The host keeps two copies of the grid, both starting
zeroed, and every frame it runs your `fn state` over every texel:

```wgsl
fn state(px: ScStatePixel) -> vec4<f32>
```

`px.texel` is the texel's integer position (`vec2<u32>`, from the top left) and `px.uv` its centre,
0..1 across the grid. Read last frame's grid with `textureLoad(sc_state_prev, vec2<i32>(px.texel), 0)`
and return this frame's value (four floats, stored as half floats, not converted). `sc.frame` is
the step: 0 on the first frame and after a reset, counting up after that. `sc.state_size` is the
grid's size.

Then `background` reads the new grid with `textureLoad(sc_state, ...)`, the same way, and draws
from it. The order each frame is: step, then background, then the grids swap. Both grids are
cleared when the shader is chosen again or turned off and on, or when the graphics device is lost;
a resize of the view keeps them, since they are in grid coordinates.

`fn state` is budgeted like `background`: every loop and call
spends the same 1024 per pixel. With a grid, the names `sc_state` and `sc_state_prev` belong to the host, and a `"state"` without
`fn state` is refused. A shader with no `"state"` is unchanged: `fn state` and `sc_` names are its
own, and using `ScStatePixel` or `sc_state` without declaring them is refused with a note to add `"state"`.

The step runs once per frame the shader is drawn, so its speed depends on the frame rate (30 a
second in focus, 10 behind another window). Write the rules per frame, not per second, and use
`sc.time` for anything that must keep pace with the clock.

[`plugin-examples/trails/`](plugin-examples/trails/) is the smallest state shader: a spot circles
the view and leaves a trail that fades.

## Testing a shader

- `plugin.install {"path": "dusk.zip", "dry_run": true}` checks the package and compiles the
  shader without installing it; a refusal names the line.
- A test copy of SolidCraft started with `SOLIDCRAFT_SETTINGS_DIR` and `SOLIDCRAFT_RECOVERY_DIR`
  set to scratch folders tries a background without touching your own preferences.
- `wgsl-analyzer` or `naga` on the command line catch most mistakes before you zip; they will not
  know `ScPixel` and `sc` unless you paste the declarations from
  [`crates/craft-plugin/src/shader.rs`](../crates/craft-plugin/src/shader.rs) (`PRELUDE`) after
  your source.

## Tints

A shader of kind `tint` colours the ribbon's command icons, its button blocks and the panels each
frame. The host draws nothing of its own: with no tint switched on (`tint_shader`, empty by
default), they look as they always do and no shader runs. Each tint has a **Tint** switch on its
plugin's card; one tint is on at a time, and only while its plugin is.

```wgsl
fn tint(r: ScRegion) -> vec4<f32>
```

The host asks about every region it draws and calls `tint` once for each, in a compute shader (so
sample textures with `textureSampleLevel`):

| `ScRegion` field | Type | Meaning |
|---|---|---|
| `kind` | `u32` | `SC_ICON`, `SC_BUTTON` or `SC_PANEL`. |
| `rect` | `vec4<f32>` | Left, top, right, bottom, in points from the window's top left. |
| `position` | `vec2<f32>` | The point asked about: an icon's or button's centre, or a point on a panel's grid (at most 48 points apart, its corners included). |
| `base` | `vec4<f32>` | The region's own colour, linear: the theme's accent for an icon, the fill for a button or panel. |
| `enabled` | `f32` | 1 for an enabled control, less for a disabled one. |

`sc` is the same `ScHost`, with `size` the window's size in pixels and no camera (`right`, `up`
and `forward` are 0).

It returns a linear colour and how strongly it shows, alpha 0 to 1. Alpha 0 leaves the region as
it is. An **icon**'s coloured parts take the colour at that strength, keeping their shading, and its
whites and greys stay as they are; a **button** gets the colour filled over its block; a **panel**
gets it laid over its fill, blended smoothly between the points asked about, inside its corners.

The answers are read back for a later frame, so a tint follows a region a frame late; a region not
answered yet (just opened or scrolled) takes the nearest answer of its kind. At most 8192 regions
are asked about in a frame. An animated tint runs about 30 times a second; a still one runs when
what it colours moves or changes.

[`plugin-examples/accent-sweep`](plugin-examples/accent-sweep) sweeps a band of the theme's accent
across the icons and buttons, with its width and speed as settings.

## Panels

`"kind": "panel"` (`shaders@0.2`) draws the background of every see-through panel from what is
behind it: the 3D view and the panels under it, sharp and blurred. The app draws no look of its own
there, and with none chosen the panels draw as before. See [plugin panels](plugin-panels.md).

## Screens

`"kind": "screen"` (`shaders@0.2`, with `screen@0.1`) draws the picture of a plugin's live screen
on a face of the model: from each frame the plugin's runtime draws (a CRT look on a game), or alone
for a screen with no runtime (an animated pattern). The screen names it with `"shader"`; see
[live screens](plugins.md#a-screens-shader) for the manifest. The source defines one function:

```wgsl
fn screen(px: ScScreen) -> vec4<f32> {
    let rows = px.frame_size.y;
    let band = 0.75 + 0.25 * cos(px.uv.y * rows * 6.2831853);
    return vec4<f32>(sc_frame(px.uv).rgb * band, 1.0);
}
```

| Name | What it is |
|---|---|
| `px.uv` | 0 to 1 across the picture, from its top left. |
| `px.position` | In the picture's pixels from its top left. |
| `px.frame_size` | The frame's size in pixels; 1 x 1 for a screen drawn alone. |
| `sc_frame(uv)` | The frame at `uv`, linear colour, filtered between its pixels; transparent black outside it. |
| `sc_frame_texel(p)` | The frame's pixel `p` (`vec2<i32>`, 0, 0 top left) as it is; transparent black outside it. |
| `sc.size` | The picture's size in pixels: the frame's times the screen's `scale`. |
| `sc.time` | Seconds the screen has run (paused time doesn't count). |
| `sc.settings` | The shader's settings, as for a background. |

The colour returned is linear, straight alpha, and is shown as it is. The theme's colours, the
camera and `sc.scale` mean nothing to a screen (black, white, zero and 1). Textures, settings and
the loop budget work as for a background; a screen shader has no state grid and no chosen pictures.
The picture is drawn on the graphics card when the frame changes, when a setting changes, and
(`"animated": true`) at the screen's rate; it is read back for the face and for ray-traced renders.
[`plugin-examples/plasma`](plugin-examples/plasma) is a screen drawn by its shader alone.

## View overlays (`shaders@0.3`)

An `"overlay"` shader places 1 to 4 small sprites over the view. It is
drawn after the 3D view (model, grid, selection tint) and before every piece of host UI.
A sprite can cover the selection tint of faces under its box. Gizmos, dimensions,
selection boxes, panels, bars, menus, dialogs, tooltips, and the pointer stay above it.
Overlays never appear in renders, exported pictures, or prints. Overlays run on WebGL2 too: where
the graphics card has no compute shaders or storage buffers the host runs `place` in a render pass
instead, from the same WGSL (plugins change nothing). Plugins themselves are desktop only for now.

Declare `"shaders@0.3"` and `"sprites": 1` (up to 4) in the manifest. Other counts
are refused, as is `sprites` on any other kind. Write both functions:

```wgsl
fn place(i: u32) -> ScSprite
fn overlay(px: ScSpritePixel) -> vec4<f32>
```

`place` receives the sprite number, starting at 0. Return
`ScSprite(rect, show, clicks)`. `rect` is `vec4<f32>(left, top, width, height)`
in points from the view's top left. Width and height must each be 0 to 256.
Zero size is allowed and draws nothing. Coordinates must be finite; left and top may
be negative. `show` and `clicks` are `u32`: 0 means false, any other value means true.

`overlay` runs only inside visible, non-empty boxes. Return a linear, premultiplied
colour: multiply RGB by alpha before returning it. `px.uv` is local to the box,
0 to 1 from its top left. `px.position` is in physical view pixels from the view's
top left. `px.index` is the sprite number (`u32`).

Version 0.3 adds these host values:

| Value | Meaning |
|---|---|
| `sc.pointer` | `vec2<f32>`, physical view pixels, or (-1, -1) outside the view or while the window is unfocused. Only backgrounds and overlays expose it, while switched on. Divide by `sc.scale` to get points. |
| `sc.clicks` | `u32`, the overlay's click count, initially 0; wraps at the integer limit. Other kinds receive 0. |
| `sc.reduced_motion` | `f32`, 1 when the app's existing motion signal requests no motion, else 0. Available to every 0.3 kind. The host keeps running the shader; the shader must honour it. This is not a separate OS query. |

### Unsaved design inputs

Overlays can read `sc.unsaved: u32` (1 while the open design has unsaved changes,
otherwise 0) and `sc.unsaved_minutes: f32` (minutes since the first unsaved change).
Saving or opening another design resets the clock. Saved designs report zero minutes.
These fields are unavailable to backgrounds and other shader kinds. They occupy bytes
184 and 188 in the frame uniform buffer, using the former padding; existing offsets
and the 576-byte buffer size stay the same.

`sc.activity: u32` is a read-only bit set for overlays and backgrounds: 1 means a mouse button is held or a drag/orbit/pan is in progress; 2 means a tool or command is running; 4 means the pointer is over host UI rather than the bare view; 8 means the pointer is over the model, using the host's existing hover pick. No other input is passed.

### Edges (overlays only)

`sc.edge_count: u32` and `fn sc_edge(i: u32) -> ScEdge` tell an overlay where the host's panels,
floating bars, open menus, and the view gizmo are, so a character can walk along the top of a menu or
sit on a bar. `sc_edge` is declared by the host; a plugin cannot declare a function with that name.
Backgrounds and the other kinds get neither.

```wgsl
struct ScEdge {
    rect: vec4<f32>,  // left, top, width, height, in points from the view's top left
    kind: u32,        // 0 a docked panel, 1 a floating bar, 2 an open menu, 3 the view gizmo, 4 the Save button
}
```

- **What is listed.** Up to 16, topmost first, of the panels, floating bars, open menus (menu-bar
  menus, submenus, and context menus) and the view gizmo (the orientation axes and the buttons above
  them) that lie within 24 points of the view. Dialogs, tooltips, notices, combo drop-downs, and other
  popups are never listed. An edge has an outline and a kind: no title, contents, name, or id.
- **Cut rectangles.** Each rectangle is cut to the view grown by 24 points on every side, so a big
  panel's size beyond the view is not given away. For `i >= sc.edge_count`, `sc_edge(i)` is a zero
  rectangle and kind 0.
- **When.** Updated every frame from what the host painted in the previous frame. `sc.edge_count`
  is 0 while no overlay is switched on,, and in renders, and exports. It does not depend on reduced motion.
- **The band.** Besides the sprite boxes drawn under the host UI, an overlay may draw over each
  listed edge's frame (the outermost 2 points inside its outline) and in the band up to 24 points
  outside it, where the host draws its shadow. The host shades each box once and paints the same
  pixels again just after each panel, bar, menu, or gizmo, clipped to four strips around the inside:
  never the inside (more than 2 points inside the outline). Anything the host paints later (a menu
  opened over a panel, dialogs, tooltips, popups, the pointer) still covers it. The band adds no
  sprites, boxes, or pixels to shade,, and uses only render passes, and clip rectangles (no extra
  compute work or storage buffers).
- **Clicks.** A click on a panel, bar, or menu, its frame included, always goes to it, even where a
  sprite is drawn over the frame. A click in the band outside the frame is a click on the view, so
  the click-target rule below applies. A click target that has carried the pointer (over the last
  half second the pointer moved more than 16 points and stayed inside the box, which moved with it
  to within 4 points) takes no clicks until the pointer has left the box.

At most one sprite may have `clicks` set, including hidden sprites. A plain left
click in its visible box, while no tool,, or command is running, and the pointer is not over the model, adds 1 to
`sc.clicks` and picks nothing. The entire rectangle takes the click, including
transparent pixels. Drags, other buttons, modified clicks, and clicks during a tool
pass through as before. Hidden or empty boxes take no clicks. A click target following
the pointer can take plain clicks in empty view; switch clicks off while the
sprite follows the pointer. `sc.activity` bit 8 (the pointer is over the model)
is how an overlay keeps its click target off the model: switch clicks off while that bit is set.

Placement is read back a frame late, like tint answers; it may take longer while
the GPU readback is pending. Drawing and click routing use the last checked boxes.
Nothing is drawn or clicked before the first checked placement. All boxes are
checked together, including hidden ones. Nonfinite coordinates, negative or
oversized dimensions, or two click targets turn the whole overlay off with a status
line and clear its old click target. Boxes are refused, not clamped.

An overlay may name one shipped image with `"atlas": "cat-atlas.png"`.
Only overlays accept this field. Installation decodes the PNG and refuses missing,
invalid or oversized files: at most 4 MiB encoded and 8192 × 8192 pixels, or the graphics
card's largest picture if that is smaller (a card that cannot hold the atlas turns the overlay
off with a status line; the host never rescales it, since cells are in atlas pixels). The file
must be a plain package filename; paths and links outside the package are refused.

`sc_atlas: texture_2d<f32>` uses the linear `sc_clamp` sampler.
`sc_atlas_sample(cell, uv)` takes a cell `(x, y, width, height)` in atlas
pixels and UV coordinates inside that cell, returning premultiplied linear colour.
Samples clamp to cell texel centres to avoid neighbouring frames bleeding in.
Without an atlas the same binding holds a transparent 1 × 1 image.

```wgsl
fn overlay(px: ScSpritePixel) -> vec4<f32> {
    return sc_atlas_sample(vec4<f32>(0.0, 0.0, 64.0, 64.0), px.uv);
}
```

The shader chooses cells by state and positions sprites with `place`. Sprite boxes
remain in points: a 64-pixel cell can fill a 32-point box and stay crisp at 200 %.
The atlas counts alongside pictures and state grids towards the overlay's 256 MiB
GPU resource budget. Turning the plugin off or removing it frees the bindings;
after device loss the selected overlay reloads its package image.

The `state` grid works here too. It requires `animated: true` and `fn state`, as
for backgrounds. The host steps the grid, then places, and draws from the new grid.
Both grids start zeroed. A view resize keeps them; choosing the shader again or
turning it off and on resets them. `place`, `overlay` and `state` have the same
1024 loop/call budget as backgrounds. The usual source, texture, and graphics-card
checks apply. A failed load, build, or readback stops the overlay with a status line.
Device loss releases its resources; the overlay reloads on the replacement device.

Install the zip, then use the overlay switch on its card in **Preferences > Plugins**.
Only one overlay is on at a time. The `overlay_shader` preference is
`"<plugin>/<shader>"`, empty by default. A plugin cannot switch itself on.
Turning the plugin off or removing it stops its overlay. With none chosen,
nothing runs: no overlay pass and no pointer read for an overlay.

### Turning the view while idle

An overlay may ask for the view to turn slowly while nobody is using the app, so that, for
example, a character can bat the view gizmo, and set the view spinning. Set `"idle_turn": true` on
the overlay's manifest entry and define one more function:

```wgsl
fn idle_turn() -> f32  // degrees per second about the view's vertical axis; 0 for none
```

The function is required when the manifest asks (the plugin is refused without it) and is never
called when it does not. It is read back a frame late with the placement, the same way: the
answer comes from the last `place` frame, and is not part of the sprite check. It may read any
host value, including `sc.activity` and `sc.time`. It has the same loop and call budget as
`place`.

The host turns the view only while all of these hold:

- the person has switched on **Let it turn the view when I'm away** under the overlay's switch in
  **Preferences > Plugins** (`overlay_idle_turn`, off by default; the switch is shown only for an
  overlay that asks, once that overlay is on);
- the overlay's manifest asked with `"idle_turn": true`;
- nothing has been pressed, moved, scrolled, or touched in the app for 5 minutes;
- the window is in front;
- no tool, command, dialog, or menu is open;
- reduced motion is off;
- `idle_turn()` answered something other than 0.

The speed is clamped to 30 degrees per second (either direction; a non-finite answer counts as
0), and the turn stops by itself after 720 degrees, two full turns. The host turns the camera
about the view's vertical axis through its orbit centre, through the one camera path
(`navigation::handle`), as an orbit with the pointer would. The plugin never moves the camera.

When a turn begins the host saves the exact camera: position, target, up direction, projection and
zoom. On the first input of any kind, which includes a pointer move, a button, the wheel, a key,
text and a touch, it puts that camera back bit for bit, before it handles the input as usual.
A command run from anywhere (a script, the agent, the control channel) puts the camera back first
too, so renders, exports, and prints never see a turned view; nothing renders while the view is idle.
If something that allowed the turn stops holding (the window loses focus, a menu opens), the view is
put back at once and may turn again when it holds again. The turn never enters undo, never
marks the design changed and never changes a saved or named view.

### The shape of the model: `sc_depth`

So that a character can hide behind the part or walk along its outline, an overlay may ask for a
coarse depth picture of the model as it is on screen. It says nothing about what is a hole, a face
or an edge; the shader finds what it wants in the picture.

```wgsl
var sc_depth: texture_2d<f32>;  // 1 texel per 4 points of the view; 0 where there is no model,
                                // else 1/255..1 from the nearest to the farthest visible model point
```

- **Asking.** Only an `overlay` whose manifest entry has `"depth": true` declares `sc_depth` (binding
  11, group 0). Without it the name is not there, and a shader that uses it is refused with a line
  saying to add `"depth": true`.
- **The person's switch.** Under the overlay's own switch in Preferences > Plugins a second one reads
  "Let it see the shape of the model" (the `overlay_depth` preference, off by default). While it is
  off, every texel of `sc_depth` is 0 (it is a 1 by 1 zero picture) and the host makes no picture.
- **Size.** One texel per 4 by 4 points of the view, rounded up: a 1920 by 1080 point view gives
  480 by 270. Read it with `textureLoad` (texel coordinates) or `textureSampleLevel(sc_depth,
  sc_clamp, uv, 0.0)`. Point `p` of the view is texel `p / 4`, and the picture is at most one frame
  old.
- **Values.** 8 bits. 0 means no model: the background, the grid, sketches, other overlays and
  every hidden body. A model texel is 1 (1/255) for the nearest visible model point of this frame up
  to 255 (1.0) for the farthest, so the picture has no size, or scale: the same part at 1x and
  1000x, each zoomed to fit, gives the same bytes. Depth is the renderer's own (linear in an
  orthographic view, nonlinear in a perspective one). A frame whose model is all at one depth is all
  1s. It never holds colour, material, names, ids, edges, sketches, bodies hidden, or anything behind
  the nearest face.
- **Where it comes from.** The host draws the model's own opaque triangles depth-only at one pixel
  per texel after the view's frame, then reduces that with render passes (no compute shader, so the
  web build can do the same): the nearest sample in each texel, the frame's nearest, and farthest
  depth, and the bytes in an R8Unorm picture. The view's clipping section is honoured; its cap is
  not drawn.
- **Never elsewhere.** The picture exists only for the window's overlay while the switch is on. It is
  not made for renders, exported pictures, or prints, and the plugin's own code never receives it: the
  host binds it to the shader only,, and a shader's output is pixels, and its `state` grid, which stay
  on the graphics card.
- **Limits.** The picture follows the visible model, so a view that is not drawn (a hidden window)
  keeps its last one. On the web build a multisampled view cannot be read, so `sc_depth` stays 0
  there; the picture also needs render targets of two 32-bit floats (`EXT_color_buffer_float` on
  WebGL2).

```wgsl
// Draw only where the model is not in front of this pixel.
fn overlay(px: ScSpritePixel) -> vec4<f32> {
    let texel = vec2<i32>(px.position / (4.0 * sc.scale));
    let model = textureLoad(sc_depth, texel, 0).r;
    return select(vec4<f32>(1.0, 0.0, 0.0, 1.0), vec4<f32>(0.0), model > 0.0);
}
```

### Values a plugin's commands set (overlays only)

A shader reads the host's values, its pictures, its own state grid, and the settings sliders, which
only the person moves. Values let the plugin's commands tell the shader something: a button can say
that a treat was given. `fn sc_value(i: u32) -> f32` is the plugin's `i`-th declared value, and 0 for
any other `i` (past the sixteenth, or past the ones the manifest declares). `sc_value` is declared by
the host, only for overlays; a plugin cannot declare a function with that name, and backgrounds and
the other kinds do not have it.

```json
"capabilities": ["shaders@0.3"],
"values": [{"id": "treats"}, {"id": "bowl"}],
"entries": [
  {"name": "treat", "kind": "value", "label": "Give a treat", "value": "treats", "op": "add", "by": 1,
   "input_schema": {"type": "object", "x-solidcraft-icon": "icons/treat.svg"}},
  {"name": "fill", "kind": "value", "label": "Fill the food bowl", "value": "bowl", "op": "time",
   "input_schema": {"type": "object", "x-solidcraft-icon": "icons/bowl.svg"}}
]
```

- **Values.** Up to 16 per plugin, named in `"values"` (lowercase letters, digits, and dashes, each
  once), all 0 at the start of a session. Only that plugin's own overlays read them, in the order
  declared. The values are never given to the plugin's code.
- **Value entries.** `"kind": "value"` entries need no runtime. `"op": "set"` puts `by` in the value,
  `"add"` adds `by`, and `"time"` puts the app's clock in it, the same clock `sc.time` counts (seconds,
  back to 0 each hour; a shader that wants to know how long ago it was pressed must be `"animated"`,
  as `sc.time` stays 0 otherwise). `by` is needed by `set` and `add` (a finite number within plus or minus a
  million) and not allowed for `time`. A value entry takes no inputs: `input_schema` is an object
  schema without properties, there for its icon (`x-solidcraft-icon`). Names are distinct from the
  runtime's entries, and a plugin has at most 32 entries all together.
- **As commands.** A value entry is an ordinary plugin command, `<plugin>.<entry>`, with the `read`
  effect: it is placed in `slots` like any other entry, with its icon, a ribbon button, or a Plugins
  menu item, and it is callable by agents over MCP. It needs no command group and no approval,
  runs no plugin code and opens no dialog, so it is the same from the menu, a script and `engine.execute`.
- **From code.** A plugin with a runtime may add `"shaders.set-value"` to `runtime.commands` and
  call it from any entry: `{"plugin": "<its own id>", "id": "treats", "value": 3}`. It sets only its
  own values. A number that is not finite is refused; any finite number is kept clamped to plus or
  minus a million.
- **What they never touch.** Setting a value is not an edit: it never marks the design changed, never
  adds to undo and is never saved in the design or in preferences. Values last for the session and are 0 again
  when the app restarts,, or the plugin is turned off, or removed. A shader sees a change on the next
  frame; where a treat lands needs nothing new: read `sc.pointer` that frame, or use the middle of the
  view.
- **Layout.** The values are the last 64 bytes of the overlay's host buffer, which is 576 bytes
  (`ScHost.sc_values` at byte 512, after the edges); the 0.2 layout in the first 160 bytes and
  everything after it is unchanged. They need no compute shader of their own: the browser build has no overlays.

### Worked example: pointer dot

[`plugin-examples/pointer-dot/`](plugin-examples/pointer-dot/) contains two files.
Zip `plugin.json` and `dot.wgsl` together and install the zip. The manifest requests
`shaders@0.3`, kind `overlay` and one sprite. Its shader is:

```wgsl
// Boxes use points; the pointer uses physical view pixels.
fn place(i: u32) -> ScSprite {
    var centre = vec2<f32>(32.0, 32.0);
    let following = sc.reduced_motion == 0.0 && all(sc.pointer >= vec2<f32>(0.0));
    if following {
        centre = sc.pointer / sc.scale;
    }
    // Following the pointer would take plain clicks in empty view:
    // the dot accepts clicks only while it rests and the pointer is off the model.
    return ScSprite(vec4<f32>(centre - vec2<f32>(12.0), 24.0, 24.0), 1u, select(1u, 0u, following || (sc.activity & 8u) != 0u));
}

fn overlay(px: ScSpritePixel) -> vec4<f32> {
    let radius = length(px.uv - vec2<f32>(0.5));
    let alpha = 1.0 - smoothstep(0.42, 0.5, radius);
    let colour = select(sc.accent.rgb, sc.text.rgb, sc.clicks % 2u == 1u);
    return vec4<f32>(colour * alpha, alpha);
}
```

The dot follows the pointer. Outside the view, and with reduced motion, it rests at
(32, 32) points; only there does it take clicks, and each click switches it between
the theme's accent and text colours. Its transparent corners take clicks too.
No animation clock or state grid is needed: active overlays refresh for pointer input.

## Versions

`shaders@0.3` adds view overlays, their click counts, the optional idle view turn, an overlay's optional depth picture (`"depth": true`), and `sc_value` and the plugin's values. Overlays and backgrounds receive pointer and activity inputs, overlays also the edges of the host's panels, bars, menus, and gizmo; every kind receives reduced motion.
Earlier 0.1 and 0.2 packages keep their existing uniform layout and behaviour. Hosts without
0.3 refuse these packages with the existing unsupported-capability message.

`shaders@0.2` adds tints, panels, screens, settings, chosen pictures and state grids; `shaders@0.1` plugins install and draw as before.
`shaders@0.1` is version 0.1 of the capability. While it is 0.x, a later minor version may change
it, and SolidCraft then asks you to update the plugin rather than drawing it wrongly. The amendment
in RFC 0015 lists what is planned next (glass panel materials).

### Save reminder target

Edge kind `4` (`SAVE`) is the Save toolbar button. Unlike nearby panel edges,
its full rectangle is retained outside the view's usual 24-point edge band.
SolidCat records this target while its optional save reminder is due. Its host
behaviour mask in `sc_value(14)` then has bit 32 set; the bit is clear otherwise,
including during a Later snooze. The other behaviour bits stay as they are.
The host owns Save and Later actions; an overlay cannot save a document itself.
See [the proposal notes](plugin-api-notes/unsaved-and-save-edge.md).

### Overlay coats

Overlays may request `"palette": true` for `sc_palette(i: u32) -> vec4<f32>`
(binding 12, sixteen uniform RGBA vectors), and `"mask": "cat-mask.png"` for
`sc_mask_load(cell: vec4<f32>, uv: vec2<f32>) -> vec4<u32>` (binding 13).
The mask needs an atlas and must be a PNG of exactly the same dimensions.
Mask loads use the atlas texel coordinates without filtering or sRGB conversion.
Plugins without these fields retain their existing bindings and prelude.
See [the coat palette contract](plugin-api-notes/coat-palette.md) for the table.

### Held pointer buttons

Overlay shaders can read `sc.buttons: u32`: bit 0 is set while the primary
button is held over the focused view. It is zero for other shader kinds.
`sc.clicks` counts presses accepted by a click-taking sprite. Such a press
retains input through the drag and release, keeping camera navigation still.
The new field is appended at byte 576 (the frame buffer is now 592 bytes,
including alignment padding); all earlier uniform offsets stay unchanged.
