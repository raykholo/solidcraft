# Plugin navigators (`navigators@0.1`)

A package can add view navigators to SolidCraft: bodies drawn in place of the signed axes, with the
same snapshot the Custom navigator keeps (at most 10,000 triangles, its thinnest width at least a
fifth of its widest). A navigator is a file in the package's folder: a `solidcraft-navigator/1`
`.json` file, or a `.sc` design with the body to draw. A package with only navigators has no
runtime, runs no code and asks for nothing to grant, so on the Workshop it is a Theme.

## The manifest

`capabilities` must list `"navigators@0.1"`. Each entry of `navigators`:

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Lowercase letters, digits and `-`, unique in the package. The preference names it `plugin:<package-id>/<id>`. |
| `source` | yes | A file name in the package's folder (lowercase, no folders): a `.json` navigator file, or a `.sc` design. |
| `body` | with a `.sc` | The name of the body in the design to draw. |
| `views`, `anchors`, `texture` | no | As in the navigator file, for a `.sc` source. A `.json` file holds its own. |
| `offer` | no | `true` on at most one navigator: offer it when the package is first turned on. |

A package declares at most 8 navigators. A `.json` file is at most 1 MiB and a `.sc` design at most 16 MiB.

```json
{
  "id": "cat-tree-navigator",
  "name": "Cat tree navigator",
  "version": "1.0.0",
  "capabilities": ["navigators@0.1"],
  "navigators": [{"id": "cat-tree", "source": "cat-tree.sc", "body": "Cat tree", "offer": true}]
}
```

## The navigator file

```json
{
  "format": "solidcraft-navigator/1",
  "name": "Cat tree",
  "body": { "...": "the Custom navigator's snapshot, as Preferences keeps it" },
  "texture": "modeled",
  "views": {"12": {"look": [0, -1, 0], "up": [0, 0, 1]}},
  "anchors": {"perch": [0, 0, 1], "door": [0, -0.52, 0.16]}
}
```

| Field | Meaning |
|---|---|
| `format` | `solidcraft-navigator/1` |
| `name` | What the navigator list shows, at most 80 characters on one line. |
| `body` | The snapshot the Custom navigator stores, read by the same reader with the same limits. |
| `texture` | Optional: `modeled` (the default: the body's own colours) or `themed` (the theme's navigator colours). Choosing the navigator sets `navigator_texture` to it once; after that the person's own choice stands. |
| `views` | Optional. A face (by its number in the snapshot) mapped to `look`, the side a click on it looks from, and optionally `up`, which way is up on screen, both in the body's own axes. A face not listed looks straight at itself. A face the snapshot doesn't have refuses the navigator. |
| `anchors` | Optional, at most 16 named points in the body's own coordinates. Names are 1 to 32 lowercase letters, digits, `-` and `_`. They are kept and listed only. |

A `.sc` source is opened as File > Open reads any design, read once on a worker thread into the
snapshot the Custom navigator's picker makes for the named body, and read again only when the
package changes. Nothing in the design runs and nothing is saved back. Its list name is the body's.

`view.navigator_export {"body": "Body1", "name": "Cat tree", "path": "cat-tree.json"}` writes the
`.json` file from a body of the open design, with the same checks. The CLI and MCP run it too.

## What people see

- Preferences > Navigation > View navigator and the navigator's right-click menu list each available
  package navigator after Signed axes and Custom, by its `name`, with the package's name beside it.
- Choosing one draws it at once. The orbit and roll arrows, Home, the fit setting and a click on a
  face work as they do for Custom.
- `view.navigator {"style": "plugin:cat-tree-navigator/cat-tree"}` chooses it from a script; one that
  is not available is refused with an error.
- The package's card in Preferences > Plugins has a line "Navigators: <names>", and the install review
  lists them. A navigator that can't be read is not offered: the reason is in the log and on the
  card, and `solidcraft-cli plugin check` reports it.

## Offering a navigator

A navigator with `"offer": true` is offered once, the first time its package is turned on in a
window (installed there, or switched on in Preferences): a small panel shows it drawn as it would be,
with **Use this navigator** and **Not now**. Either way it is not offered again for that package, also
after updates, unless the package is removed and installed again. An install from the CLI, over MCP or
in a script never offers and never changes the navigator.

## When a navigator is not available

A chosen package navigator stays chosen while its package is on. When the package is turned off or
removed, or its file can't be read, the signed axes are drawn and the status bar says which navigator
is not available, once. Turning the package back on lists the navigator again; the signed axes stay
until the person chooses it. A saved `navigator_style` naming a package this SolidCraft doesn't have
loads as signed axes.

## Headless and the web

Navigators are drawn only in a window. In the CLI, over MCP and in tests nothing is drawn and nothing is
read until it is chosen; `view.navigator` still sets and reports the preference.

## Versions

`navigators@0.1` is additive: a host without it refuses the package with the usual "update SolidCraft
or the plugin" message. The manifest field is optional, so existing packages are unchanged.
