# Vendored: cat chases mouse

Source: the cat plugin raykholo/sc-cat, branch cat-next at cc7376f (chonk with continuous outlines, Persian, Scottish Fold, lion, and tiger with fur ruffs, manes, and plume tails; theme pointer) (`src/` and `art/`; `build.sh` output is identical to `dist/pkg/`).

The app compiles the package in `dist/pkg/` into every `cat` build (see
`crates/ui-egui/src/cat_overlay.rs`), so the web build needs no Python. `dist/pkg/` is generated
and committed.

Regenerate after changing anything in `src/` (needs python3 and zip):

    bash vendor/solidcat/build.sh

That rewrites `dist/pkg/` (the shipped WGSL is the generated atlas layout, `src/cat-space.wgsl`
and the shader, concatenated) and a throwaway `dist/cat-chases-mouse.zip`, which is not
committed. Commit the changed `dist/pkg/` files with the source.
