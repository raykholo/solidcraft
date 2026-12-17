# sc-cat: the SolidCat cat plugin

![Default, tabby, tuxedo, calico, Persian, and Scottish Fold coats at default chonk](docs/img/coats.png)

A ginger cat that roams around the SolidCraft window while you work.

![SolidCat sees the pointer resting nearby, crouches, wiggles, and pounces](media/pounce.gif)

## What the cat does

The agent cat puts its paw at each agent stop and taps when the agent clicks.
Choose chase to keep the purple arrow: the cat follows it only after your pointer is idle for 3 seconds.

- **Around the window.** With energy above calm, the cat follows the pointer along the bottom and up panel sides or view edges to walk on ledges and beneath the ribbon, with its paws on the top edge. It hops over bars and the view gizmo. When the pointer rests it sits on the nearest reachable surface, occasionally wanders with a pace set by its energy, and waits for quiet before napping.
- **Passes the time like a cat.** It grooms (licks a paw, wipes its face), loafs with its paws tucked
  in, stretches front and back, and gives the occasional slow blink. After a long while it curls up
  to sleep with its tail tucked under its chin, then gets up, stretches, and wanders off.
- **Reminds you to save.** On a reminder from the host, it walks beneath Save. It sits awake and looks up at the button.
- **Notices the pointer.** Its ears turn toward the pointer and its tail flicks when it's close.
- **Plays, once a visit.** When the pointer rests low in an empty part of the view, the cat watches it
  for a moment, then either walks over and sits beside it, or crouches, wiggles, and pounces.
- **Now and then, a stalk.** Rarely, it stalks something only it can see, wiggles, and pounces on it.
- **Gets out of your way.** While you're working (dragging, using a tool, or hovering the model or a
  panel) it doesn't play; it settles down and watches, or naps. Click it and it trots off until its
  next visit.
- **Climbs and hides.** It climbs the edges of panels and menus, rides the pointer for a moment, and
  hides in holes in the model.
- **Visits the view navigator.** Left alone, it goes to the view navigator, and in SolidCat it plays
  on the Cat Tree there.
- **Pet it, feed it.** Pet and Feed in SolidCat reach this cat (it purrs and slow-blinks, or eats a
  treat), and the Cat energy setting (Calm, Playful, Zoomies, Chaos) changes how much it gets up to.
- **Respects reduced motion.** When the operating system asks for reduced motion, it shows a single
  sleeping pose and doesn't move.

It comes with a still version (one sleeping pose) and matching day and night themes. A size
setting (0.25 to 1.5, default 0.66) scales the cat; its walking speed scales with it.

| Walk over | Rare stalk |
|---|---|
| ![SolidCat watches the pointer, walks over, and sits beside it](media/walk-over.gif) | ![SolidCat stalks, wiggles, and pounces on nothing in particular](media/stalk-hunt.gif) |

The motion is still being tuned. These three GIFs were rendered by the plugin's shader harness: the
real shader and art with a scripted pointer, over a still picture of the view, not recorded from the
app.

## Requirements

SolidCat is an overlay: it draws over the model and grid, under all of SolidCraft's own controls,
and reads the pointer. That needs the plugin overlay API (`shaders@0.3`) proposed in
[tangency-labs/solidcraft#27798](https://github.com/tangency-labs/solidcraft/pull/27798). Until a
SolidCraft release includes it, SolidCraft will not load this plugin.

## Install

1. Build the package: `bash build.sh` (needs Python 3 and `zip`). It writes `dist/cat-chases-mouse.zip`.
2. In SolidCraft, open Preferences › Plugins and install `dist/cat-chases-mouse.zip`.
3. On SolidCat's card, choose the animated or still overlay, and the day or night theme if you like.

Overlays never appear in renders or exports.

## Chonk and breeds

In SolidCat, open **Preferences > Cat**. Use the chonk slider to go from lean
(0) through the original shape (0.3) to maximum chonk (1). Choose a preset in
**Cat coat**, or choose **From file…** for [your own coat](docs/your-own-cat.md).

Shipped coats: [Default](coats/default.json), [Tabby](coats/tabby.json), [Tuxedo](coats/tuxedo.json), [Calico](coats/calico.json), [Persian](coats/persian.json), and [Scottish Fold](coats/scottish-fold.json).

![Lean, original, and maximum chonk](docs/img/chonk.png)

See it moving: [lean](media/chonk-lean.gif), [original](media/chonk-default.gif),
and [maximum chonk](media/chonk-max.gif).

See [Chonk and warp pieces](docs/chonk.md) for the warp, leg layering, outline
ownership, and regression measurements.

| Persian: long fur and a fluffy tail | Scottish Fold: folded ears |
|---|---|
| ![Persian](docs/img/persian.png) | ![Scottish Fold](docs/img/scottish-fold.png) |
| [Animation](media/breed-persian.gif) | [Animation](media/breed-scottish-fold.gif) |

Plugin hosts set palette slot 15 to `(chonk, breed ID, size multiplier, 0)`.
Breed IDs are house 0, Persian 1, and Scottish Fold 2.
Unknown breed IDs use the house shape.
Use chonk 0–1 and size 0.5–2; send size 1 for a regular house cat, including a
lean one. The overlay's separate **Size** setting is 0.25–1.5 (default 0.66),
and multiplies the coat size. Both animated and still overlays use these inputs.
See the [host contract](docs/host-contract.md#palette-slot-15-shape-settings)
for old-host defaults.

## How it's made

All art is original and drawn by script: `art/make_cat.py` builds every frame from a simple vector
rig and packs them into `src/cat-atlas.png` (run `python3 art/make_cat.py OUT_DIR`; it needs
ImageMagick). The walk, trot, and stalk are computed from limb movement rather than posed by hand, so
a paw on the ground never slides. `art/GAIT.md` describes the gaits and cites the public-domain
reference photographs we checked them against. The shader (`src/pointer-cat.wgsl`, with its parts
in `src/cat-*.wgsl`) runs the cat's behavior and picks each frame.

Two design studies came before their cells and stay as reference. `art/hole-study/` finds a round hole in the model
from a depth texture alone (`synth_depth.py` makes a test depth image, `hole.py` finds the hole, `found.py` marks it),
the groundwork for the peer, duck, tail-up, and peek cells. `art/treat-study/` composites the treat and bowl cells on
an app screenshot (set `CANVAS` to one) and mocks up a cat group in the ribbon. Neither runs in the build.

The SolidCat app bundles this same package, built by `build.sh` from this source, as a built-in plugin: one
cat, the same one whether you install it in SolidCraft or open SolidCat.

## Host contract

We describe the shader inputs and optional host behaviours in [the host contract](docs/host-contract.md).

## License

MIT. See [LICENSE](LICENSE) and [ATTRIBUTION.md](ATTRIBUTION.md).

## The SolidCat app

[SolidCat](https://github.com/raykholo/solidcat) is a whole build of SolidCraft with this cat bundled as a
built-in plugin. It adds a Cat Tree navigator and a cat theme too. Try it in your browser:
**https://raykholo.github.io/solidcat/**

## What the cat does

SolidCat walks, rests, and plays beside your work. You can give it the colours of your own cat with a small coat file: [Your own cat](docs/your-own-cat.md).

Yarn play uses a draggable ball with a trailing thread; its harness recording is pending host input support.
