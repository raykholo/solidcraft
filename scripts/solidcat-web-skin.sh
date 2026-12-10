#!/bin/sh
# SolidCAT's browser build: the name on the built site. Run by Trunk.solidcat.toml's post_build
# hook, before `cargo xtask web-offline` lists the files, on the site in TRUNK_STAGING_DIR (or on
# the directory given as $1). The stock files are untouched, so the stock web build is the same.
set -eu
dir="${1:-${TRUNK_STAGING_DIR:?run as a Trunk hook, or give the built site's directory}}"
here="$(cd "$(dirname "$0")" && pwd)"

sed -i \
  -e 's|<title>SolidCraft</title>|<title>SolidCAT</title>|' \
  -e 's|content="SolidCraft"|content="SolidCAT"|' \
  -e 's|content="SolidCraft: try it in your browser"|content="SolidCAT: try it in your browser"|' \
  -e 's|Loading SolidCraft&hellip;|Loading SolidCAT\&hellip;|' \
  -e 's|alt" content="SolidCraft:|alt" content="SolidCAT:|' \
  "$dir/index.html"

sed -i \
  -e 's|"name": "SolidCraft"|"name": "SolidCAT"|' \
  -e 's|"short_name": "SolidCraft"|"short_name": "SolidCAT"|' \
  -e 's|"description": "[^"]*"|"description": "SolidCraft with a cat: open-source parametric CAD built in Rust."|' \
  "$dir/manifest.webmanifest"

# The icons the page and the manifest name: the cat-ear cube, in place of the mark.
icons="$here/../assets/icons/app/solidcat"
for size in 32 256 512; do
  cp "$icons/solidcat-$size.png" "$dir/icons/${size}x${size}/io.tangencylabs.solidcraft.png"
done
