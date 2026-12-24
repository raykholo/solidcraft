#!/usr/bin/env bash
# Makes the built page SolidCraft 3000's own: its name in the page and the web app manifest, the splash line
# under the loading bar (there from the first moment, while the app is still downloading), and a small fixed
# note saying it is a parody, with a link to the real SolidCraft.
# English until the app starts; the app then puts the splash line and the text either side of the link in the
# person's language (sc3000.web.splash, sc3000.web.note_before / note_after, every shipped locale).
# Trunk has already run `cargo xtask web-offline`, which lists each file's checksum in build.json and sw.js.
# Run that again on the finished folder after this script, or the browser won't keep the app for offline use.
set -euo pipefail
page="${1:?usage: sc3000-note.sh <index.html>}"
note='<div id="sc3000-note" style="position:fixed;left:8px;bottom:calc(8px + var(--sc3000-strip, 0px) + var(--sc3000-bars, 0px));z-index:2147483647;max-width:360px;padding:6px 10px;border-radius:6px;background:rgba(20,22,28,.88);color:#e8eaf0;font:12px/1.4 system-ui,sans-serif" dir="auto"><span id="sc3000-note-before">SolidCraft 3000 is a parody: there is no cloud and no account. The CAD underneath is the real </span><a href="https://github.com/tangency-labs/solidcraft" style="color:#8ab4ff">SolidCraft</a><span id="sc3000-note-after">, free and open source.</span></div>'
splash='<p id="sc3000-splash">SolidCraft 3000 — Now 100% in the cloud</p>'
grep -q 'id="sc3000-note"' "$page" && exit 0
python3 - "$page" "$note" "$splash" <<'PY'
import json, os, re, sys
p, note, splash = sys.argv[1:4]
s = open(p, encoding="utf-8").read()
for old, new in [
    ("<title>SolidCraft</title>", "<title>SolidCraft 3000</title>"),
    ('property="og:site_name" content="SolidCraft"', 'property="og:site_name" content="SolidCraft 3000"'),
    ('property="og:title" content="SolidCraft:', 'property="og:title" content="SolidCraft 3000:'),
    ('name="twitter:title" content="SolidCraft:', 'name="twitter:title" content="SolidCraft 3000:'),
    # A shared link leads back to this page, not to SolidCraft's.
    ('rel="canonical" href="https://solidcraft.io/"', 'rel="canonical" href="https://raykholo.github.io/solidcraft3000/"'),
    ('property="og:url" content="https://app.solidcraft.io/"', 'property="og:url" content="https://raykholo.github.io/solidcraft3000/"'),
    ('`SolidCraft failed to start:', '`SolidCraft 3000 failed to start:'),
    ('alt="SolidCraft"', 'alt="SolidCraft 3000"'),
    ('aria-label="Loading SolidCraft"', 'aria-label="Loading SolidCraft 3000"'),
]:
    s = s.replace(old, new)
# The splash line goes under the loading bar's own text; a page without that text still gets the note.
s = re.sub(r'(<p id="solidcraft_progress_text"[^>]*>.*?</p>)', lambda m: m.group(1) + "\n    " + splash, s, count=1, flags=re.S)
i = s.rfind("</body>")
if i < 0:
    sys.exit("no </body> in " + p)
open(p, "w", encoding="utf-8").write(s[:i] + note + "\n" + s[i:])
# Installed as an app, it is called SolidCraft 3000 too.
manifest = os.path.join(os.path.dirname(p), "manifest.webmanifest")
if os.path.exists(manifest):
    m = json.load(open(manifest, encoding="utf-8"))
    for key in ("name", "short_name"):
        if m.get(key) == "SolidCraft":
            m[key] = "SolidCraft 3000"
    with open(manifest, "w", encoding="utf-8") as f:
        json.dump(m, f, ensure_ascii=False, indent=2)
        f.write("\n")
PY
