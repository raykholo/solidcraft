# Cat chases mouse

A local-only SolidCraft atlas overlay, above the grid and below host controls. The pointer
IS the mouse; no toy mouse is drawn. Choose the animated or still overlay in Preferences ›
Plugins. Day and night themes are independent. Never add remotes or push this repository.

The cat visits roughly every two minutes: walks in (sometimes to a spot beside a panel edge),
optionally plays, sits, then passes the time the way a cat does: it grooms (licks a front paw,
wipes its face), loafs with its paws tucked, stretches (front-down, then a rear leg), and gives
an occasional slow blink. Near the pointer it turns its ears toward it and flicks its tail. After
a long idle it curls up to sleep (tail over the nose), then gets up, stretches and leaves. It
stalks only a resting or slowly drifting pointer in empty bottom-strip view, wiggles, then
pounces beside it with a full half-sprite plus margin of clearance. Any host activity (held
button/drag, running tool, UI hover or model hover), an outside pointer or fast pointer
movement cancels play. While you work it settles and watches or naps. A plain click on its box
shoos it off screen (at a trot) until a later visit; host click qualification applies.

The walk is a real four-beat lateral-sequence cat walk (see `art/GAIT.md`): digitigrade legs
with a high hock, a low paw swing, hips and shoulders trading places, a steady head and a low
relaxed tail. Walk, trot (when it hurries) and stalk pick their frame from the distance
travelled and the sprite steps in whole frames, so planted paws never slide. The cat's walking
speed scales with the size setting.

Resting places use the bottom strip minus all host occupied rectangles with eight points
of clearance. Open panels are checked each frame: a displaced cat gets up and relocates.
If no spot fits, it passes through without resting. Still and OS reduced motion show only
a stationary first nap frame in free space, hiding when none fits.

Size defaults to 0.66 (walking art about 95–100 points long). This checkout previously
had no size slider; the added range is 0.25–1.5. Sprite bounds scale with the setting.

## Build and install

Run `bash build.sh` to package `dist/cat-chases-mouse.zip`, then install it in Preferences ›
Plugins. Requires desktop `themes@0.1`, `shaders@0.3`, atlas sampling, settings, and the
new `sc.activity`, `sc.occupied` and `sc.occupied_count` host inputs. The reference host
checkout may not yet implement those additions. Overlays do not appear in exports.

`art/atlas-layout.json` generates constants on every build (frame ranges, fps, and the gait
speeds and strides). The real `src/cat-atlas.png` is preserved: 2040×3465 RGBA, eight columns
of 255×165 pixels (170×110 points at 1.5×). Cells: walk 0–15, run (trot) 16–23, stalk 24–31,
pounce 32–43 (its wiggle included) plus the early push-off in 93, sit 44–55, loaf 56–66,
groom 67–75, stretch 76–83, nap 84–92, side walk 94–109, corner turn 110–113, the pointer ride (prototype, see below) 114–139, peer 140–142, duck 143–147, tail_up 148–151, peek 152–156, bat 157–160 (up-reach cocked, up-reach tap, side-swipe wound back, side-swipe through), watch 161–163 (sitting up, head follows something spinning), flick 164–166 (satisfied tail flick, eyes shut); slot 167 on is transparent. Art faces right and is mirrored to watch or move left. Original
drawing, CC0-1.0.

Climbing cells are ready for RFC 0015 amendment 5 edges; no shader here calls any edge API yet (the host has none).
`side` (94–109) is the walk cycle on a vertical edge: the same computed gait and stride as the walk, drawn
turned a quarter turn so the paws grip the edge line at x = 50 pt (the cat is to the right of the edge, head
down; mirror uv.x for an edge on the other side, uv.y for head up). `corner` (110–113) turns a top edge into a
side edge: arrive, look down, front paws over, hind paws at the corner; each cell has its own corner point
(`anchors_pt` in `atlas-layout.json`). Sitting on top of an edge reuses `sit`. The corner and side cells are
rendered by `side_walk` and `corner` in `art/make_cat.py`.

`src/make-placeholder-atlas.py --wgsl` emits layout constants without drawing.
Its optional placeholder output is `.lane/placeholder-atlas.png`, never the real atlas.
`art/make_cat.py OUTDIR` is the original art source; rebuilding the package never runs it.

Hole cells (study only, no shader uses them yet; scripts in `art/hole-study/`): `peer` (140–142) leans over an
edge, `duck` (143–147) is a head-first dive (nose turning down 8 to 66 degrees; drawn at rig scale 0.82, so use
`size_mult` 1.366), `tail_up` (148–151) is the tail alone swishing, `peek` (152–156) is head and shoulders with
both paws on the rim (rising, then a blink). In each the lowest point of the cat is the ground line y = 104;
the host sinks that line below the face and hides the cat where the model is nearer than the cat.

## Pointer ride (prototype art)

Cells 114–139 draw the cat hopping onto the pointer and riding it. They are drawn by `rig()` in
`art/make_cat.py`, one cat in its own body frame placed by an origin and an angle. Anchors are in
`art/atlas-layout.json`: `anchor_pt` is where the front paws hold the pointer (the sprite swings about it
while hanging), `org_pt` is each cell's body centre (the point that follows the hop arc and the fall),
`pivot_pt` and `feet_dy_pt` are the twist cells' turning point and its distance to the floor at landing.

- ride_notice 114–115: looks up at the pointer (head tilted, ears up), gathers (rump up, chest low).
- ride_hop 116–119: push-off, rising, apex with paws open, catch (paws closed on the pointer).
- ride_dangle 120–123: hanging by the front paws, head up: straight, hind legs to the belly side, to the back
  side, gritting a hard pull. The shader swings the whole sprite about the grip and picks the cell by the swing.
- ride_release 124: the grip slips (paws spread, mouth open, tail puffed).
- ride_twist 125–130: the righting twist in profile, on its back to feet down; the head turns first, then the
  chest and front legs, then the hind end; the last cell is the landing brace.
- ride_land 131–133: impact squash, recover, stand dazed.
- ride_shake 134–139: head and body whip left and right, ears flapping, then settle.

`python3 art/make_cat.py OUTDIR [name,name]` redraws only the named animations when OUTDIR already holds the
others.
