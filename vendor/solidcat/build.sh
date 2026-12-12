#!/bin/bash
# Package the shipped atlas and generate shader constants from the artist's layout.
set -euo pipefail
cd "$(dirname "$0")"
# Generate the mask from the drawing geometry when it is missing or no longer matches the atlas size.
png_size() { python3 -c 'import struct,sys; d=open(sys.argv[1],"rb").read(24); print(*struct.unpack(">II",d[16:24]))' "$1"; }
if [ ! -f src/cat-mask.png ] || [ art/coat_mask.py -nt src/cat-mask.png ] || [ art/make_cat.py -nt src/cat-mask.png ] || [ "$(png_size src/cat-mask.png)" != "$(png_size src/cat-atlas.png)" ]; then
    mkdir -p .lane
    python3 art/make_cat.py .lane --mask-only
    cp .lane/cat-mask.png src/cat-mask.png
fi
python3 scripts/chonk-bounds.py
for coat in coats/*.json; do
    [ "$coat" = coats/coat.schema.json ] || python3 scripts/check-coat.py "$coat"
done
mkdir -p dist/coat-previews
python3 scripts/coat-preview.py coats/default.json dist/coat-previews/default.png
for name in tabby tuxedo calico persian scottish-fold lion tiger; do
    python3 scripts/coat-preview.py "coats/$name.json" "dist/coat-previews/$name.png"
done
python3 scripts/coat-streaks.py
mkdir -p docs/img
cp dist/coat-previews/{default,tabby,tuxedo,calico,persian,scottish-fold,lion,tiger}.png docs/img/
rm -rf ${CAT_DIST:-dist}/pkg && mkdir -p ${CAT_DIST:-dist}/pkg
python3 src/make-placeholder-atlas.py --wgsl > ${CAT_DIST:-dist}/pkg/atlas-layout.wgsl
# The animated cat is the visit machine plus its acts; the still cat needs only the shared helpers.  Comments
# and whitespace are removed and plugin declarations shortened: the host refuses a shader over 64 KiB.
strip() { python3 scripts/wgsl-minify.py; }
cat ${CAT_DIST:-dist}/pkg/atlas-layout.wgsl src/chonk-bounds.wgsl src/coat.wgsl src/cat-space.wgsl src/cat-act.wgsl src/cat-ride.wgsl src/cat-hole.wgsl \
    src/cat-climb.wgsl src/cat-idle.wgsl src/cat-tree.wgsl src/cat-yarn.wgsl src/pointer-cat.wgsl | strip > ${CAT_DIST:-dist}/pkg/pointer-cat.wgsl
cat ${CAT_DIST:-dist}/pkg/atlas-layout.wgsl src/chonk-bounds.wgsl src/coat.wgsl src/cat-space.wgsl src/cat-still.wgsl | strip > ${CAT_DIST:-dist}/pkg/cat-still.wgsl
rm ${CAT_DIST:-dist}/pkg/atlas-layout.wgsl
# Leave 4 KiB for future changes below the host's 64 KiB ceiling.
python3 scripts/shader-size.py ${CAT_DIST:-dist}/pkg/pointer-cat.wgsl ${CAT_DIST:-dist}/pkg/cat-still.wgsl
# A name WGSL keeps for itself makes the host refuse the whole shader: catch it here.
python3 scripts/wgsl-reserved.py ${CAT_DIST:-dist}/pkg/pointer-cat.wgsl ${CAT_DIST:-dist}/pkg/cat-still.wgsl
python3 tests/test_wgsl_minify.py
python3 tests/test_chonk.py
for breed in house persian scottish-fold lion tiger; do
size=1
[[ "$breed" = lion || "$breed" = tiger ]] && size=1.6
for chonk in 0 0.3 1; do
    python3 scripts/placement-sim.py --chonk "$chonk" --breed "$breed" --size "$size"
    python3 scripts/agent-placement-sim.py --chonk "$chonk" --breed "$breed" --size "$size"
done
done
python3 scripts/chonk-media.py
python3 scripts/breed-media.py
python3 tests/test_yarn.py
cp src/cat-mask.png src/cat-atlas.png src/plugin.json src/day.json src/night.json src/cursor-32.png ${CAT_DIST:-dist}/pkg/
rm -f dist/cat-chases-mouse.zip
(cd ${CAT_DIST:-dist}/pkg && zip -q -X ../cat-chases-mouse.zip plugin.json pointer-cat.wgsl cat-still.wgsl cat-mask.png cat-atlas.png day.json night.json cursor-32.png)
echo dist/cat-chases-mouse.zip
