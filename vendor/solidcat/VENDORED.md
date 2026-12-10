# Vendored: cat chases mouse

Source: the `cat-chases-mouse` project at commit fb261f6, taken as a `git archive` export
(no history, no remotes).

The app compiles the package in `dist/pkg/` into the `sc3000` build (see
`crates/ui-egui/src/sc3000_cat.rs`), so the web build needs no Python. `dist/pkg/` is generated
and committed.

Regenerate after changing anything in `src/` (needs python3 and zip):

    bash vendor/solidcat/build.sh

That rewrites `dist/pkg/` (the shipped WGSL is the generated atlas layout, `src/cat-space.wgsl`
and the shader, concatenated) and a throwaway `dist/cat-chases-mouse.zip`, which is not
committed. Commit the changed `dist/pkg/` files with the source.
