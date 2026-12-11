# SolidCat coat v1: the contract both sides build to

Why: a member's family lost their cat. People will make SolidCat look like their own cat, with their own
Claude, from photos and a description. Everything a person reads about this must be gentle and plain.

## The coat file (JSON, UTF-8, at most 8 KiB)

```json
{
  "solidcat_coat": 1,
  "name": "Tabby",
  "fur": "#d9822b",
  "stripes": "#a85a1c",
  "belly": "#f6e7d2",
  "paws": "#f6e7d2",
  "blaze": null,
  "eyes": "#8fbf3f",
  "tail_tip": null,
  "ear_inner": "#f0a6a6",
  "markings": [
    { "shape": "patch", "region": "body", "at": [0.55, 0.3], "size": 0.25, "colour": "#3a2a20" }
  ]
}
```

- `solidcat_coat`: integer, must be 1. A larger number: "This coat needs a newer SolidCat".
- `name`: 1..40 printable characters.
- Colours: `"#rrggbb"` (case-insensitive). `stripes`, `blaze` and `tail_tip` may be `null`, meaning none
  (stripes and tail tip are painted as `fur`; no blaze means the face is `fur` with the usual muzzle
  painted as `belly`).
- `blaze`: a white-ish stripe up the face from the muzzle between the eyes (tuxedo, many bicolours).
- `markings`: 0..3 items. `shape`: `"patch"` (a soft round blob centred on `at`) or `"band"` (a stripe
  across the region at `at[0]`, `size` wide). `region`: `"head"`, `"body"`, `"legs"` or `"tail"`.
  `at`: [u, v], each 0..1, in that region's own box (u from the nose/front end to the back end, v from top
  to bottom), the same on every pose. `size`: 0.05..1. Markings paint over fur and stripes, under
  outlines, eyes, nose and ear inners.
- Unknown keys are an error (one line naming the key). Every error is ONE line a person can act on,
  e.g. `markings[1].colour: "#zzz" is not a colour like "#a85a1c"`.
- The default coat, `default.json`, lists today's orange cat's colours exactly, and drawing with it is
  pixel-identical to today's atlas.

## The shader side (sc-cat)

- `src/cat-mask.png`: same size and cell layout as `src/cat-atlas.png`. Per texel: which part it is
  (fur, stripe, belly/muzzle, paws, blaze area, eye iris, tail tip, ear inner, untouched: outline, pupil,
  nose, highlights, background) and the region (head, body, legs, tail) plus region-local u,v. It is
  read with `textureLoad` / nearest (never filtered: ids must not blend). Encoding is the sc-cat lane's
  choice; it is documented in `docs/coat-mask.md`.
- The overlay reads the coat from the palette uniform below with `sc_palette(i)`. Every atlas sample in
  every cat shader goes through one function `coat(colour, cell, uv)`. With the default palette it
  returns the sample unchanged, bit for bit.

## The palette uniform (host to shader)

A new overlay shader manifest field `"palette": true` and a mask field `"mask": "cat-mask.png"`.
The host binds 16 x vec4<f32> and the prelude adds `fn sc_palette(i: u32) -> vec4<f32>` and
`fn sc_mask_load(cell: vec4<f32>, uv: vec2<f32>) -> vec4<u32>` (texel of the mask at the same place
`sc_atlas_sample(cell, uv)` would read, no filtering). Colours are sRGB 0..1 in rgb, a = 1 when set and
a = 0 for null / unused.

| i | meaning |
|---|---|
| 0 | fur |
| 1 | stripes |
| 2 | belly |
| 3 | paws |
| 4 | blaze |
| 5 | eyes |
| 6 | tail_tip |
| 7 | ear_inner |
| 8, 9, 10 | markings[0..3] colour |
| 11, 12, 13 | markings[0..3] geometry: x = u, y = v, z = size, w = shape*4 + region (shape patch 0, band 1; region head 0, body 1, legs 2, tail 3); all 0 and colour a = 0 when absent |
| 14 | x = coat version (1), y = 1 when this is the default coat, z, w = 0 |
| 15 | reserved, 0 |

A plugin without `"palette": true` gets nothing new. A host that has no coat for the plugin fills the
default coat's values (so the cat is always drawn as today unless a person chose another coat).
