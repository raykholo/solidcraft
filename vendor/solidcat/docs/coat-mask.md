# Coat mask

The mask uses the atlas dimensions and unchanged cell positions. It is data, not a visible image. Read it with `sc_mask_load`, using nearest texels with no colour conversion or premultiplication.

RGBA bytes mean:

- R: low four bits: 0 untouched; 1 fur; 2 stripes; 3 belly or muzzle; 4 paws; 5 blaze area; 6 iris; 7 tail tip; 8 ear inner. A painted leg texel adds 16 where the body goes on beneath it.
- G: low two bits: 0 head; 1 body; 2 legs; 3 tail. Upper six bits: stripe-free relative form lightness, 0–63.
  On an untouched texel the outline owner goes in G instead: bit 2 set means bits 3–4 name the outline's region (0 head, 1 body, 2 legs, 3 tail), so the lean warp moves the outline with its own part. Bits 0, 1, and 7 are unchanged; they hold the fields described below. Bits 5–6 are zero on untouched texels, and bits 3–4 are zero without the outline flag. On painted texels bit 2 is part of lightness, not an outline flag.
- B: on painted texels, local u, 0–255, front to back.
- A: on painted texels, local v, 0–255, top to bottom. This is data even when zero.

The warped body needs to know two things the colour atlas cannot say. An
untouched texel inside the body's silhouette has G bit 7 set (as the added 16
does for painted leg texels), so the body fills in behind the legs up to its own
outline. An untouched texel next to a painted leg carries that leg's outline
coverage in A, at the body outline's weight. With chonk on, near legs are drawn
over the body; far legs and the leg outline go behind it. Far and near legs are
told apart by their atlas colour.

An untouched texel (R = 0) near the body or tail also carries the edge of the
Persian's long fur in B: 0 is far from it; otherwise the signed distance beyond
the fluffy edge is `3 - B/32` atlas pixels. G low two bits are 1 for body fur or 3 for
tail fur (mask with `G & 3`; outline ownership and body coverage may also be set). At the outer fur edge the distance can round to B = 0 while G low two bits still name body or tail. Thus B = 0 does not require G low two bits to be zero; untouched texels allow 0/1/3 there. The encoded nonzero distance range is −4.96875 to 2.96875 px. Only the Persian reads them; its tail is not warped by chonk. Where
chonk moves the belly, the Persian's fur moves with it and passes behind the legs.

The second render uses the same drawing calls, transforms, and clipping. It disables antialiasing and renders outlines as untouched. An outline texel takes the region of the paint it borders when its painted neighbours agree; otherwise the region of the stroke drawn there, or for antialiased fringe the nearest drawn stroke or fill within 2 px. Outlines with no painted texel within 4 px stay unlabelled, except head strokes
in the fully curled nap (whiskers), whose drawn owner keeps them attached to the face. Where the tail is drawn across a paw, the small piece of leg it cuts off (under 40 px of paint, touching the tail but no body paint) is labelled tail, so the lean warp keeps it tucked under the tail. The curled nap explicitly
labels its tucked rear paw with the tail; its forepaw with the chin resting on it. Each visible region's bounding box supplies its local coordinates; the cat faces right, so u increases leftward. The curved blaze is drawn in the head geometry before the muzzle and facial details, following every head transform. Tail tips are selected within their region. Props and highlights stay untouched. `python3 art/make_cat.py .lane --mask-only` generates only the mask; the ordinary art generation also writes it. Never regenerate the shipped colour atlas merely to update a mask. The standalone `treat` and `bowl` cells carry zero mask bytes throughout; their gradients and white ink must never become body paint, outline owners, or Persian fur.

The default coat bypasses all arithmetic. Coats with stripes retain the original colour scaling. Coats without stripes multiply the coat colour by the stripe-free form lightness stored in G. A second colour render with stripe ink removed supplies this lightness, including the underlying gradients, and shadows. White highlights therefore reach the coat colour, while shadows retain relative form shading. For coats with stripes, highlights are bounded below pure white, with a small lift for black fur. Markings use a smooth edge in local coordinates; band width is measured along u. The CPU mirror is `coat()` in `scripts/coat-preview.py`.

Chonk is applied before both atlas and coat-mask sampling. Palette slot 15.x
controls horizontal body girth and downward belly sag; 0.3 bypasses the warp.
Lean narrows horizontally while preserving all vertical leg joins; the tail is
warped with the lean body so that it stays attached. Belly sag
only applies above 0.3, so the lean belly cannot pull away from the legs.
The CPU mirror is `chonk_source()` in `scripts/coat-preview.py`; pass a third
argument (0–1) to select chonk. `scripts/chonk-media.py` checks every default
atlas cell at 0.3 and with old-host settings, then produces CPU preview GIFs
for walk, sit, loaf, groom, stretch, nap, and pounce. These previews do not replace host GPU harness checks.

Breed shape sampling precedes chonk sampling and uses the same region-local
mask coordinates in every animation. Slot 15.y selects house (0), Persian (1),
or Scottish Fold (2). Unknown IDs use house shape. The old-host sentinel forces house shape. House returns
the input UV without arithmetic. The Persian has no warp. After sampling, its fur edge
is drawn round the body and tail from the mask, and its frontal head and ruff
(atlas cells `persian_head`: eyes open, half, shut, mouth open) replace the
house head. `scripts/chonk-bounds.py` derives each cell's head position, turn,
size and eyes from the drawing (`head_anchors()` in `art/make_cat.py`).
Scottish Fold compresses the upper head toward the ear bases in the head rig's
rotated coordinates. Sideways and inverted poses fold with the head. Neither warp changes the cell dimensions or ground anchors.
Slot 15.z is applied by the host as a size multiplier.

Run `scripts/breed-media.py` to regenerate the breed stills and GIFs. The GIFs
show walk, sit, and loaf at chonk 0, 0.3, and 1. The placement mirrors accept
`--breed`; all breeds share the same placement geometry because their shape
changes stay inside the cell.

House identity was checked against chonk commit `1daa394`: 1,262,250 pixels
across walk, sit, nap, look_up, and loaf at all three chonk values, with both
omitted and explicit house breed, had zero differences. The build also checks
all atlas cells against direct atlas reads at default chonk and old-host settings.
These CPU checks do not replace host GPU rendering checks.

Reduced motion uses `src/cat-still.wgsl`: its overlay always samples `NAP.x + 2`
(atlas cell 86, the fully curled nap), independent of time. It calls the same
`coat_sample` as the animated overlay, including breed sampling, and chonk from
palette slot 15. Lean 0, grow 0.6, and grow 1 therefore use the same warp as
animated cell 86; 0.3 bypasses it. A zero slot 15.z disables the shader warp for
old hosts. For that sentinel the CPU mirror takes `amount=0, size=0`.
The regular `coat-preview.py` contact sheet samples the first nap cell (84),
so its nap column does not show the reduced motion frame. Use `frame()` with
cell 86 for the still cat; the outline regression checks this cell for every
coat at 0, 0.6, and 1.

`bash build.sh` runs `scripts/coat-golden.py` before packaging. Every coat JSON
(except the schema) is rendered and compared with `tests/golden/<coat>.png` at chonk 0.3, plus `<coat>-chonk-0.png` and
`<coat>-chonk-1.png` at the lean and maximum settings. Each uses the same first
frames of sit, walk, nap, look_up, and loaf. Each preview is rendered once and
reused for comparison or refresh. Up to six workers render the sheets, and
the default sheets still supply the documentation previews in `build.sh`.
The build passes `--reuse-previews` to the chonk and breed media scripts: they
extract matching first frames and breed stills from these freshly checked sheets,
then render the remaining animation frames. Standalone media runs render normally;
the independent all-cell identity checks always render normally.
The chonk 0 and 1 references were generated with the unchanged renderer and
assets from main at `5dca735`. Existing chonk 0.3 references were not refreshed.
`media/review/coat-chonk-goldens.png` shows sit crops for default, tabby, calico,
Persian, Scottish Fold, and tuxedo (rows), with main/current lean and main/current
maximum pairs (columns).
The tolerance is two levels per RGBA channel; a failure names the pose and worst
pixel and writes an amplified red difference image under `.lane/coat-previews/`.
These are regression references, so review image changes before accepting them.
Refresh deliberately with `python3 scripts/coat-golden.py --refresh`, then review the golden
and documentation image diffs together. The property checks still run on refresh.

Independent checks require exact default orange atlas pixels, blaze boundary
runs of at most 12 atlas pixels horizontally or vertically in each preview pose,
and unmarked calico fur within 12 channel levels of its configured colour.
Calico samples use near-full form lightness (60–63), excluding patches.
The stripe check covers every coat: the mean lightness limit is 0.025 without
stripes, and 0.35 with intentional stripes.

The preview records a SHA-256 of `src/coat.wgsl`. Any shader edit fails the gate
until a reviewer checks the CPU mirror and updates `COAT_WGSL_SHA256` in
`scripts/coat-preview.py`. Hashing the whole small shader is deliberately
conservative: it covers the bypass, sampling wrapper, and colour arithmetic
without maintaining a fragile WGSL parser. This is a review tripwire, rather
than a proof of numerical equivalence between GPU and CPU implementations.

The current mirror review corrected three sampling differences: breed coordinates
now enter chonk without intermediate rounding, atlas filtering precedes coat
colouring with a nearest mask, and tail shading measures the complete composed
warp displacement.
The Persian fur edge and head placement, ear folding, palette fallbacks, and old-host
bypasses were also checked. The CPU preview uses double precision and rounds to
8-bit output, so it remains a regression reference rather than a GPU oracle.

In the vertical `side` cycle, the legs use body ownership: their joins run
horizontally, so they must travel with the torso rather than the standing-leg
compositor. The mask generator retains their original leg locations while
seeding Persian fur, so this ownership does not grow fur around the paws.
The colour atlas and the shader stay unchanged.

For walk and run (cells 0–23), unused mask cells 211–214 retain a second,
complete body fur distance field below atlas y = 55. Painted leg bytes keep
all their original meanings. The Persian reads the extra field throughout
the lower body, so belly fur continues beneath the legs. Original leg paint
and brown leg outlines are composited over that silhouette; warped leg
fringes are cleared before the fur is drawn.
Samples are bytes packed across RGBA in cell order: index =
`(frame * 110 + y - 55) * 255 + x`; each cell holds 168300 bytes.
Only the Persian reads these reserved cells. The ordinary untouched fur field
continues to supply the back and tail.

Each packed byte uses the same distance encoding as B: zero means no field,
and nonzero means signed distance `3 - byte/32` pixels. Channels advance
R, G, B, A. Pixels then advance across a row and down the cell. There are
673200 sample bytes (24 frames × 110 rows × 255 columns); the remaining
unused bytes in cells 211–214 are zero. The one-pixel cell border is zero.
These four cells contain no material, region, outline, or leg-ring bytes.

Reserved cell 215 holds one RGBA texel per animation cell along its first row.
The bytes are the actual house head centre x and y in atlas pixels, rotation
in 256 steps per turn, and head scale in 1/64 atlas pixels per drawing unit.
Zero scale means no head. These anchors come from the drawing transforms;
they omit the Persian head offset and ground clamp. Fold sampling reads them
before chonk. Its inverse warp expands distances above local y = -6 by 2.5,
which compresses the visible ears while keeping their complete atlas outline.
This replaces the axis-aligned mask-v heuristic without changing any painted
mask bytes, outline owners, or house rendering. The shorter sampling function
frees shader bytes for the anchor lookup.

`tests/test_fold.py` renders every pose at chonk 0, 0.3, and 1, marks sampled
part-8 texels, and rejects unwarped ear ink above the head's ear base. Part 8
also labels mouth and tongue ink below that base. The Fold piece ratchet is
`tests/fold-warp-pieces.json`; the head-rig fix removes seven of the 190
previous frame/chonk piece entries and adds none. Review pairs in
`media/review/fold-ear-review.png` show sit, stretch, side, ride_dangle,
ride_twist, and duck, with before/after pairs at chonk 0, 0.3, and 1.
Only `scottish-fold.png`, `scottish-fold-chonk-0.png`, and
`scottish-fold-chonk-1.png` goldens are refreshed for the corrected ear outline.

In sit flick cells 53 and 54 the isolated paw is larger than the automatic
40-pixel sliver limit. The drawing explicitly assigns that paw to the tail,
including its outline; the tail root retains tail ownership at the haunch.
The sit/groom measurement drops from 19 to 17 rows for default and tuxedo,
and from 3 to 1 for Persian, with no new rows. Sit 45/47 at lean and all
15 existing groom rows remain. A split of tail texels over leg paint or below
the body was measured and rejected: it increased default/tuxedo to 47 rows
and Persian to 4. Raising the sliver limit to 200 for the flick frames left
all counts unchanged. No shader or colour atlas changes are needed.
The review sheet `media/review/tail-paw-sit-53.png` pairs before/after rows
at lean, default, and maximum, with default, tabby, calico, tuxedo, Persian,
and Scottish Fold in columns.
