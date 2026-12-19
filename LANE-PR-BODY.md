# Plugins: share view navigators (navigators@0.1)

Implements RFC 0017 Amendment 1 (#29750).

A plugin package can carry view navigators, drawn in place of the signed axes and chosen like the Custom navigator. Data only: no code runs.

## What changes
- **Manifest.** Capability `navigators@0.1` and a `navigators` list (`id`, `source`, `body`, `views`, `anchors`, `texture`, `offer`). Limits: 8 navigators, 1 MiB `.json`, 16 MiB `.sc`, names up to 80 characters, 16 anchors named 1-32 of `a-z0-9-_`, at most one `offer`. A refused entry is not offered; the reason goes to the package log and to `plugin check`.
- **Reading.** `solidcraft-navigator/1` files and `.sc` sources use the Custom snapshot reader, now in the engine so install, `plugin check` and the window share it. A `.sc` source is read once on a worker thread and again only when the package changes.
- **Choosing.** Listed after Signed axes and Custom in Preferences > Navigation and the right-click menu. `view.navigator {"style":"plugin:<package>/<id>"}` chooses one, and refuses one that is not available. Choosing applies `texture` once; a click on a face in `views` looks along `look` with `up` up.
- **Fallback.** Package off, removed or unreadable: signed axes with one status-bar note. A profile naming a missing package loads as signed axes.
- **Offer.** A package with an `offer` asks once, only from the window (install or switch on). The command line, MCP and scripts never ask.
- **Export.** `view.navigator_export` writes a body as a navigator file (with input and output schemas; it never opens a dialog).
- **Card and review.** "Navigators: ..." on the plugin card and in the install review.
- Anchors are kept and listed only.

## Tests
The RFC's ten tests, in the craft-plugin, engine and UI test files; see the list in the issue.

## Docs
`docs/plugins.md`, `docs/plugin-navigators.md`, `docs/control-protocol.md`.

Changes a default: no.
