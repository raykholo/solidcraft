#!/bin/bash
# Package the shipped atlas and generate shader constants from the artist's layout.
set -euo pipefail
cd "$(dirname "$0")"
rm -rf dist/pkg && mkdir -p dist/pkg
python3 src/make-placeholder-atlas.py --wgsl > dist/pkg/atlas-layout.wgsl
for shader in pointer-cat cat-still; do
    cat dist/pkg/atlas-layout.wgsl src/cat-space.wgsl "src/$shader.wgsl" > "dist/pkg/$shader.wgsl"
done
rm dist/pkg/atlas-layout.wgsl
cp src/cat-atlas.png src/plugin.json src/day.json src/night.json dist/pkg/
rm -f dist/cat-chases-mouse.zip
(cd dist/pkg && zip -q -X ../cat-chases-mouse.zip plugin.json pointer-cat.wgsl cat-still.wgsl cat-atlas.png day.json night.json)
echo dist/cat-chases-mouse.zip
