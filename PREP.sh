# The real part-generators v0.5.2 release, unpacked where an in-app library install puts it:
# <data>/parts-libraries/<library id>/<version>/, the zip's contents as they are.
set -e
url=https://github.com/tangency-labs/solidcraft-part-generators/releases/download/v0.5.2/part-generators-0.5.2.zip
d="$RUNNER_TEMP/pg"; mkdir -p "$d"
curl -sSfL -o "$d/pg.zip" "$url"; curl -sSfL -o "$d/pg.zip.sha256" "$url.sha256"
want=$(awk '{print $1}' "$d/pg.zip.sha256"); got=$(sha256sum "$d/pg.zip" | awk '{print $1}')
[ "$want" = "$got" ] || { echo "sha256 mismatch $got"; exit 1; }
dest="$RUNNER_TEMP/home/.local/share/solidcraft/parts-libraries/tangency-labs.part-generators/0.5.2"
mkdir -p "$dest"; unzip -q "$d/pg.zip" -d "$dest"
echo "installed $(find "$dest" -name generator.toml | wc -l) generator packages at $dest (sha256 $got)"
