# Make a coat for my cat

Please look at my photos and description and make a SolidCat coat file. Be gentle and plain. Do not make jokes about my cat. Ask at most three brief questions when a detail matters. Ask kindly. Eye colour or the side of a patch may need clarification. Otherwise make a reasonable choice.

Return one UTF-8 JSON file named my-cat.json, at most 8 KiB. Use the required fields below. The only optional fields are breed and size:

- solidcat_coat: integer 1.
- name: 1–40 printable characters.
- fur, belly, paws, eyes, ear_inner: colours written as #rrggbb.
- stripes, blaze, tail_tip: #rrggbb or null. Null stripes and tail tip use fur. Null blaze leaves the usual belly-coloured muzzle. Blaze paints a stripe up the face between the eyes.
- markings: zero to three objects, each with exactly shape, region, at, size, and colour. Shape is patch (soft round blob) or band (stripe across the region). Region is head, body, legs, or tail. At is [u,v], each 0–1: u runs from nose/front to back and v runs from top to bottom in that region. Size is 0.05–1; bands use that width along u. Colour is #rrggbb. Markings cover fur and stripes below outlines and facial details. They appear the same on both sides; do not promise separate left and right markings.

- breed (optional): exactly house, persian, or scottish-fold. Omit it for house. Persian has long fur and a fluffy tail; Scottish Fold has folded ears.
- size (optional): a number from 0.5 to 2.0, inclusive; omit it for 1.0. A breed name alone does not increase size. This top-level field is separate from marking size.

Chonk is set with the slider in Preferences > Cat, not a JSON field. Every breed
supports 0–1 chonk, with the original shape at 0.3. Breed shaping combines with
chonk, and size scales the whole result by the overlay Size setting. See
[Your own cat](your-own-cat.md#complete-coat-examples) for complete JSON examples
of all five breeds and their size fields.

Here is a complete valid example:

```json
{
  "solidcat_coat": 1,
  "name": "Tabby",
  "fur": "#99663f",
  "stripes": "#503421",
  "belly": "#e9dccb",
  "paws": "#e9dccb",
  "blaze": null,
  "eyes": "#8fd06a",
  "tail_tip": null,
  "ear_inner": "#f2a3a3",
  "markings": []
}
```

Match the broad colours first. There are only three markings, so choose the patches that best help me recognise my cat. Do not claim the drawing will reproduce every detail.

If you can run commands in this repository, run `python3 scripts/check-coat.py my-cat.json`. If SolidCat is available, `solidcat --check-coat my-cat.json` also checks it. Correct any errors before returning the file. If you cannot check it, say so plainly.

Hand back the file with one sentence telling me to choose Preferences > Cat > Cat coat > From file… and open my-cat.json. My photos stay with me and my Claude; SolidCat only reads the coat file.
