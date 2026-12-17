# Your own cat

SolidCat can wear the colours of your cat. If you are remembering a cat you have lost, you can take your time with this. A few photos and the details you remember are enough to begin.

Give [this prompt](make-my-cat.md) to your own Claude. Include photos and a description. It will make a small coat file. The photos stay with you and your Claude; SolidCat only reads the small coat file.

Check the file with `solidcat --check-coat my-cat.json`. Without the app, use `python3 scripts/check-coat.py my-cat.json` from this repository. Then choose **Preferences > Cat > Cat coat > From file…** and open it. You can change coats again whenever you want.

Shipped coats: [Default](../coats/default.json), [Tabby](../coats/tabby.json), [Tuxedo](../coats/tuxedo.json), [Calico](../coats/calico.json), [Persian](../coats/persian.json), and [Scottish Fold](../coats/scottish-fold.json).

These examples are starting points. The drawing keeps its shape and shading, so it may suggest your cat rather than reproduce every detail.

![Brown tabby](img/tabby.png)

![Black and white tuxedo](img/tuxedo.png)

![Calico](img/calico.png)

## Breed, size, and chonk

The optional `breed` field accepts exactly `"house"`, `"persian"`,
or `"scottish-fold"`. Omit it for the house cat.
Persian adds long fur and a fluffy tail; Scottish Fold folds the ears.

The optional top-level `size` is a number from 0.5 to 2.0, inclusive.
Omitting it gives a multiplier of 1.0. Choosing a breed name alone does not select a larger size.
This is separate from each marking's `size`, which remains 0.05–1.

Use the chonk slider in **Preferences > Cat** for lean (0), original (0.3),
or maximum chonk (1), or anything between. Chonk is a preference, not a coat
JSON field. It changes body girth and belly shape while keeping the feet and
placement anchors in place. Breed shaping is sampled before chonk, so every
breed can be lean or round. Size scales the whole cat and its movement anchors:
the coat multiplier is multiplied by the overlay Size setting (0.25–1.5,
default 0.66). For example, a size of 1.6 with the default overlay setting
gives a total scale of 1.056, at any chonk setting.

![Lean, original, and maximum chonk](img/chonk.png)

Compare [lean](../media/chonk-lean.gif), [original](../media/chonk-default.gif),
and [maximum chonk](../media/chonk-max.gif) in motion. The breed animations
below show walking, sitting, and loafing at chonk 0, 0.3, and 1.

## Complete coat examples

Save any example as `my-cat.json`, check it with the command above, and open
it through **Cat coat > From file…**. Change the colours to suit your cat.
All required colour and marking fields are included; `breed` and `size` are
optional additions to the same format.

### House

```json
{
  "solidcat_coat": 1,
  "name": "Default",
  "fur": "#f3a052",
  "stripes": "#c25f22",
  "belly": "#fff6ea",
  "paws": "#fff6ea",
  "blaze": null,
  "eyes": "#8fd06a",
  "tail_tip": null,
  "ear_inner": "#f2a3a3",
  "markings": [],
  "breed": "house",
  "size": 1.0
}
```

### Persian

![Persian](img/persian.png)

[See the animation](../media/breed-persian.gif).

```json
{
  "solidcat_coat": 1,
  "name": "Persian",
  "fur": "#eee4d8",
  "stripes": null,
  "belly": "#fff6ea",
  "paws": "#fff6ea",
  "blaze": null,
  "eyes": "#79b9cf",
  "tail_tip": null,
  "ear_inner": "#f2a3a3",
  "markings": [],
  "breed": "persian",
  "size": 1.0
}
```

### Scottish Fold

![Scottish Fold](img/scottish-fold.png)

[See the animation](../media/breed-scottish-fold.gif).

```json
{
  "solidcat_coat": 1,
  "name": "Scottish Fold",
  "fur": "#919ba8",
  "stripes": null,
  "belly": "#fff6ea",
  "paws": "#fff6ea",
  "blaze": null,
  "eyes": "#d6a448",
  "tail_tip": null,
  "ear_inner": "#f2a3a3",
  "markings": [],
  "breed": "scottish-fold",
  "size": 1.0
}
```
