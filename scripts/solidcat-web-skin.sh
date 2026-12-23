#!/bin/sh
# SolidCat's browser build: the name on the built site, and the cat's pictures beside the page. Run by
# Trunk.solidcat.toml's post_build hook, before `cargo xtask web-offline` lists the files, on the site in TRUNK_STAGING_DIR (or on
# the directory given as $1). The stock files are untouched, so the stock web build is the same.
set -eu
dir="${1:-${TRUNK_STAGING_DIR:?run as a Trunk hook, or give the built site's directory}}"
here="$(cd "$(dirname "$0")" && pwd)"

sed -i \
  -e 's|<title>SolidCraft</title>|<title>SolidCat</title>|' \
  -e 's|content="SolidCraft"|content="SolidCat"|' \
  -e 's|content="SolidCraft: try it in your browser"|content="SolidCat: try it in your browser"|' \
  -e 's|Loading SolidCraft&hellip;|Loading SolidCat\&hellip;|' \
  -e 's|alt" content="SolidCraft:|alt" content="SolidCat:|' \
  -e 's|const edition = ""|const edition = "solidcat:"|' \
  "$dir/index.html"

sed -i \
  -e 's|"name": "SolidCraft"|"name": "SolidCat"|' \
  -e 's|"short_name": "SolidCraft"|"short_name": "SolidCat"|' \
  -e 's|"description": "[^"]*"|"description": "SolidCraft with a cat: open-source parametric CAD built in Rust."|' \
  "$dir/manifest.webmanifest"

# The icons the page and the manifest name: the cat-ear cube, in place of the mark.
icons="$here/../assets/icons/app/solidcat"
for size in 32 256 512; do
  cp "$icons/solidcat-$size.png" "$dir/icons/${size}x${size}/io.tangencylabs.solidcraft.png"
done

# The loading screen: SolidCat's mark and name on its day or night colours, in place of SolidCraft's.
styles="$here/../assets/styles/web"
cp "$styles/loading-logo-solidcat.svg" "$dir/loading-logo.svg"
awk -v css="$styles/loading-solidcat.css" '
  /<\/head>/ && !done { print "  <style id=\"solidcat_loading\">"; while ((getline line < css) > 0) print line; print "  </style>"; done = 1 }
  { print }
  END { if (!done) exit 1 }
' "$dir/index.html" > "$dir/index.html.skin"
cat "$dir/index.html.skin" > "$dir/index.html"
rm "$dir/index.html.skin"

# The cat's pictures, which this build's program fetches after its first frame.
python3 "$here/solidcat-web-pictures.py" "$dir"
