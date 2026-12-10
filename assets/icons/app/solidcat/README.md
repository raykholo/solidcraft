# SolidCat app icon

The cat-ear cube, drawn for SolidCat. `solidcat-<size>.png` are made from the 512 px master with
ImageMagick (`magick icon-512.png -depth 8 -filter Lanczos -resize NxN PNG32:solidcat-N.png`; the 64 px
one is the hand-drawn 64 px file). `solidcat.ico` holds 16 to 256. `solidcat-64.rgba` is the 64 px
icon as raw straight-alpha RGBA, the window icon (`crates/ui-egui/src/edition.rs`).
