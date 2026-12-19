# How the cat walks

This is the gait the animation implements, written from how a domestic cat's limbs work. It is
original: no video frames, no other pet, or character sprites, no copied text.

## Footfall: four beats, always left to right around the body

A walking cat sets its feet down one at a time in a fixed order, the lateral sequence: left hind,
left fore, right hind, right fore. The beats are evenly spaced, a quarter of a cycle apart (phase
offsets 0, 0.25, 0.5, 0.75), so the sound is four even footfalls: step, step, step, step.

Each foot is on the ground for about 60 to 65 percent of the cycle (the duty factor; the animation
uses 0.62). Four evenly spaced feet each down for 62 percent means two or three feet are always
planted and the cat is never airborne. A foot spends the remaining 38 percent in the air, so at any
moment at most one or two feet are swinging.

## Digitigrade legs: the cat stands on its toes

The part that looks like a cat's "ankle" is not an ankle at all. A cat walks on its toes, and the
joints that look like a backward knee are the hock in the hind leg and the wrist (carpus) in the
foreleg. Both sit well above the ground:

- **Hind leg**: thigh forward and down to the knee, shin back, and down to a high hock, then the
  long foot bone (metatarsus) forward and down to the toes. The knee points forward and the hock
  points back, which gives the hind leg its zig-zag. The hock is the most visible joint on a walking
  cat from the side.
- **Foreleg**: the shoulder blade glides on the ribs, the upper arm drops back to the elbow, and the
  forearm runs nearly straight down to a wrist that sits a hand's width above the floor. In stance the
  foreleg is close to a straight pillar; the elbow points back.

## Swing: low and short, not a high step

When a foot leaves the ground the leg does not lift like a horse's. In the hind leg the knee and hock
fold a little and the foot trails just clear of the floor; in the foreleg the wrist flexes sharply, so
the paw curls back and up toward the forearm while the wrist itself barely rises. The paw clears the
ground by about a quarter of the leg's length (the animation peaks at about 5.5 of a 33 unit leg).
High knee lift reads as prancing; this is deliberately flat and quiet.

## Direct register

The hind paw lands almost exactly where the fore paw on the same side was just lifted from. The
animation picks the body length and stride so that the hind foot falls within a couple of points of
the previous fore print, rather than short of it, or well past it.

## Stance: the planted foot is still

While a foot is down it does not move relative to the ground. In the sprite cell, where the body is
fixed in the frame, a planted paw therefore slides backward at exactly the walking speed. Stride per
cycle divided by cycle time equals the ground speed the shader moves the cat at (42 pt/s at the default
size), and the shader picks the frame from the distance travelled and snaps the sprite to whole
frames, so no planted paw ever slides at any speed, size, or frame rate.

## Body: hips and shoulders trade places

The shoulder girdle and the pelvis each rise and fall twice a cycle, a little over one unit at cell
scale. Each girdle is highest when its own legs are in mid-stance (leg vertical, standing tallest) and
lowest as a foot lands. The two are half a bounce apart, so as the hips rise the shoulders sink; the
back dips and arches a hair and the spine flexes. (The side-to-side S-bend of the spine is invisible from
the side, so only the dip shows.)

## Head and tail

Cats stabilise the head. It bobs far less than the shoulders (about a third as much), is carried a
little ahead of them, held level-ish with the gaze forward.

The tail is a counterweight and a mood sign. A relaxed walking tail hangs low, level with, or slightly
below the back, with a slow S-wave that travels from base to tip: each point along it lags the one
before it, so the wave runs backward down the tail once per cycle. It is not upright; an upright tail
is a greeting.

## Other gaits

- **Trot**: when it hurries, the legs move in diagonal pairs (left hind with right fore, right hind with
  left fore). Each foot is down about 45 percent of the cycle, so there is a brief moment with the
  diagonals alternating and no overlap. The body bobs together, hips, and shoulders in step. Same rule
  against its own speed: planted paws still.
- **Stalk**: the same four-beat walk, much slower, and deeper: duty factor around 0.72 so three feet are
  nearly always down, hips, and chest lowered, shoulder blades riding up above the back, the head low and
  forward, small low steps, and the tail held low with only the tip twitching.

## Reference plates (public domain)

Eadweard Muybridge, *Animal Locomotion* (Philadelphia, 1887):

- Plate 716, "Cat; walking; change to galloping" (National Gallery of Art, object 220470).
- "Cat; trotting; change to galloping": numbered 718 by the National Gallery of Art (object 220471) and
  717 in the 1887 *Prospectus and catalogue of plates* (as cited by the Wellcome Collection); the
  catalogue number has not been reconciled.

These are the references for paw order and timing (lateral-sequence walk, diagonal-pair trot). The
plates are photographs, used only as a reference for the sequence; no frame is traced or copied, and no
frame from any modern animation is used. A frame-by-frame timing comparison against plate 716 has not
been done yet: the plate images were not available on the machine that drew this.

## Leg drawing

Each leg is drawn as one smoothly bending tapered tube: the knee/elbow and hock/wrist positions from the
leg solver are pulled 62% of the way toward the straight hip-to-paw line (`soften()` in make_cat.py), so
no joint shows as an angle. The paw (the planted point) never moves, so the no-slide rule is unchanged.

## Proportions

The legs are short and secondary: about 61% of the length of the first walk rig, so the body rides close to the
ground (leg length well under body depth), drawn a little darker and flatter than the body. The stride
is shorter and the cadence quicker (walk 16 frames at 32 fps) so the ground speed is unchanged and
planted paws still don't slide; the body's bob and the tail carry the motion.
