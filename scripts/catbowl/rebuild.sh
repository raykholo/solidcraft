#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
CLI=${SOLIDCRAFT_CLI:-solidcraft-cli}
python3 build.py
"$CLI" run scripts/catbowl.json --save catbowl.sc --json-out results.json
"$CLI" eval catbowl.sc --json-out eval-140.json
for size in 100 180; do
  # Override the saved history, proving parameter regeneration rather than new geometry.
  "$CLI" run --in catbowl.sc --param "bowl_diameter=$size mm" --save "catbowl-$size.sc" --json-out "results-$size.json"
  "$CLI" eval "catbowl-$size.sc" --json-out "eval-$size.json"
done
for size in 140 100 180; do
  design=catbowl.sc
  if [ "$size" != 140 ]; then design="catbowl-$size.sc"; fi
  "$CLI" snapshot "$design" --view iso --no-grid --no-axes --out "catbowl-$size.png"
done
cp catbowl-140.png catbowl.png
# The start-page card uses the picture the save itself keeps (same renderer and framing as the samples).
unzip -o -q -j catbowl.sc cache/thumbnail.png -d .card && mv .card/thumbnail.png catbowl-card.png && rmdir .card
python3 check.py
