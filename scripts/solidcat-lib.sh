# shellcheck shell=bash
# What SolidCat's build scripts share: put our files and names in place of SolidCraft's, or stop
# the build. Source it from a script that runs under `set -euo pipefail`. Every function ends the
# script with one sentence that names the step and the file when there is nothing to copy or
# replace: a build that quietly kept SolidCraft's logo is what these are here to prevent.
# Works with macOS's bash 3.2 and awk.

# SolidCat's app id: the bundle, the .desktop file, the window, the icons, and the Flatpak. The program
# has the same one (APP_ID in crates/io/src/legacy_dir.rs). SolidCraft's is in every file we start from.
SOLIDCAT_APP_ID=io.github.raykholo.solidcat
SOLIDCAT_STOCK_ID=io.tangencylabs.solidcraft

# solidcat_fail <step> <what is wrong>
solidcat_fail() {
  echo "error: SolidCat, $1: $2" >&2
  exit 1
}

# solidcat_need <step> <file>...: each file is there and not empty.
solidcat_need() {
  local step="$1" file
  shift
  for file in "$@"; do
    [ -f "$file" ] || solidcat_fail "$step" "$file is missing."
    [ -s "$file" ] || solidcat_fail "$step" "$file is empty."
  done
}

# solidcat_copy <step> <source> <destination>
solidcat_copy() {
  solidcat_need "$1" "$2"
  cp "$2" "$3" || solidcat_fail "$1" "$2 could not be copied to $3."
}

# solidcat_count <file> <text>: how often the text (not a pattern) is in the file.
solidcat_count() {
  SOLIDCAT_FROM="$2" awk '
    BEGIN { from = ENVIRON["SOLIDCAT_FROM"] }
    { while (at = index($0, from)) { n++; $0 = substr($0, at + length(from)) } }
    END { print n + 0 }
  ' "$1"
}

# solidcat_expect <step> <file> <times> <text>: the text is in the file exactly that often.
solidcat_expect() {
  local found
  solidcat_need "$1" "$2"
  found="$(solidcat_count "$2" "$4")" || solidcat_fail "$1" "$2 could not be read."
  [ "$found" = "$3" ] || solidcat_fail "$1" "$2 has \"$4\" $found times, expected $3."
}

# solidcat_replace <step> <file> <times> <old text> <new text>: replace the text everywhere in the
# file, which must have it exactly that often. Both are plain text of one line, not patterns.
solidcat_replace() {
  local out="$2.solidcat"
  solidcat_expect "$1" "$2" "$3" "$4"
  SOLIDCAT_FROM="$4" SOLIDCAT_TO="$5" awk '
    BEGIN { from = ENVIRON["SOLIDCAT_FROM"]; to = ENVIRON["SOLIDCAT_TO"] }
    {
      line = ""
      while (at = index($0, from)) { line = line substr($0, 1, at - 1) to; $0 = substr($0, at + length(from)) }
      print line $0
    }
  ' "$2" >"$out" || solidcat_fail "$1" "$2 could not be rewritten."
  # Into the same file, so it keeps its permissions.
  cat "$out" >"$2" || solidcat_fail "$1" "$2 could not be written."
  rm "$out"
  solidcat_expect "$1" "$2" 0 "$4"
}

# solidcat_cut <step> <file> <first> <last>: take out the lines from the one that has the first text
# to the next one that has the last text (the same line, when both are the same text). The first
# text is in the file once. A last text that starts with a space is a whole line: XML closes inner
# elements with the same tag, further in.
solidcat_cut() {
  local out="$2.solidcat"
  solidcat_expect "$1" "$2" 1 "$3"
  SOLIDCAT_FROM="$3" SOLIDCAT_TO="$4" awk '
    BEGIN { from = ENVIRON["SOLIDCAT_FROM"]; to = ENVIRON["SOLIDCAT_TO"] }
    index($0, from) { cutting = 1 }
    !cutting { print }
    cutting && (to ~ /^ / ? $0 == to : index($0, to)) { cutting = 0; done = 1 }
    END { exit !done }
  ' "$2" >"$out" || solidcat_fail "$1" "$2 has no \"$4\" after \"$3\"."
  cat "$out" >"$2" || solidcat_fail "$1" "$2 could not be written."
  rm "$out"
  solidcat_expect "$1" "$2" 0 "$3"
}

# solidcat_icon_set <repository>: every icon the packages take is there. Run before a build, so a
# package without our icons stops in the first second and not after the compile.
solidcat_icon_set() {
  local icons="$1/assets/icons/app/solidcat" size
  for size in 16 24 32 48 64 128 256 512; do
    solidcat_need "icon set" "$icons/solidcat-$size.png"
  done
  solidcat_need "icon set" "$icons/solidcat.ico" "$icons/solidcat.icns" "$icons/solidcat.svg" "$icons/solidcat-64.rgba" \
    "$1/assets/platforms/macos/dmg/background-solidcat.tiff"
}

# solidcat_built <program>...: each was compiled with the feature solidcat. Its icon, its name, and its
# app id in the window come from that feature, not from the package. The text is SOLIDCAT_MARK in
# apps/solidcraft/src/lib.rs; it is read from the file, so a program for another system is checked too.
solidcat_built() {
  local program
  solidcat_need "program" "$@"
  for program in "$@"; do
    LC_ALL=C grep -aqF 'solidcraft-edition:solidcat' "$program" ||
      solidcat_fail "program" "$program was built without the solidcat feature."
    LC_ALL=C grep -aqF "app-id:$SOLIDCAT_APP_ID" "$program" ||
      solidcat_fail "program" "$program does not have the app id $SOLIDCAT_APP_ID: it was built from older source."
  done
}

# solidcat_own_identity <tree or file>: nothing in the package says it is SolidCraft
# (scripts/solidcat-no-sc-marks.py --identity). Run on what is about to be packed.
solidcat_own_identity() {
  local lib="${BASH_SOURCE[0]}"
  command -v python3 >/dev/null || solidcat_fail "own identity" "python3 is needed to check $1."
  python3 -I "$(dirname "$lib")/solidcat-no-sc-marks.py" --identity "$1" >&2 ||
    solidcat_fail "own identity" "$1 still has SolidCraft's id or names as its own (listed above)."
}

# solidcat_freedesktop <share folder>: the desktop entry, the file types, and the software center's page,
# staged as copies of SolidCraft's files under SolidCat's id, become SolidCat's. The file types keep
# their names (application/x-solidcraft): they are the format's, and the entry only says SolidCat opens
# them. The page's screenshots show SolidCraft: they are left out.
solidcat_freedesktop() {
  local entry="$1/applications/$SOLIDCAT_APP_ID.desktop" types="$1/mime/packages/$SOLIDCAT_APP_ID.xml"
  local info="$1/metainfo/$SOLIDCAT_APP_ID.metainfo.xml" step
  step="desktop entry"
  solidcat_replace "$step" "$entry" 1 'Name=SolidCraft' 'Name=SolidCat'
  solidcat_replace "$step" "$entry" 1 'Name[ru]=SolidCraft' 'Name[ru]=SolidCat'
  solidcat_replace "$step" "$entry" 2 "$SOLIDCAT_STOCK_ID" "$SOLIDCAT_APP_ID"
  solidcat_replace "$step" "$entry" 2 'Exec=solidcraft' 'Exec=solidcat'
  # SolidCraft's earlier ids: a pinned SolidCraft must not turn into SolidCat.
  solidcat_cut "$step" "$entry" '# Desktop ids of earlier releases' 'X-Flatpak-RenamedFrom='
  step="file types"
  solidcat_replace "$step" "$types" 5 "$SOLIDCAT_STOCK_ID" "$SOLIDCAT_APP_ID"
  step="software center page"
  solidcat_replace "$step" "$info" 1 '<name>SolidCraft</name>' '<name>SolidCat</name>'
  solidcat_replace "$step" "$info" 1 'SolidCraft is an open-source' 'SolidCat is SolidCraft with a cat, an open-source'
  solidcat_replace "$step" "$info" 1 'SolidCraft — открытая' 'SolidCat — это SolidCraft с котом, открытая'
  solidcat_replace "$step" "$info" 3 "$SOLIDCAT_STOCK_ID" "$SOLIDCAT_APP_ID"
  solidcat_replace "$step" "$info" 2 '<binary>solidcraft' '<binary>solidcat'
  solidcat_replace "$step" "$info" 1 '<url type="homepage">https://docs.solidcraft.io/' '<url type="homepage">https://raykholo.github.io/solidcat/'
  solidcat_cut "$step" "$info" '<url type="bugtracker">' '<url type="bugtracker">'
  # SolidCat replaces no earlier SolidCraft.
  solidcat_cut "$step" "$info" '<!-- The app and desktop ids of earlier releases' '<id>ai.storyteller.solidcraft.desktop</id>'
  solidcat_cut "$step" "$info" '<!-- Earlier app ids' '</replaces>'
  solidcat_expect "$step" "$info" 1 '</screenshots>'
  solidcat_cut "$step" "$info" '<screenshots>' '</screenshots>'
  solidcat_expect "$step" "$info" 0 '<screenshot'
  solidcat_expect "$step" "$info" 1 '</component>'
}

# solidcat_nfpm <nfpm.yaml>: the .deb and .rpm are the package solidcat, with its own files.
solidcat_nfpm() {
  local step=".deb and .rpm"
  solidcat_replace "$step" "$1" 1 'name: solidcraft' 'name: solidcat'
  solidcat_replace "$step" "$1" 1 'vendor: SolidCraft contributors' 'vendor: SolidCat contributors'
  solidcat_replace "$step" "$1" 1 'https://solidcraft.io/' 'https://raykholo.github.io/solidcat/'
  solidcat_replace "$step" "$1" 1 'Includes solidcraft-cli' 'Includes solidcat-cli'
  solidcat_replace "$step" "$1" 4 '/usr/bin/solidcraft' '/usr/bin/solidcat'
  solidcat_replace "$step" "$1" 2 '/usr/lib/solidcraft/' '/usr/lib/solidcat/'
}

# solidcat_apprun <AppRun>: the AppImage's menu entry, icons, and command are SolidCat's own. The first
# run also takes away the entries and icons that an AppImage of SolidCat made under SolidCraft's id
# (they say Name=SolidCat and have the script's own mark), which would show SolidCraft with the cat.
solidcat_apprun() {
  local step="AppImage start script"
  solidcat_replace "$step" "$1" 3 "$SOLIDCAT_STOCK_ID" "$SOLIDCAT_APP_ID"
  solidcat_replace "$step" "$1" 7 'solidcraft-cli' 'solidcat-cli'
  solidcat_replace "$step" "$1" 3 'SolidCraft AppImage' 'SolidCat AppImage'
  solidcat_replace "$step" "$1" 1 'open SolidCraft once' 'open SolidCat once'
  solidcat_replace "$step" "$1" 1 '/usr/bin/solidcraft"' '/usr/bin/solidcat"'
  # shellcheck disable=SC2016 # the script's own variables
  {
    # Either folder's "no desktop integration" file counts: SolidCat used to read SolidCraft's.
    solidcat_replace "$step" "$1" 1 '[ -e "$data/solidcraft/no-desktop-integration" ] && return 0' \
      '{ [ -e "$data/solidcat/no-desktop-integration" ] || [ -e "$data/solidcraft/no-desktop-integration" ]; } && return 0'
    solidcat_replace "$step" "$1" 1 'OLD_DESK_IDS="ai.storyteller.solidcraft"' \
      "OLD_DESK_IDS=\"$SOLIDCAT_STOCK_ID $SOLIDCAT_STOCK_ID.workshop-links\""
    solidcat_replace "$step" "$1" 1 'grep -q "^Icon=$old_id\$" "$old" && grep -q '\''^Exec="'\'' "$old"' \
      'grep -qx "Name=SolidCat" "$old" && grep -qx "$DESK_MARKER" "$old"'
    solidcat_replace "$step" "$1" 1 '/icons/hicolor/*/apps/"$old_id".png 2>' \
      '/icons/hicolor/*/apps/"$old_id".png "$data"/icons/hicolor/*/mimetypes/"$old_id".*.png 2>'
  }
}

# solidcat_flatpak <manifest>: the Flatpak is an app of its own. An app's settings are in the folder of
# its id, so it may read SolidCat's from the days it was packed under SolidCraft's id: the first run
# copies them (legacy_flatpak_paths in crates/io/src/legacy_dir.rs). It can't see SolidCraft's own.
solidcat_flatpak() {
  local step="Flatpak manifest"
  solidcat_cut "$step" "$1" '# solidcraft:// links' '.workshop-links.desktop'
  solidcat_replace "$step" "$1" 7 "$SOLIDCAT_STOCK_ID" "$SOLIDCAT_APP_ID"
  solidcat_replace "$step" "$1" 1 'command: solidcraft' 'command: solidcat'
  solidcat_replace "$step" "$1" 1 'name: solidcraft' 'name: solidcat'
  solidcat_replace "$step" "$1" 4 'bin/solidcraft' 'bin/solidcat'
  solidcat_replace "$step" "$1" 1 'doc/solidcraft' 'doc/solidcat'
  solidcat_cut "$step" "$1" '# Earlier releases used the id' '# docs/compatibility.md)'
  # shellcheck disable=SC2088 # the manifest's own ~
  solidcat_replace "$step" "$1" 1 '~/.var/app/ai.storyteller.solidcraft:ro' "~/.var/app/$SOLIDCAT_STOCK_ID/data/solidcat:ro"
}

# solidcat_app_plist <Info.plist>: SolidCat.app is an app of its own. It imports the design types, which
# are SolidCraft's, and stands behind it as a program that opens them (LSHandlerRank Alternate). The
# solidcraft:// links stay with SolidCraft.
solidcat_app_plist() {
  local step="app bundle"
  solidcat_cut "$step" "$1" '<!-- solidcraft:// links' '  </array>'
  # No Composer catalog for this edition: the icon is the .icns CFBundleIconFile names.
  solidcat_cut "$step" "$1" '<key>CFBundleIconName</key>' '<string>SolidCraft</string>'
  # The display name, the name, the program, and the icon file.
  solidcat_replace "$step" "$1" 4 '<string>SolidCraft</string>' '<string>SolidCat</string>'
  solidcat_replace "$step" "$1" 1 "<string>$SOLIDCAT_STOCK_ID</string>" "<string>$SOLIDCAT_APP_ID</string>"
  solidcat_replace "$step" "$1" 1 '<key>UTExportedTypeDeclarations</key>' '<key>UTImportedTypeDeclarations</key>'
  solidcat_replace "$step" "$1" 5 '<string>Owner</string>' '<string>Alternate</string>'
}

# solidcat_extension_plist <Info.plist> <Thumbnail or Preview>: a Quick Look extension's id starts with
# its app's. The class it names is in the program: it stays.
solidcat_extension_plist() {
  local step="Quick Look extension" kind
  kind="$(printf '%s' "$2" | tr '[:upper:]' '[:lower:]')"
  solidcat_replace "$step" "$1" 2 "<string>SolidCraft $2</string>" "<string>SolidCat $2</string>"
  solidcat_replace "$step" "$1" 1 "<string>$SOLIDCAT_STOCK_ID.$kind</string>" "<string>$SOLIDCAT_APP_ID.$kind</string>"
}
