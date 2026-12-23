#!/usr/bin/env bash
# SolidCat's browser build: our name, icons, and loading screen on the built site. Run by
# Trunk.solidcat.toml's post_build hook, before `cargo xtask web-offline` lists the files, on the
# site in TRUNK_STAGING_DIR (or on the directory given as $1). The stock files are untouched, so the
# stock web build is the same.
#
# A missing file, or a text that isn't on the page exactly as often as expected, stops the build
# with a sentence that names both. When index.html or manifest.webmanifest changes, change the step
# here to match; packaging/tests/solidcat_skin_test.py runs this on those files in seconds.
set -euo pipefail
dir="${1:-${TRUNK_STAGING_DIR:?run as a Trunk hook, or give the built site directory}}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck disable=SC1091
. "$root/scripts/solidcat-lib.sh"
page="$dir/index.html"
manifest="$dir/manifest.webmanifest"
icons="$root/assets/icons/app/solidcat"
styles="$root/assets/styles/web"

step="page names"
solidcat_replace "$step" "$page" 1 '<title>SolidCraft</title>' '<title>SolidCat</title>'
solidcat_replace "$step" "$page" 1 'content="SolidCraft"' 'content="SolidCat"'
solidcat_replace "$step" "$page" 2 'content="SolidCraft: try it in your browser"' 'content="SolidCat: try it in your browser"'
solidcat_replace "$step" "$page" 1 'aria-label="Loading SolidCraft"' 'aria-label="Loading SolidCat"'
solidcat_replace "$step" "$page" 1 'SolidCraft failed to start' 'SolidCat failed to start'
# The page asks which edition it is for the files it keeps in the browser.
solidcat_replace "$step" "$page" 1 'const edition = ""' 'const edition = "solidcat:"'

# What chat apps and social sites show for a link to the page: SolidCat's own address, words, and
# picture (assets/icons/app/solidcat/make_link_preview.py draws it). They need whole addresses.
step="link preview"
site="https://raykholo.github.io/solidcat/"
about="Open-source parametric CAD with a cat, in your browser or on your desktop."
solidcat_replace "$step" "$page" 3 'content="Open-source parametric CAD built in Rust. Desktop, browser, and MCP for AI agents."' "content=\"$about\""
solidcat_replace "$step" "$page" 1 'rel="canonical" href="https://solidcraft.io/"' "rel=\"canonical\" href=\"$site\""
solidcat_replace "$step" "$page" 1 'property="og:url" content="https://app.solidcraft.io/"' "property=\"og:url\" content=\"$site\""
solidcat_copy "$step" "$icons/link-preview.png" "$dir/link-preview.png"
solidcat_replace "$step" "$page" 1 'property="og:image" content="https://docs.solidcraft.io/og.png"' "property=\"og:image\" content=\"${site}link-preview.png\""
solidcat_replace "$step" "$page" 1 'name="twitter:image" content="https://docs.solidcraft.io/og.png"' "name=\"twitter:image\" content=\"${site}link-preview.png\""
solidcat_replace "$step" "$page" 1 'property="og:image:width" content="1280"' 'property="og:image:width" content="1200"'
solidcat_replace "$step" "$page" 1 'property="og:image:height" content="640"' 'property="og:image:height" content="630"'
solidcat_replace "$step" "$page" 2 'alt" content="SolidCraft: open-source parametric CAD built in Rust"' \
  'alt" content="SolidCat: a cube with cat ears and an orange cat sitting beside it"'

step="installed app names"
solidcat_replace "$step" "$manifest" 1 '"name": "SolidCraft"' '"name": "SolidCat"'
solidcat_replace "$step" "$manifest" 1 '"short_name": "SolidCraft"' '"short_name": "SolidCat"'
solidcat_replace "$step" "$manifest" 1 '"description": "Open-source parametric CAD built in Rust."' \
  '"description": "SolidCraft with a cat: open-source parametric CAD built in Rust."'

# The icons the page and the manifest name: the cat-ear cube, in place of the mark. Each has to be
# on the site already, and named by the manifest (and the page, for the two it uses): else the browser shows some other file.
step="icons"
for size in 32 256 512; do
  icon="icons/${size}x${size}/io.tangencylabs.solidcraft.png"
  solidcat_need "$step" "$dir/$icon"
  solidcat_expect "$step" "$manifest" 1 "\"$icon\""
  [ "$size" = 512 ] || solidcat_expect "$step" "$page" 1 "href=\"$icon\""
  solidcat_copy "$step" "$icons/solidcat-$size.png" "$dir/$icon"
done

# The loading screen: SolidCat's mark and name on its day or night colors, in place of SolidCraft's.
step="loading screen logo"
solidcat_need "$step" "$dir/solidcraft-mark.svg"
solidcat_copy "$step" "$styles/loading-logo-solidcat.svg" "$dir/loading-logo.svg"
solidcat_replace "$step" "$page" 1 '<img src="solidcraft-mark.svg" alt="SolidCraft"' '<img src="loading-logo.svg" alt="SolidCat"'
solidcat_expect "$step" "$page" 0 'solidcraft-mark'
rm "$dir/solidcraft-mark.svg"

step="loading screen colors"
css="$styles/loading-solidcat.css"
solidcat_need "$step" "$css"
solidcat_expect "$step" "$page" 1 '</head>'
solidcat_expect "$step" "$page" 1 'id="solidcraft_loading"'
awk -v css="$css" '
  /<\/head>/ { print "  <style id=\"solidcat_loading\">"; while ((getline line < css) > 0) print line; print "  </style>" }
  { print }
' "$page" >"$page.solidcat" || solidcat_fail "$step" "$page could not be rewritten."
cat "$page.solidcat" >"$page" || solidcat_fail "$step" "$page could not be written."
rm "$page.solidcat"
solidcat_expect "$step" "$page" 1 '<style id="solidcat_loading">'

# Nothing left over: a name or a logo SolidCraft's page gained since the steps above were written.
solidcat_expect "leftover names" "$page" 0 'SolidCraft'
solidcat_expect "leftover addresses" "$page" 0 'solidcraft.io'
# The app itself (.wasm) is left out: packaging/tests/solidcat_marks_test.py holds its source to
# our marks, and the scan of a debug build's hundreds of megabytes would hold up `trunk serve`.
step="leftover marks"
find "$dir" -type f ! -name '*.wasm' -print0 | xargs -0 python3 -I "$root/scripts/solidcat-no-sc-marks.py" ||
  solidcat_fail "$step" "the scan of $dir did not pass (see above)."
echo "SolidCat: names, icons, and loading screen are in place in $dir"
