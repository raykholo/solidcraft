# Coat mask

The mask uses the atlas dimensions and unchanged cell positions. It is data, not a visible image. Read it with `sc_mask_load`, using nearest texels with no colour conversion or premultiplication.

RGBA bytes mean:

- R: low four bits: 0 untouched; 1 fur; 2 stripes; 3 belly or muzzle; 4 paws; 5 blaze area; 6 iris; 7 tail tip; 8 ear inner. A painted leg texel adds 16 where the body goes on beneath it.
- G: low two bits: 0 head; 1 body; 2 legs; 3 tail. Upper six bits: stripe-free relative form lightness, 0–63.
  On an untouched texel the outline owner goes in G instead: bit 2 set means bits 3–4 name the outline's region (0 head, 1 body, 2 legs, 3 tail), so the lean warp moves the outline with its own part. Bits 0, 1, and 7 are unchanged; they hold the fields described below.
- B: local u, 0–255, front to back.
- A: local v, 0–255, top to bottom. This is data even when zero.

The warped body needs to know two things the colour atlas cannot say. An
untouched texel inside the body's silhouette has G bit 7 set (as the added 16
does for painted leg texels), so the body fills in behind the legs up to its own
outline. An untouched texel next to a painted leg carries that leg's outline
coverage in A, at the body outline's weight. With chonk on, near legs are drawn
over the body; far legs and the leg outline go behind it. Far and near legs are
told apart by their atlas colour.

An untouched texel (R = 0) near the body or tail also carries the edge of the
Persian's long fur in B: 0 is far from it; otherwise the signed distance beyond
the fluffy edge is `3 - B/32` atlas pixels, and G is 1 for body fur or 3 for
tail fur. Only the Persian reads them; its tail is not warped by chonk. Where
chonk moves the belly, the Persian's fur moves with it and passes behind the legs.

The second render uses the same drawing calls, transforms, and clipping. It disables antialiasing and renders outlines as untouched. An outline texel takes the region of the paint it borders when its painted neighbours agree; otherwise the region of the stroke drawn there, or for antialiased fringe the nearest drawn stroke or fill within 2 px. Outlines with no painted texel within 4 px stay unlabelled. Where the tail is drawn across a paw, the small piece of leg it cuts off (under 40 px of paint, touching no body paint) is labelled tail, so the lean warp keeps it tucked under the tail. Each visible region's bounding box supplies its local coordinates; the cat faces right, so u increases leftward. The curved blaze is drawn in the head geometry before the muzzle and facial details, following every head transform. Tail tips are selected within their region. Props and highlights stay untouched. `python3 art/make_cat.py .lane --mask-only` generates only the mask; the ordinary art generation also writes it. Never regenerate the shipped colour atlas merely to update a mask.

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
Scottish Fold compresses the upper head toward the ear bases and shifts the
ears forward. Neither warp changes the cell dimensions or ground anchors.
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

`bash build.sh` runs `scripts/coat-golden.py` before packaging. Every coat JSON
(except the schema) is rendered and compared with `tests/golden/<coat>.png`.
The tolerance is two levels per RGBA channel; a failure names the pose and worst
pixel and writes an amplified red difference image under `.lane/coat-previews/`.
These are regression references, so review image changes before accepting them.
Refresh deliberately with `UPDATE_GOLDEN=1 bash build.sh`, then review the golden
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
