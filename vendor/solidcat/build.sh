#!/bin/bash
# Package the shipped atlas and generate shader constants from the artist's layout.
set -euo pipefail
cd "$(dirname "$0")"
rm -rf dist/pkg && mkdir -p dist/pkg
python3 src/make-placeholder-atlas.py --wgsl > dist/pkg/atlas-layout.wgsl
# The animated cat is the visit machine plus its acts; the still cat needs only the shared helpers.  Comments
# and indentation are stripped from the packaged copies: the host refuses a shader over 64 KiB.
strip() { sed -E 's#[[:space:]]*//.*$##' | sed -E 's#^[[:space:]]+##' | sed -E '/^[[:space:]]*$/d' | sed -E 's/[[:space:]]*([{}(),;:=+*<>])[[:space:]]*/\1/g'; }
cat dist/pkg/atlas-layout.wgsl src/cat-space.wgsl src/cat-act.wgsl src/cat-ride.wgsl src/cat-hole.wgsl \
    src/cat-climb.wgsl src/cat-idle.wgsl src/cat-tree.wgsl src/pointer-cat.wgsl | strip > dist/pkg/pointer-cat.wgsl
cat dist/pkg/atlas-layout.wgsl src/cat-space.wgsl src/cat-still.wgsl | strip > dist/pkg/cat-still.wgsl
rm dist/pkg/atlas-layout.wgsl
# A name WGSL keeps for itself makes the host refuse the whole shader: catch it here.
python3 scripts/wgsl-reserved.py dist/pkg/pointer-cat.wgsl dist/pkg/cat-still.wgsl
cp src/cat-atlas.png src/plugin.json src/day.json src/night.json src/cursor-32.png dist/pkg/
rm -f dist/cat-chases-mouse.zip
(cd dist/pkg && zip -q -X ../cat-chases-mouse.zip plugin.json pointer-cat.wgsl cat-still.wgsl cat-atlas.png day.json night.json cursor-32.png)
echo dist/cat-chases-mouse.zip
