# Cat chases mouse

A local-only SolidCraft atlas overlay, above the grid, and below host controls. The pointer
IS the mouse; no toy mouse is drawn. Choose the animated or still overlay in Preferences ›
Plugins. Day and night themes are independent. Never add remotes or push this repository.

The cat visits roughly every two minutes: walks in (sometimes to a spot beside a panel edge),
optionally plays, sits, then passes the time the way a cat does: it grooms (licks a front paw,
wipes its face), loafs with its paws tucked, stretches (front-down, then a rear leg), and gives
an occasional slow blink. Near the pointer it turns its ears toward it and flicks its tail. After
a long idle it curls up to sleep (tail over the nose), then gets up, stretches, and leaves. It
stalks only a resting or slowly drifting pointer in empty bottom-strip view, wiggles, then
pounces beside it with a full half-sprite plus margin of clearance. Any host activity (held
button/drag, running tool, UI hover, or model hover), an outside pointer or fast pointer
movement cancels play. While you work it settles and watches or naps. A plain click on its box
shoos it off screen (at a trot) until a later visit; host click qualification applies.

The walk is a real four-beat lateral-sequence cat walk (see `art/GAIT.md`): digitigrade legs
with a high hock, a low paw swing, hips, and shoulders trading places, a steady head, and a low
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
Plugins. Requires desktop `themes@0.1`, `shaders@0.3`, atlas sampling, settings, and the host
inputs `sc.activity`, `sc.occupied` and `sc.occupied_count`, plus the newer ones named under
"New host inputs" below (RFC 0015 amendments 5 and 6). The reference host checkout may not yet
implement all of them. Overlays do not appear in exports. The packaged shaders have their comments
stripped (the host refuses a shader over 64 KiB); the sources in `src/` are the commented ones.

## New host inputs and what the cat does with them

Everything below is an "act": a behavior with its own timeline that takes the cat over for a while
(`src/cat-act.wgsl` has the shared parts) and then hands it back to the plain visit above. While an
act runs the plain visit is paused, and every act keeps clicks off (the box takes none). With
`sc.reduced_motion` set, no act starts, and a running one ends at once; the cat then shows only the
stationary nap frame as before. State grid: 16 x 17 texels (row 0 the machine, rows 1 to 16 the
hole scan).

| Act | Needs | What it does |
|---|---|---|
| Ride the pointer (`cat-ride.wgsl`) | `sc.pointer` and the state grid only | A visiting cat that sees the pointer rest, still, and in empty view, within a little over its own height above the floor, notices it, hops onto it, and hangs from its front paws, swinging as the pointer moves. A hard jiggle (a filtered pointer acceleration of 9000 pt/s², size-scaled) tears it loose; so does a button, a tool, UI, or the model under the pointer, the pointer leaving the view, or 20 s of hanging. It falls, turns upright in the air (the righting twist: the angle is driven to exactly 0 by 0.42 s and it never touches down before 0.46 s) and lands on its feet every time, shakes itself off, and sits. Once per visit. |
| Climb an edge (`cat-climb.wgsl`) | `sc.edge_count`, `sc_edge(i)` | A visit may start by climbing a panel, bar, or menu that reaches down to the bottom strip, menus, and bars first: it walks to the foot of the wall, climbs it (the `side` cells, head up), hops onto the top, walks to the middle, and sits there (groom, loaf, stretch), then walks to the end, turns the corner, climbs down the wall (head down) and steps off. An edge too low to climb is hopped onto and off. It grips 2 points inside the outline. If the edge goes away while the cat is on it, the cat drops to the floor, and sits. |
| Hide in a hole (`cat-hole.wgsl`) | `sc_depth` (manifest `"depth": true`) | Used only when the depth texture is bigger than 1 x 1. Scan units in the state grid look for a hole in the picture (no hole is ever named by the host): a pocket the top face does not cover. A visit may start with the cat appearing along the top face, walking to the rim, peering in, diving in head first, then, hidden by the model's own depth, a swishing tail, a peeking head, and a blink, and gone. |
| Visit the view gizmo (`cat-idle.wgsl`) | an edge of kind 3, `idle_turn()` (manifest `"idle_turn": true`) | After 5 minutes with the pointer unmoved and nothing held, running, or clicked, a cat that is out of sight walks in at the height of the gizmo, sits beside it, bats it,, and then sits, and watches while `idle_turn()` returns 20 (degrees a second, the host's own limit is 30). The host turns the view; on any input it puts the view back, `idle_turn()` drops to 0, the cat flicks its tail if it has time, and trots off. Once per idle spell. |
| Visit the cat tree (`cat-tree.wgsl`) | the `sc_value` values (amendment 6), `idle_turn()` | A SolidCraft cat-feature extension: the view navigator shows a small cat tree and gives the cat eight values (below). They replace the gizmo visit (same idle rule: five quiet minutes, once per spell) while they are not -1; with every slot -1 the old gizmo visit runs. The cat walks in at the height of the tree's plate, climbs the sisal post (`side` cells, head up), leaps to the condo's doorway (only if it faces the viewer) and curls up in it, head, and paws in the doorway circle (blinks now and then), leaps to the perch, naps there, steps to the toy, and bats it while `idle_turn()` returns 20; any input (pointer move, button, click, activity) or 45 s of batting ends it: the cat hops down to the plate and trots off. Clicks stay 0 throughout. With `sc.reduced_motion` there is no visit. The cat follows the perch and doorway every frame, so it keeps its place while the view turns. |

With `sc.edge_count` 0 and a 1 x 1 depth texture the cat does no climb, hole, or gizmo visit. The ride
needs none of the new inputs and stays. Up to that, the visit machine is the one it always was:
`tests/test_fallback.py` runs the shader at the commit before the acts against the current one over
100 scripted seconds, with the pointer out of the ride's reach, and the visit's four state texels
and the sprite box match frame for frame.

`art/atlas-layout.json` generates constants on every build (frame ranges, fps, and the gait
speeds and strides). The real `src/cat-atlas.png` is preserved: 2040×3795 RGBA, eight columns
of 255×165 pixels (170×110 points at 1.5×). Cells: walk 0–15, run (trot) 16–23, stalk 24–31,
pounce 32–43 (its wiggle included) plus the early push-off in 93, sit 44–55, loaf 56–66,
groom 67–75, stretch 76–83, nap 84–92, side walk 94–109, corner turn 110–113, the pointer ride (prototype, see below) 114–139, peer 140–142, duck 143–147, tail_up 148–151, peek 152–156, bat 157–160 (up-reach cocked, up-reach tap, side-swipe wound back, side-swipe through), watch 161–163 (sitting up, head follows something spinning), flick 164–166 (satisfied tail flick, eyes shut), eat 167–169 (head down at something small, chewing), happy 170–171 (slow blink, a smile), lookup 172–174 (sitting by a bowl: at the bowl, up, a glance up toward the pointer), treat 175–177 (a fish-shaped biscuit: falling, landed, half eaten) and bowl 178–180 (full, half, empty); slot 181 on is transparent. `src/icons/` holds five original 24×24 line icons for a cat group in the ribbon (treat, food bowl, shoo, call, cat settings); `art/treat-study/` makes the treat and bowl studies and the ribbon mock-up from the atlas and an app screenshot. Art faces right and is mirrored to watch or move left. Original
drawing, CC0-1.0.

Climbing cells are used by the climb act (see "New host inputs" above).
`side` (94–109) is the walk cycle on a vertical edge: the same computed gait and stride as the walk, drawn
turned a quarter turn so the paws grip the edge line at x = 50 pt (the cat is to the right of the edge, head
down; mirror uv.x for an edge on the other side, uv.y for head up). `corner` (110–113) turns a top edge into a
side edge: arrive, look down, front paws over, hind paws at the corner; each cell has its own corner point
(`anchors_pt` in `atlas-layout.json`). Sitting on top of an edge reuses `sit`. The corner and side cells are
rendered by `side_walk` and `corner` in `art/make_cat.py`.

`src/make-placeholder-atlas.py --wgsl` emits layout constants without drawing.
Its optional placeholder output is `.lane/placeholder-atlas.png`, never the real atlas.
`art/make_cat.py OUTDIR` is the original art source; rebuilding the package never runs it.

Hole cells (used by the hole act; the study's scripts are in `art/hole-study/`): `peer` (140–142) leans over an
edge, `duck` (143–147) is a head-first dive (nose turning down 8 to 66 degrees; drawn at rig scale 0.82, so use
`size_mult` 1.366), `tail_up` (148–151) is the tail alone swishing, `peek` (152–156) is head and shoulders with
both paws on the rim (rising, then a blink). In each the lowest point of the cat is the ground line y = 104;
the host sinks that line below the face and hides the cat where the model is nearer than the cat.

## The cat tree (art and host contract)

The host's navigator (SolidCraft with the `cat` feature) shows a tree: base 50 x 50 x 3 mm, a short sisal post (dia 11, z 3 to 14), a
cube condo (z 14 to 54) with a round doorway (r 7) centred at (0, -20, 28.9) on its front, a perch disc (top z 60) and
a hook nub under the perch rim, tip at (10.5, 0, 55.2). The cat reads eight values with `sc_value(i)`, in view
points, already projected with the navigator's camera, every one -1 while the tree is hidden, or off screen (then the
cat ignores the tree): 0 perch.x, 1 perch.y (centre of the perch's top face), 2 door.x, 3 door.y, 4 door_visible
(1 when the doorway faces the viewer), 5 hook.x, 6 hook.y, 7 zu (see below). Plugin manifest: `"sprites": 2`, the second
sprite is the toy.

Slot 7, `zu`, is view points per model millimetre along the screen-vertical (the projection of world Z; constant while
the view turns about the vertical). It places the post (foot at perch + 57 zu) and sets the cat's
scale. The cat works without it (it guesses zu from the perch-to-door distance, a poorer guess while the view turns),
but the host should send it: it is one number it already has.

Scale: on the tree the cat is drawn `0.27 * zu` view points per cell point (the default size draws 0.66): 0.38 at the 200
point navigator (zu 1.39) and 0.19 at the 100 point one, that is 0.57 and 0.28 of the default cat, so a napping cat
(about 100 cell points long) is about as long as the perch is wide.

The toy is a string and a small mouse hanging from the hook, drawn whenever the tree is there (cat away or not), as its own
sprite that never takes clicks: still, with a gentle sway; the cat's swat sets it swinging as a damped pendulum (the
ride's gravity and damping). State texel 11 holds its angle and angular velocity.

Cells 181 to 189 are the tree's: `nook` 181-183 (the cat curled up, seen through the doorway: head on crossed paws, eyes
open, half, shut; the shader clips it to a circle of 7 zu points at the doorway anchor, cell point 85,70), `tbat`
184-187 (a front-down crouch, the near forepaw cocked, swatting, through, ready), `toy` 188-189 (the mouse hanging, and
flung out; cell point 85,8 is the hook, the shader turns the cell about it). The post climb reuses `side` mirrored in y.
`python3 art/make_cat.py OUTDIR --append src/cat-atlas.png 181` draws only the new cells and appends them, so the
earlier cells stay byte for byte what they were (`tests/test_atlas_cells.py` checks it).

## Pointer ride (art)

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

## Checking the shaders

`bash tests/check-wgsl.sh` validates the shaders (and the packaged, comment-stripped copies) with naga against
a stand-in for the host's prelude (`tests/stub-prelude.wgsl`). The tests that run the real WGSL (state, place
and overlay passes) on a software Vulkan device are Python scripts over a small Rust harness; see
`tests/README.md`: `test_ride.py` (200 random shakes land upright, clicks stay off), `test_hole.py`,
`test_climb.py`, `test_idle.py` and `test_fallback.py`.

## Host values 8-14

Slot 14 enables independent behaviours: 1 stretches an idle, visible cat once within three
seconds of saving (slot 8); 2 faces a refusal (age in 9, view-point x/y in 10/11), holds
alert ears and a flicking tail, and briefly trots away if close, once per refusal within
four seconds; 4 watches the signed orbit speed in 12 while sitting or loafing, without
starting a walk; 8 leaves two pairs of faint, soft paw prints while walking, fading within
four seconds and hidden under occupied UI; 16 uses the local hour in 13 to nap sooner
between 22:00 and 06:00 and stay napping on the tree instead of batting the toy.

Mask zero retains the original behaviour. Reduced motion and the still overlay remain
stationary. Ages below zero mean no event; a falling age identifies a new save or refusal.
The animated shader uses four sprites (cat, toy, two print pairs), with event memory in
state texel 12 and the print ring in 13-14; the 16 by 17 grid is unchanged.
