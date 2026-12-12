# Your own cat

SolidCat can wear the colours of your cat. If you are remembering a cat you have lost, you can take your time with this. A few photos and the details you remember are enough to begin.

Give [this prompt](make-my-cat.md) to your own Claude. Include photos and a description. It will make a small coat file. The photos stay with you and your Claude; SolidCat only reads the small coat file.

Check the file with `solidcat --check-coat my-cat.json`. Without the app, use `python3 scripts/check-coat.py my-cat.json` from this repository. Then choose **Preferences > Cat > Cat coat > From file…** and open it. You can change coats again whenever you want.

These examples are starting points. The drawing keeps its shape and shading, so it may suggest your cat rather than reproduce every detail.

![Brown tabby](img/tabby.png)

![Black and white tuxedo](img/tuxedo.png)

![Calico](img/calico.png)

Choose a shape with optional `"breed": "persian"` for long fur or
`"breed": "scottish-fold"` for folded ears; leaving it out keeps the house cat.
Both shapes follow the Chonkiness setting. Optional `"size"` ranges from 0.5
to 2.0, with a default of 1.0; the host applies it to the overlay size.

![Persian](img/persian.png)

![Scottish Fold](img/scottish-fold.png)
