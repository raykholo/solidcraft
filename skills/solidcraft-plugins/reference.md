# Plugin skill reference

Detail for [the plugins skill](SKILL.md): language quickstarts, read-only view inputs, and sprite atlases.

## Rust quickstart

Create a `cdylib` crate with `wit-bindgen` and copy the current WIT into its `wit` folder.
Generate the `command-plugin` world, implement the exported guest, and export it:

```rust
wit_bindgen::generate!({ path: "wit", world: "command-plugin" });
struct Plugin;
impl exports::craft::plugin::entry::Guest for Plugin {
    fn execute(_: String, _: String) -> Result<String, craft::plugin::types::PluginError> {
        craft::plugin::commands::run("solid.box", r#"{"length":20,"width":10,"height":3}"#)?;
        Ok("{}".into())
    }
}
export!(Plugin);
```

Build for `wasm32-unknown-unknown`, then wrap the module with `wasm-tools component new`.
Use the book's manifest and build steps; build no WASI dependency.

## TypeScript quickstart

Generate bindings with `jco types` from the same WIT. Compile this entry module to JavaScript:

```typescript
import { run } from 'craft:plugin/commands@0.2.0';
export const entry = {
  execute(_entry: string, _params: string): string {
    run('solid.box', JSON.stringify({ length: 20, width: 10, height: 3 }));
    return '{}';
  }
};
```

Use `jco componentize` with world `command-plugin` and the current WIT; disable its `stdio`,
`random`, `clocks`, `http` and `fetch-event` WASI features. Run the host's package check to
verify the resulting imports. The component contains its JavaScript engine; the host permits
no network imports.

## Read-only view inputs

### Unsaved design inputs

Overlays can read `sc.unsaved: u32` (1 while the open design has unsaved changes,
otherwise 0) and `sc.unsaved_minutes: f32` (minutes since the first unsaved change).
Saving or opening another design resets the clock. Saved designs report zero minutes.
These fields are unavailable to backgrounds and other shader kinds. They occupy bytes
184 and 188 in the frame uniform buffer, using the former padding; existing offsets
and the 576-byte buffer size stay the same.

`sc.activity: u32` is a read-only bit set for overlays and backgrounds: 1 means a mouse button is held or a drag/orbit/pan is in progress; 2 means a tool or command is running; 4 means the pointer is over host UI rather than the bare view; 8 means the pointer is over the model, using the host's existing hover pick. No other input is passed.

`sc.edge_count: u32` and `sc_edge(i)` (overlays only) give the outlines and kinds (0 docked panel, 1 floating bar, 2 open menu, 3 view gizmo) of up to 16 host panels, bars, menus, and the gizmo within 24 points of the view, topmost first, cut to the view grown by 24 points, never dialogs, or popups. An overlay may also draw on their 2-point frames and in the 24-point band outside them, never inside. A click on them goes to them; a click target that has been riding the pointer takes no clicks until the pointer leaves it. See `docs/plugin-shaders.md`.

## Overlay sprite atlases

With `shaders@0.3`, only an overlay shader may declare `"atlas": "cat-atlas.png"`.
Ship that plain filename inside the package: PNG, at most 4 MiB, and 8192 × 8192
pixels, checked at installation. Use `sc_atlas_sample(cell, uv)`, with
`cell = vec4<f32>(x, y, width, height)` in atlas pixels, for premultiplied
colour. Choose frames by state and position them with `place` in points.
The host binds a transparent pixel when no atlas is declared.

## Panel toolbar buttons

Declare docked panels through `runtime.ui` and return the same declarations from the
component's describe export. Both a `button` and each `toolbar` item may set `enabled` to
`true`, `false`, or a panel-data binding such as `{"bind": "/picked"}`. Omission keeps
existing buttons enabled. A binding enables the button only when its value is boolean
`true`; anything else disables it. Disabled buttons use
the host's disabled style and clicks run no entry. Set `/picked` with `ui.set-data` using
`flag(true)` or `flag(false)` as the selection changes. Set `min_host_version` to a host
that supports the field; older hosts refuse it. For typed declarations, use the current WIT's
`panel-plugin-v2` or `panel-dialog-plugin-v2` world. These add `ui-v2` and `ui-provider-v2`
within `craft:plugin@0.2`, preserving the original panel worlds and their compiled plugins.
Return matching declarations from `ui-provider-v2.describe`; its `enabled` field is an
`option<bindable-bool>` with `literal(bool)` and `bind(string)` cases.
