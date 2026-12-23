# shellcheck shell=bash
# What SolidCat's build scripts share: put our files and names in place of SolidCraft's, or stop
# the build. Source it from a script that runs under `set -euo pipefail`. Every function ends the
# script with one sentence that names the step and the file when there is nothing to copy or
# replace: a build that quietly kept SolidCraft's logo is what these are here to prevent.
# Works with macOS's bash 3.2 and awk.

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

# solidcat_built <program>...: each was compiled with the feature solidcat. Its icon and its name in
# the window come from that feature, not from the package. The text is SOLIDCAT_MARK in
# apps/solidcraft/src/lib.rs; it is read from the file, so a program for another system is checked too.
solidcat_built() {
  local program
  solidcat_need "program" "$@"
  for program in "$@"; do
    LC_ALL=C grep -aqF 'solidcraft-edition:solidcat' "$program" ||
      solidcat_fail "program" "$program was built without the solidcat feature."
  done
}

# solidcat_freedesktop_names <applications folder> <metainfo file> <app id>: SolidCat's name in the
# desktop entries and the software center's page. Its screenshots show SolidCraft: they are left out.
# The desktop ids and the window class stay: they are the program's own app id.
solidcat_freedesktop_names() {
  local entry="$1/$3.desktop" links="$1/$3.workshop-links.desktop" info="$2" step
  step="desktop entry"
  solidcat_replace "$step" "$entry" 1 'Name=SolidCraft' 'Name=SolidCat'
  solidcat_replace "$step" "$entry" 1 'Name[ru]=SolidCraft' 'Name[ru]=SolidCat'
  step="Workshop link entry"
  solidcat_replace "$step" "$links" 1 'Name=SolidCraft' 'Name=SolidCat'
  solidcat_replace "$step" "$links" 1 'Comment=Opens Workshop links in SolidCraft' 'Comment=Opens Workshop links in SolidCat'
  step="software center page"
  solidcat_replace "$step" "$info" 1 '<name>SolidCraft</name>' '<name>SolidCat</name>'
  solidcat_replace "$step" "$info" 1 'SolidCraft is an open-source' 'SolidCat is SolidCraft with a cat, an open-source'
  solidcat_replace "$step" "$info" 1 'SolidCraft — открытая' 'SolidCat — это SolidCraft с котом, открытая'
  solidcat_expect "$step" "$info" 1 '<screenshots>'
  solidcat_expect "$step" "$info" 1 '</screenshots>'
  sed '/<screenshots>/,/<\/screenshots>/d' "$info" >"$info.solidcat" || solidcat_fail "$step" "$info could not be rewritten."
  cat "$info.solidcat" >"$info" || solidcat_fail "$step" "$info could not be written."
  rm "$info.solidcat"
  solidcat_expect "$step" "$info" 0 '<screenshot'
  solidcat_expect "$step" "$info" 1 '</component>'
}
