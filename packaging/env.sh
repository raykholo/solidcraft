# shellcheck shell=bash
# Shared setup for the packaging scripts. Source it: `. "$(dirname "$0")/../env.sh"`.
# Adapted from PhotoCraft's packaging (storytold/photocraft, Apache-2.0; see ATTRIBUTION.md).
#
# Exports:
#   ROOT                    workspace root
#   VERSION                 [workspace.package] version from Cargo.toml (override: SOLIDCRAFT_VERSION)
#
#   DIST                    output directory for release artifacts (default: $ROOT/dist/release)
#   SOLIDCRAFT_BUILD_DATE   UTC build date, YYYY-MM-DD
#   CARGO_TARGET_DIR        cargo's target dir (default: $ROOT/target)

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export ROOT

# The version lives in one place: `[workspace.package] version` in the root Cargo.toml.
workspace_version() {
  awk '
    /^\[/ { in_pkg = ($0 == "[workspace.package]") ; next }
    in_pkg && $1 == "version" { gsub(/[" ]/, "", $3); print $3; exit }
  ' "$ROOT/Cargo.toml"
}

VERSION="${SOLIDCRAFT_VERSION:-$(workspace_version)}"
if [ -z "$VERSION" ]; then
  echo "error: could not read [workspace.package] version from $ROOT/Cargo.toml" >&2
  exit 1
fi
export VERSION

DIST="${DIST:-$ROOT/dist/release}"
mkdir -p "$DIST"
DIST="$(cd "$DIST" && pwd)"
export DIST

export SOLIDCRAFT_BUILD_DATE="${SOLIDCRAFT_BUILD_DATE:-$(date -u +%Y-%m-%d)}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
# The reverse-DNS id: Flatpak app id, desktop, metainfo and MIME file names, icon name and the
# window's Wayland app_id / X11 class. Earlier releases used ai.storyteller.solidcraft (0.8 until
# the move to Tangency Labs); the Flatpak repository rebases it to this one (packaging/flatpak-site.sh, docs/compatibility.md).
STOCK_APP_ID=io.tangencylabs.solidcraft
APP_ID=$STOCK_APP_ID
# The name of the installed package, of its commands (solidcraft, solidcraft-cli), and of its folders
# (lib/solidcraft, share/doc/solidcraft).
PROGRAM=solidcraft

# SOLIDCRAFT_EDITION: unset for SolidCraft, solidcat for SolidCat. Anything else is a typing mistake
# that would package SolidCraft's icons, and SolidCat without its whole icon set stops here, before
# the build.
case "${SOLIDCRAFT_EDITION:-}" in
  "") ;;
  solidcat)
    # shellcheck disable=SC1091
    . "$ROOT/scripts/solidcat-lib.sh"
    solidcat_icon_set "$ROOT"
    # SolidCat is an app of its own, installed beside SolidCraft: its own id and commands. APP_ID in
    # crates/io/src/legacy_dir.rs is the same id. The files under assets/platforms are named after
    # STOCK_APP_ID; scripts/solidcat-lib.sh turns their copies into SolidCat's.
    APP_ID=$SOLIDCAT_APP_ID
    PROGRAM=solidcat
    ;;
  *) echo "error: SOLIDCRAFT_EDITION is \"$SOLIDCRAFT_EDITION\"; it must be solidcat, or not set for SolidCraft." >&2; exit 1 ;;
esac
export APP_ID STOCK_APP_ID PROGRAM

# Emit a GitHub Actions warning (plain stderr outside Actions).
warn() {
  if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::warning::$*"; else echo "warning: $*" >&2; fi
}

# Copy the licence, notice and readme files into a package directory. The programs also carry
# them (Help > About > Licences, `solidcraft-cli licences`).
copy_docs() {
  local dest="$1" f
  for f in README.md LICENSE-MIT LICENSE-APACHE NOTICE THIRD-PARTY-LICENSES.txt; do
    if [ -f "$ROOT/$f" ]; then cp "$ROOT/$f" "$dest/"; fi
  done
}

# Copy canonical package exports; $1 is retained for callers' CLI argument compatibility.
# SOLIDCRAFT_EDITION=solidcat takes SolidCat's cat-ear cube for every icon, the file types'
# included, named after SolidCat's app id: none of SolidCraft's marks go into a SolidCat package.
make_icons() {
  local out="$2" s kind png
  for s in 16 24 32 48 64 128 256 512; do
    mkdir -p "$out/hicolor/${s}x${s}/apps" "$out/hicolor/${s}x${s}/mimetypes"
    # The file types' document icons are named in the shared-mime-info file (Part, Assembly,
    # Drawing, Drawing Template). Their names start with the app id, so the Flatpak exports them too.
    if [ "${SOLIDCRAFT_EDITION:-}" = solidcat ]; then
      png="$ROOT/assets/icons/app/solidcat/solidcat-$s.png"
      for kind in part assembly drawing drawing-template; do
        solidcat_copy "file type icons" "$png" "$out/hicolor/${s}x${s}/mimetypes/$APP_ID.$kind.png"
      done
    else
      png="$ROOT/assets/icons/app/linux/exports/hicolor/${s}x${s}/apps/$STOCK_APP_ID.png"
      cp "$ROOT/assets/icons/documents/linux/exports/hicolor/${s}x${s}/mimetypes/"*.png "$out/hicolor/${s}x${s}/mimetypes/" || return
    fi
    cp "$png" "$out/hicolor/${s}x${s}/apps/$APP_ID.png" || return
  done
  if [ "${SOLIDCRAFT_EDITION:-}" = solidcat ]; then
    solidcat_copy "app icon" "$ROOT/assets/icons/app/solidcat/solidcat.ico" "$out/solidcraft.ico"
  else
    cp "$ROOT/assets/icons/app/windows/exports/solidcraft.ico" "$out/solidcraft.ico"
  fi
}
