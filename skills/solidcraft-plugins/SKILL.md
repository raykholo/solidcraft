---
name: solidcraft-plugins
description: Use when authoring, packaging or testing a SolidCraft command plugin or importer, including its manifest, permissions and execution budgets.
---

# Author a SolidCraft plugin

Read [Writing a plugin](../../docs/book/src/dev/plugins.md) for the tested Rust walkthrough,
[Plugins](../../docs/plugins.md) for packaging and importers, and
[the runtime reference](../../docs/plugin-runtime.md) for approval, permissions and limits.
Use the current [WIT](../../crates/craft-plugin/wit/plugin.wit) and generated command schemas
from `solidcraft-cli commands` or `engine.describe`. Keep plugin algorithms and packages outside
the SolidCraft host repository.

## Rust quickstart

Create a `cdylib` crate with `wit-bindgen` and copy the current WIT into its `wit` folder.
Generate the `command-plugin` world, implement the exported guest and export it:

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

## Manifest, budgets and consent

The package folder matches its `id` and holds `plugin.json` plus the named component.
Declare `commands@0.2`, exact command ids, entry schemas and only required permissions.
Folder names and command groups request access; only the user's grants authorize it.

For a large command list, declare `host_calls` in `runtime.limits`; omission keeps 256.
The guest compute deadline defaults to 5000 ms and excludes native host work. Raising the
request needs the user's `max_host_calls` or `max_deadline_ms` ceiling raised in Preferences
or the `--plugin-limits` file. Changing a request changes the content hash: inspect again
and obtain approval. Never treat an inspected hash as consent or retry automatically.
One successful run is one undo step; any refusal discards the transaction, even if caught.

## Check, test and package

Run `solidcraft-cli plugin check <package>` before execution. Put synthetic JSON cases in
the package's tests folder, then run `solidcraft-cli plugin test <package> --json --require-cases`.
Assert model measurements and failures, including default-ceiling refusal and an approved
raised ceiling for larger requests. An `over_ceiling` names host policy; `exhausted` names
the manifest budget. Follow each error's named limit instead of raising unrelated budgets.
Ship a zip containing the manifest and component, without source or tests. Review its
dry-run installation result before authorized installation or execution.

## View overlays

For a small pointer-aware sprite, use `shaders@0.3` and kind `overlay`. Read
[View overlays](../../docs/plugin-shaders.md#view-overlays-shaders03) for placement,
premultiplied colour, click routing, reduced motion and the pointer-dot example.
The person enables one overlay in Preferences > Plugins; a plugin cannot enable itself.

### Read-only view inputs

`sc.activity: u32` is a read-only bit set for overlays and backgrounds: 1 means a mouse button is held or a drag/orbit/pan is in progress; 2 means a tool or command is running; 4 means the pointer is over host UI rather than the bare view; 8 means the pointer is over the model, using the host's existing hover pick. No other input is passed.

`sc.occupied: array<vec4<f32>, 8>` and `sc.occupied_count: u32` are read-only host UI rectangles `(x, y, width, height)` in points relative to the view, at most eight, largest first. They come from measured host layout, including the floating view toolbar, view cube, History bar, overlapping panels and bars, and dialogs. They have no labels. Unused entries are zero. Collection is skipped when both view effects are off.

### Overlay sprite atlases

With `shaders@0.3`, only an overlay shader may declare `"atlas": "cat-atlas.png"`.
Ship that plain filename inside the package: PNG, at most 4 MiB and 2048 × 2048
pixels, checked at installation. Use `sc_atlas_sample(cell, uv)`, with
`cell = vec4<f32>(x, y, width, height)` in atlas pixels, for premultiplied
colour. Choose frames by state and position them with `place` in points.
The host binds a transparent pixel when no atlas is declared.
