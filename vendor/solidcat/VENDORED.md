# Vendored: cat chases mouse

Source: the cat plugin raykholo/sc-cat, b5aebf8 (the cat walks everywhere again; main at 38a1284 plus the yarn click fix and the new walk; house cats only: default, tabby, tuxedo, calico, Persian, and Scottish Fold, with chonk; theme pointer) (`src/`, `art/`, `coats/`, and `docs/`; `dist/pkg/` is what its `build.sh` writes with `CAT_DIST` set to this folder).

The app compiles the package in `dist/pkg/` into every `cat` build (see
`crates/ui-egui/src/cat_overlay.rs`). SolidCat's browser build is the exception for the two large
pictures, `cat-atlas.png` and `cat-mask.png`: they are files beside the page, and the program holds
their SHA-256 (`crates/ui-egui/src/cat_pictures.rs`), as lossless WebP made from these two. After a
change to either, make its WebP again as `crates/ui-egui/assets/cat/web-pictures.txt` says. `dist/pkg/` is generated and committed.

Regenerate from an sc-cat checkout at that commit (needs python3, zip, and ImageMagick), not here:

    CAT_DIST=<this repo>/vendor/solidcat/dist bash build.sh

That rewrites `dist/pkg/` (the shipped WGSL is the generated atlas layout, `src/cat-space.wgsl`
and the shader, concatenated) and a throwaway `dist/cat-chases-mouse.zip`, which is not
committed. Commit the changed `dist/pkg/` files with the source.

Where there are no compute shaders (a browser with WebGL2 alone), SolidCat draws a simpler cat
itself, from the same two pictures. `crates/ui-egui/src/cat_paint.rs` is `src/coat.wgsl` in Rust, and
`crates/ui-egui/src/cat_simple.rs` has the cells, the timing, and the floor of `src/pointer-cat.wgsl`,
`src/cat-idle.wgsl`, and `src/cat-space.wgsl`, and `crates/ui-egui/src/cat_yarn.rs` has the ball of
`src/cat-yarn.wgsl`: a change to one of those, or to `art/atlas-layout.json`, belongs there too.
