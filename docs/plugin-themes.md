# Plugin themes (`themes@0.1`)

A plugin can add colour themes to SolidCraft's theme picker. A theme is a
`solidcraft-theme/1` file in the plugin's folder, the same format as an imported theme. The host
reads it with its own theme reader and lists it after the built-in themes, labelled with the
theme's `name`. A plugin with themes needs no runtime.

## The manifest

`capabilities` must list `"themes@0.1"`. Each entry of `themes`:

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Lowercase letters, digits and `-`, unique in the plugin. The preference names it `plugin:<plugin-id>/<id>`. |
| `source` | yes | A `.json` file name in the plugin's folder (lowercase, no folders). |

A plugin declares at most 8 themes. Each theme file is at most 64 KiB.

```json
{
  "id": "solid-glass",
  "name": "Solid Glass",
  "version": "1.0.0",
  "capabilities": ["themes@0.1"],
  "themes": [{"id": "solid-glass", "source": "solid-glass.json"}]
}
```

## The theme file

A theme file is a `solidcraft-theme/1` file: `"format": "solidcraft-theme/1"`, a `name`, a `base`
(`"dark"` or `"light"`), and the colours, radii and borders a theme sets. The format is described in
[the control protocol](control-protocol.md) (`theme_import`) and [the window reference](book/src/guide/window-reference.md#colour-themes). A
file the host's reader refuses is not offered.

## What people see

- The theme picker lists a plugin's themes after the built-in and imported ones, while the plugin is
  turned on.
- The plugin's card in Preferences > Plugins has a line "Themes: <names>".
- The install review lists the theme ids the package offers.

## When a theme is not available

A chosen plugin theme stays chosen while its plugin is on. When its plugin is turned off or removed,
or its file can't be read, the default theme is turned on and the status bar says which theme is not
available. The offer is read again only when a plugin is installed, removed or switched, so the
status line appears once.

Turning the plugin back on lists the theme again; the default theme stays on until the person
chooses the plugin theme again.

## Versions

`themes@0.1` is additive: a plugin with themes is refused by a host that lacks the capability, with
the usual "update SolidCraft or the plugin" message. The manifest fields are optional, so existing plugins are unchanged.

## Pointers and companion (first read by the 2026-12-11 theme-pointer release)

`solidcraft-theme/1` also accepts `pointer`, `agent_pointer` and `cat`.
Earlier readers ignore unknown top-level keys, so the format remains `/1`.
The common reader already permits 256 KiB, enough for two base64-encoded
32 KiB images and colour tables. Plugin JSON remains capped at 64 KiB because
plugin images live in separate files. Neither cap needs to grow. Each image must be a PNG of at most 64 × 64 pixels and 32 KiB.

- `pointer`: `{"image":"cursor.png","hotspot":[5,9],"size":32}`.
  All fields are required; size is an integer from 16 to 64 physical pixels.
  Only the default arrow is replaced; text, resize, and drag cursors remain native.
- `agent_pointer`: `{"image":"agent.png","hotspot":[0,0],"colour":"#8855cc"}`.
  Each field is optional. The colour accents command labels and click ripples.
  Missing image or colour keeps the existing purple arrow or accent respectively.
- Plugin images are plain filenames in the plugin folder. Imported and exported
  images use `data:image/png;base64,...`, making a shared theme self-contained.
- `cat` (builds with the `cat` feature): `{"coat":{...},"agent":"cat"}`.
  The coat is the same v1 object validated for Preferences and `--check-coat`.
  Agent accepts `cat`, `chase` or `ignore`. Stock builds ignore this block and log once.

A bad pointer or companion block is dropped with one log line; other blocks and
colours still load. Preferences > General > Pointer offers **From theme (default)**
and **System**. An explicit coat or agent choice takes precedence over the theme.
The default coat uses the theme coat, falling back to orange; the theme agent
choice falls back to `cat`. **Include my pointer and cat**, off by default,
includes these settings when exporting the current theme.

[Complete portable example](examples/theme-pointers.json).

In SolidCat, open Preferences > Appearance and choose **Cat Chases Mouse**
in the theme picker. This bundled warm cream and orange theme includes an
original mouse pointer with its hotspot at the nose, the cat agent, and the
default orange coat. New SolidCat profiles include the companion and night
naps; existing companion and night nap preferences remain yours to change.
