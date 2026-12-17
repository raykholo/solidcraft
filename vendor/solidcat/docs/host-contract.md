# Host contract

We read the following `sc_value` slots by index. The IDs in
[`src/plugin.json`](../src/plugin.json) declare their order; the shader reads are
listed below. Coordinates use view points. The x axis points rightward; the y axis points downward.

## Values

| Slot | Declared ID | Meaning and source |
|---|---|---|
| 0 | perch-x | Cat Tree perch top centre x. [cat-tree.wgsl](../src/cat-tree.wgsl), `tree_read`. |
| 1 | perch-y | Perch top centre y. [cat-tree.wgsl](../src/cat-tree.wgsl), `tree_read`. |
| 2 | door-x | Condo doorway centre x. [cat-tree.wgsl](../src/cat-tree.wgsl), `tree_read`. |
| 3 | door-y | Doorway centre y. [cat-tree.wgsl](../src/cat-tree.wgsl), `tree_read`. |
| 4 | door-faces | Greater than 0.5 when the doorway faces the viewer. [cat-tree.wgsl](../src/cat-tree.wgsl), `tree_read`. |
| 5 | hook-x | Toy hook x. [cat-tree.wgsl](../src/cat-tree.wgsl), `tree_read`. |
| 6 | hook-y | Toy hook y. [cat-tree.wgsl](../src/cat-tree.wgsl), `tree_read`. |
| 7 | zu | View points per model millimetre along projected world Z. At 0.01 or less, we estimate it from the perch-to-door distance; the result is clamped to 0.05–6. [cat-tree.wgsl](../src/cat-tree.wgsl), `tree_read`. |
| 8 | saved-age | Seconds since saving; negative means no event. A decrease exceeding 0.02 resets the consumed flag. [pointer-cat.wgsl](../src/pointer-cat.wgsl), event tracking. |
| 9 | refused-age | Seconds since a refused action; negative means no event. Uses the same reset rule as saved-age. [pointer-cat.wgsl](../src/pointer-cat.wgsl), event tracking. |
| 10 | refused-x | Refused action position x; must be nonnegative for a reaction. [pointer-cat.wgsl](../src/pointer-cat.wgsl), mode 14. |
| 11 | refused-y | Refused action position y; must be nonnegative for a reaction. [pointer-cat.wgsl](../src/pointer-cat.wgsl), mode 14. |
| 12 | orbit-spin | Signed spin: magnitude above 0.15 turns the seated cat toward the spin and selects its watching pose. [pointer-cat.wgsl](../src/pointer-cat.wgsl), `pose_at` and reaction selection. |
| 13 | local-hour | Local hour; night is 22:00 through before 06:00. [cat-space.wgsl](../src/cat-space.wgsl), `night_nap`. |
| 14 | save-nudge | Behaviour bit mask, despite the declared ID. Clamped to 0–511 and converted to an unsigned integer. [cat-space.wgsl](../src/cat-space.wgsl), `behaviour`. |
| 15 | action | A changed nonzero value triggers an action: positive pets the cat; negative feeds it. Change the value for another action. [pointer-cat.wgsl](../src/pointer-cat.wgsl), signal tracking and modes 16–17. |

For the tree, send -1 in slots 0–7 when hidden or off screen. All six anchor
coordinates must exceed 0.5 for the tree to be used. Valid anchors replace the
idle gizmo visit. See [cat-tree.wgsl](../src/cat-tree.wgsl), `tree_read`.

## Behaviour mask

Combine the desired bits in slot 14; zero disables these optional behaviours.
The bit test is in [cat-space.wgsl](../src/cat-space.wgsl), `behaviour`.

| Bit | Behaviour | Effect and source |
|---|---|---|
| 1 | Saved | A save less than three seconds old prompts a stretch once per event while resting and free to react. [pointer-cat.wgsl](../src/pointer-cat.wgsl), reaction selection and mode 12. |
| 2 | Refused | A refusal less than four seconds old makes the cat face its position, briefly retreat if close, and watch it. Once per event while free to react. [pointer-cat.wgsl](../src/pointer-cat.wgsl), mode 14. |
| 4 | Orbit | Watch signed orbit spin while seated. [pointer-cat.wgsl](../src/pointer-cat.wgsl), `pose_at`. |
| 8 | Paw prints | Leave temporary prints while walking on free ground; disabled with reduced motion. [pointer-cat.wgsl](../src/pointer-cat.wgsl), state texels 13–14 and print drawing. |
| 16 | Night nap | Encourage a nap after quiet at night and prolong the tree nap. [cat-space.wgsl](../src/cat-space.wgsl), `night_nap`; [pointer-cat.wgsl](../src/pointer-cat.wgsl), night nap selection; [cat-tree.wgsl](../src/cat-tree.wgsl), phase 5. |
| 32 | Save nudge | With a valid kind 4 edge, a cat with energy walks along the floor to the free place nearest below Save and waits there. Clear the bit or remove the edge to release it. [cat-climb.wgsl](../src/cat-climb.wgsl), `save_rect`; [pointer-cat.wgsl](../src/pointer-cat.wgsl), the walker. |
| 64 | Agent cat | The cat is the agent pointer: the host supplies the agent pointer as the overlay pointer, and the paw tip tracks it without lag. Reduced motion sits still at the pointer. Clearing the bit lands the cat at its current x before normal behaviour resumes. [cat-space.wgsl](../src/cat-space.wgsl), [pointer-cat.wgsl](../src/pointer-cat.wgsl). |
| 128 | Agent click | A paw tap while the agent pointer clicks, and for 0.25 seconds after an agent click. Only with bit 64. |
| 256 | Yarn ball | The yarn ball is out: the person throws it and the cat chases and bats it. The host clears it on "Put the yarn away" or after two minutes untouched. See Yarn input below. [cat-yarn.wgsl](../src/cat-yarn.wgsl). |

Chase (no new bit): the host supplies the agent pointer as the overlay pointer only after the person's own pointer has been idle for 3 seconds; any movement, press, or scroll from the person restores theirs at once.

## Edges

Supply `sc.edge_count` and `sc_edge(i)` records with `rect = [x, y, width, height]`
in view points. We inspect at most 16 edges. See
[cat-space.wgsl](../src/cat-space.wgsl), `cat_occupied_count` and `cat_occupied`.

| Kind | Host region | Use and source |
|---|---|---|
| 0 | Panel | Occupied region and possible climbing surface or ledge. [cat-space.wgsl](../src/cat-space.wgsl); [cat-climb.wgsl](../src/cat-climb.wgsl), `climb_start` and `roam_start`. |
| 1 | Bar | Occupied region; low obstacles can be hopped over. A bar along the bottom at least half as wide as the view is the floor. [cat-climb.wgsl](../src/cat-climb.wgsl), `floor_cross` and `roam_start`; [cat-space.wgsl](../src/cat-space.wgsl), `cat_y`. |
| 2 | Menu | Occupied region and possible climbing surface. The occasional climb prefers menus to bars and panels. [cat-climb.wgsl](../src/cat-climb.wgsl), `climb_start`. |
| 3 | Gizmo | Occupied obstacle for crossings and roaming; also the idle visit target when no tree is present. [cat-climb.wgsl](../src/cat-climb.wgsl), `floor_cross` and `roam_start`; [cat-act.wgsl](../src/cat-act.wgsl), `edge_gizmo`; [cat-idle.wgsl](../src/cat-idle.wgsl). |
| 4 | Save button | Positive width and height identify the first usable Save target when bit 32 is set. Excluded from ordinary climb and crossing candidates. [cat-climb.wgsl](../src/cat-climb.wgsl), `save_rect` and `climb_start`; [cat-space.wgsl](../src/cat-space.wgsl), `floor_obstacle`. |

Ledge paws stand at the rectangle's top y, rather than inside it:
[cat-climb.wgsl](../src/cat-climb.wgsl), `climb_draw`, and
[cat-act.wgsl](../src/cat-act.wgsl), `draw_stand`. The awake Save pose and the
nap tail tucked under the chin are drawn in
[art/make_cat.py](../art/make_cat.py), `look_up` and `curl_cat`.

## Yarn input

Behaviour mask bit 256 means the yarn is out; masks are clamped to 0..511.
The host toggles this bit from its card and menu, and clears it after two minutes
without interaction. `sc.buttons: u32`, beside `clicks` in the frame uniforms,
uses bit 0 for primary held. Sprite 3 takes clicks while yarn is visible.
The host must count these clicks as touches for its timeout.

State row 17 is reserved for yarn: columns 0 position/velocity, 1 previous pointer
and filtered velocity, 2 grabbed/opacity/unwind/bat cooldown, 3 clock/buttons.
Rows 1..16 retain the hole scan. The grid height is 18. Sprite 3 replaces the
second paw-print pair while visible. The cat and tree toy retain their own sprites.
The thread is drawn in the same rectangle. Existing pounce, bat, and watch atlas
poses remain available without duplicating cells.

## Palette slot 15: shape settings

These are palette fields, separate from the overlay parameter slots above.

| Field | Meaning |
|---|---|
| 15.x | Chonk, clamped to 0–1: lean at 0, today's cat at 0.3, and maximum at 1. |
| 15.y | Breed ID: house 0, Persian 1, and Scottish Fold 2. Unknown IDs use the house shape. |
| 15.z | Size multiplier, clamped to 0.5–2 (zero falls back to 1). The house preset uses 1. Set to 1 even for a lean house cat. |
| 15.w | Reserved, 0. |

The multiplier combines with `sc.settings.x`, the overlay Size setting clamped
to 0.25–1.5 (default 0.66), in both animated and still overlays.
When x and z are both zero, the shader uses chonk 0.3 and skips breed shaping
for old hosts.
Chonk changes body girth and belly sag within the existing cell; placement,
feet, head, ears, and tail length keep their original coordinates.
