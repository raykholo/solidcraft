# Proposal: overlay palettes, agent pointers, and held buttons

This document proposes three inputs for the upstream overlays RFC. It records
working fork behaviour on solidcat-next separately from proposed generic APIs.
It changes no runtime code or defaults. The source contracts are translated into
generic overlay terms; application-specific appearance files and animation rules
are outside this API.

## 1. Overlay palette and mask

### Problem

A pointer-following overlay needs to change its colours without rebuilding its
atlas. A separate mask can identify material regions without blending their IDs.

### Manifest and shader surface

An overlay shader entry may contain `"palette": true` and `"mask": "regions.png"`.
The mask requires an atlas. Each option independently adds its own resource.
The host injects these exact declarations when requested:

```wgsl
@group(0) @binding(12)
var<uniform> sc_coat_palette: array<vec4<f32>, 16>;
fn sc_palette(i: u32) -> vec4<f32> {
    return sc_coat_palette[min(i, 15u)];
}

@group(0) @binding(13) var sc_mask: texture_2d<f32>;
fn sc_mask_load(cell: vec4<f32>, uv: vec2<f32>) -> vec4<u32> {
    let pixel = cell.xy + clamp(uv * cell.zw, vec2<f32>(0.5),
        max(vec2<f32>(0.5), cell.zw - vec2<f32>(0.5)));
    return vec4<u32>(round(textureLoad(sc_mask, vec2<i32>(pixel), 0) * 255.0));
}
```

The palette is a separate 256-byte uniform buffer. Entry `i` starts at byte
`16 * i`; its RGBA components occupy four consecutive 32-bit floats.
Colour RGB values are sRGB values in 0..1; alpha is 1 for a supplied colour and
0 for an absent entry. Application-defined metadata may use explicitly documented
slots. Slot meanings belong to the overlay's schema, rather than the generic API.
The historical WGSL resource name `sc_coat_palette` is retained for ABI precision;
plugin authors call `sc_palette`.

The mask is an RGBA8 unorm texture, with no sRGB conversion. It has no uniform
byte layout or sampler binding. The helper returns four integer channels in
0..255. `cell` is the atlas cell rectangle in texels; `uv` is cell-local.
Loads use mip level 0 without filtering. Region IDs and local coordinates are
encoded by the plugin, with the same cells as its atlas.

### Host behaviour, limits, and compatibility

Validate that the mask is a single lowercase `.png` filename and has exactly the
atlas dimensions. Apply existing texture decoding and device limits: the fork
caps texture sides at 8192 and encoded texture bytes at 16 MiB. Reject invalid
resources before GPU allocation. Keep IDs unchanged during upload.

The host supplies the companion overlay's colours, or its default palette when
no custom colours are selected. A generic host needs a documented per-plugin
palette provider and default; this proposal does not standardise an appearance
file format. The default must preserve the overlay's existing appearance.

Absent options add no palette or mask bindings and no corresponding helpers.
Older hosts must reject unsupported manifest fields clearly; plugins targeting
older hosts must omit them and retain an atlas-only variant.

### What the fork does today

- Manifest fields and validation: `crates/craft-plugin/src/shader.rs:138` and
  `crates/craft-plugin/src/shader.rs:238`.
- Exact helpers and mask dimension validation:
  `crates/craft-plugin/src/shader.rs:1262`.
- Unorm mask upload: `crates/ui-egui/src/plugin_overlay.rs:468`.
- Default palette upload: `crates/ui-egui/src/plugin_overlay.rs:510`.
  Selected palette upload: `crates/ui-egui/src/plugin_overlay.rs:1012`.
- Existing API description: `docs/plugin-shaders.md:686`.

## 2. Overlay as the agent pointer

### Problem

A pointer-following overlay and the host's agent arrow can duplicate the same
signal. An overlay should be able to represent the agent's exact target while
preserving the host's action timing and click feedback.

### Proposed API and exact frame layout

Propose an overlay manifest capability `"agent_pointer": true`. This field is
new upstream API design, not an existing fork manifest field. It makes the
overlay eligible for a host-selected pointer role. It grants no command authority.
The host offers replacement, follow-when-idle, and ordinary-pointer modes.
No default change is proposed upstream.

Reuse `@group(0) @binding(0) var<uniform> sc: ScHost` and its existing values;
no new binding is needed:

| WGSL input | Type | Byte offset | Meaning |
| --- | --- | --- | --- |
| `sc.pointer` | `vec2<f32>` | 160 | Routed pointer position in view-local physical pixels |
| `sc.clicks` | `u32` | 168 | Existing accepted sprite-click counter; not agent click phase |
| `sc.reduced_motion` | `f32` | 172 | Existing reduced-motion flag |
| `sc.sc_values` | `array<vec4<f32>, 4>` | 512 | Existing sixteen plugin values |
| `sc_value(14)` | `f32` | 568 | Behaviour mask for a participating overlay |

Reserve bit 64 of that mask for replacement-pointer behaviour and bit 128 for
agent click phase. Decode the float as `u32(sc_value(14))`. These bits are exact
integer values representable as floats. The generic capability must reserve
slot 14 explicitly and reject a conflicting plugin value schema. It must not
silently overwrite an ordinary plugin's values.

### Host behaviour and limits

An agent is active only when its pointer is enabled and positioned, and it is
busy or moved/clicked within two seconds. In replacement mode, route its position
to `sc.pointer` and set bit 64. Set bit 128 during a click stop and for 0.25 seconds
after an explicit agent click. Keep the host's ripple and command label.
Hide the host arrow only while a usable selected overlay provides the replacement;
restore the arrow on overlay failure or disablement.

In follow-when-idle mode the arrow remains visible. Route the agent position only after
three seconds without human movement, button activity, or scrolling. Human input
immediately restores the human pointer. This mode sets neither replacement bit.
Ordinary-pointer mode keeps existing routing. Synthetic events must not reset
the human idle timer or be mistaken for a human dragging the overlay.

The replacement overlay must place its hotspot exactly at the supplied position
without additional interpolation. Use the existing agent glide and execution
schedule. Suppress unrelated roaming while bit 64 is set; honour reduced motion
with a still representation at the hotspot. Clear the bits when the role ends.
Agent click phase is distinct from a held physical button in proposal 3.
The role changes presentation only; it must not execute commands or manufacture
sprite clicks. Host arbitration selects one replacement, never several.

### Compatibility and fork status

Overlays without the capability keep their current pointer and value semantics.
Older hosts need an ordinary-pointer variant without this manifest field.
The proposed capability and generic role arbitration remain upstream design work.

The fork selects the companion overlay by identity, rather than capability:
`crates/ui-egui/src/plugin_overlay.rs:966`. It converts the routed position into
physical pixels at `crates/ui-egui/src/plugin_overlay.rs:984`.
The behaviour constants are at `crates/ui-egui/src/cat_signals.rs:48`, and their
conditional insertion is at `crates/ui-egui/src/cat_signals.rs:262`.
Activity, click timing, physical input tracking, and idle routing are implemented
at `crates/ui-egui/src/agent_cursor.rs:194`.
Arrow suppression with overlay readiness fallback is at
`crates/ui-egui/src/agent_cursor.rs:683`. The fork's replacement preference is
application-specific; it is not an upstream default proposed here.

## 3. Held pointer buttons

### Problem

A click counter cannot tell a shader whether a drag continues. Interactive overlay
sprites need a current held state to grab and release their own simulated objects.

### Manifest and uniform surface

No manifest option or new binding is required. Append `buttons: u32` to `ScHost`
at group 0, binding 0. The exact WGSL-facing input is `sc.buttons`.

| Byte range | Contents |
| --- | --- |
| 0..575 | Existing frame fields, unchanged |
| 576..579 | `buttons: u32`, bit 0 = primary held |
| 580..591 | Twelve zero padding bytes |

The frame block is now 592 bytes, aligned to 16 bytes. Host encoding uses
little-endian 32-bit values. All other button bits are reserved and zero.

### Host behaviour, limits, and compatibility

Set bit 0 only while the primary button is down, the view is focused, and the
pointer is inside its rectangle. Clear it outside the view or on focus loss;
this is view-local state, not global mouse capture. Other shader kinds receive 0.
A shader implementing a grab must handle this clearing as release or cancellation.

`ScSprite.clicks` still controls accepted sprite presses, and `sc.clicks` still
counts them. An accepted sprite press retains input through drag and release so
camera navigation does not also act. Reading `sc.buttons` alone neither captures
input nor makes a sprite clickable. Simulation state remains in the overlay's
existing state grid; this adds no host physics or extra state allocation.

Existing shaders that do not read the field behave as before. Hosts upload the
larger buffer while preserving every older offset. A shader using `sc.buttons`
requires an updated host; provide a variant without held-state interaction for
older hosts. This is not a new field in the plugin's saved state.

### What the fork does today

- Frame size and offsets: `crates/craft-plugin/src/shader.rs:1051`.
- Generated WGSL field: `crates/craft-plugin/src/shader.rs:808`.
- Masked button encoding and padding: `crates/craft-plugin/src/shader.rs:1234`.
- Frame upload assignment: `crates/ui-egui/src/plugin_overlay.rs:1020`.
- Focus and rectangle gating in `held_buttons`:
  `crates/ui-egui/src/plugin_overlay.rs:1814`.
- Existing API description: `docs/plugin-shaders.md:696`.

## Host validation advice

Keep the overlay WGSL source limit at 64 KiB, measured in bytes before adding the
host prelude. The fork defines `MAX_SOURCE_BYTES` at
`crates/craft-plugin/src/shader.rs:26` and enforces it at
`crates/craft-plugin/src/shader.rs:780`. Splitting long expressions across lines
does not reduce that byte count.

Validate WGSL before activating an overlay and report errors without replacing a
working overlay. WGSL forbids assignment through a multi-component swizzle:
`position.xy = next` is invalid. Assign each component separately or replace the
whole vector, such as `position = vec4<f32>(next, position.zw)`. Helpers and
examples supplied by the host must follow that rule too.
