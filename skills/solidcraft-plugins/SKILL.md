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

## Quickstarts

For a Rust or TypeScript guest, read [the quickstarts](references/quickstarts.md).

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

## Live preview imports

A command entry's preview edits a disposable scratch design. With the approved `file`
command group it can use `component.insert_design`, `file.insert_step`, `file.insert_mesh`,
`file.insert_gerber`, `sketch.insert_dxf`, `sketch.insert_svg`, `canvas.insert`,
`pointcloud.insert`, and `parts.insert`. File paths must remain inside approved read
folders under the existing manifest and folder checks. Preview cannot write files or
run other grouped commands; a write grant does not change this. `plugin.preview` lets
an entry omit expensive detail. New folder consent is unavailable during preview.
