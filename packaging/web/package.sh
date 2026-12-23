#!/usr/bin/env bash
# Build the browser version and zip it:  $DIST/solidcraft-web-<version>.zip
#
# Usage: packaging/web/package.sh [--skip-build]
#
# With SOLIDCRAFT_EDITION=solidcat it builds and zips SolidCat (Trunk.solidcat.toml, dist/web-solidcat),
# under the same file names, as every other package does.
#
# Needs: trunk and the wasm32-unknown-unknown target. The zip holds a self-contained static site
# in solidcraft-web-<version>/ that works from any URL path (public_url = "./" in Trunk.toml).
# Saving designs needs HTTPS or localhost (the browser's private file storage).
# Adapted from PhotoCraft's packaging (storytold/photocraft, Apache-2.0; see ATTRIBUTION.md).
set -euo pipefail
# shellcheck source=../env.sh
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"

SITE="$ROOT/dist/web"
if [ "${SOLIDCRAFT_EDITION:-}" = solidcat ]; then
  SITE="$ROOT/dist/web-solidcat"
fi

if [ "${1:-}" != "--skip-build" ]; then
  command -v trunk >/dev/null || { echo "error: trunk not found (cargo install trunk --locked)" >&2; exit 1; }
  if [ "${SOLIDCRAFT_EDITION:-}" = solidcat ]; then
    (cd "$ROOT/apps/solidcraft-web" && trunk --config Trunk.solidcat.toml build --release)
  else
    (cd "$ROOT/apps/solidcraft-web" && trunk build --release)
  fi
fi

[ -f "$SITE/index.html" ] || { echo "error: $SITE/index.html missing; run without --skip-build" >&2; exit 1; }
if [ "${SOLIDCRAFT_EDITION:-}" = solidcat ]; then
  # The site has been through scripts/solidcat-web-skin.sh, also with --skip-build.
  solidcat_expect "web page" "$SITE/index.html" 1 '<title>SolidCat</title>'
fi
# Paths must be relative so the site works under any prefix.
if grep -Eq '(src|href)="/[^/]' "$SITE/index.html"; then
  echo "error: $SITE/index.html has root-absolute URLs; it would break when served from a sub-path" >&2
  exit 1
fi

NAME="solidcraft-web-$VERSION"
WORK="$CARGO_TARGET_DIR/web-package"
rm -rf "$WORK"
mkdir -p "$WORK/$NAME"
cp -R "$SITE/." "$WORK/$NAME/"
copy_docs "$WORK/$NAME"
rm -f "$DIST/$NAME.zip"
(cd "$WORK" && zip -qr9 "$DIST/$NAME.zip" "$NAME")
echo "wrote $DIST/$NAME.zip"
ls -lh "$DIST/$NAME.zip"
