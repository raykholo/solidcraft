# SolidCat app icon

The cat-ear cube, drawn for SolidCat. `solidcat-<size>.png` are made from the 512 px master with
ImageMagick (`magick icon-512.png -depth 8 -filter Lanczos -resize NxN PNG32:solidcat-N.png`; the 64 px
one is the hand-drawn 64 px file). `solidcat.ico` holds 16 to 256. `solidcat-64.rgba` is the 64 px
icon as raw straight-alpha RGBA, the window icon (`crates/ui-egui/src/edition.rs`).

## Linux and macOS bundles

Set `SOLIDCRAFT_EDITION=solidcat` in the release workflow's environment for both
`packaging/linux/package.sh` and `packaging/macos/package.sh` (including the
`--skip-build` packaging step). For example:

```sh
SOLIDCRAFT_EDITION=solidcat packaging/linux/package.sh --skip-build --formats appimage
SOLIDCRAFT_EDITION=solidcat packaging/macos/package.sh --arch aarch64 --skip-build
```

The workflow must also enable the `solidcat` Cargo feature, as it already does by
making it a default feature. This environment variable selects packaging artwork
and names only; it does not change the compiled edition. When unset, normal
SolidCraft packaging is unchanged.

Linux installs the cat PNGs under the existing `io.tangencylabs.solidcraft` icon
name and sets the desktop Name (including the Russian Name) to SolidCat. Icon,
desktop id and StartupWMClass keep that id because the window's app id remains
unchanged. AppImage's root desktop entry and `.DirIcon` use these same staged
resources. The shared Linux staging also gives deb, rpm, and tar packages the cat
icon and desktop name.

macOS produces `SolidCat.app`, with SolidCat as CFBundleName and
CFBundleDisplayName and `SolidCat.icns` as CFBundleIconFile. It omits SolidCraft's
Composer catalog and CFBundleIconName so they cannot override the cat icon. The
DMG volume uses the cat icon and SolidCat name too. Executable names, bundle ids,
file associations and release artifact filenames remain unchanged.

`solidcat.icns` contains the existing PNGs without resampling. Regenerate it
offline from the repository root using only Python's standard library:

```sh
python3 - <<'PY'
from pathlib import Path
import struct
root = Path('assets/icons/app/solidcat')
chunks = []
for tag, size in [('icp4', 16), ('icp5', 32), ('icp6', 64),
                  ('ic07', 128), ('ic08', 256), ('ic09', 512)]:
    png = (root / f'solidcat-{size}.png').read_bytes()
    chunks.append(tag.encode('ascii') + struct.pack('>I', len(png) + 8) + png)
payload = b''.join(chunks)
(root / 'solidcat.icns').write_bytes(b'icns' + struct.pack('>I', len(payload) + 8) + payload)
PY
```

The Linux, FreeBSD, and macOS scripts stop when the program they're given was built without the
`solidcat` feature: they look in the file for the text `SOLIDCAT_MARK` (`apps/solidcraft/src/lib.rs`).
The Windows script reads the program's product name.

## Windows installer

`packaging/windows/package.ps1` gives WiX `-d SolidCat=1` when `SOLIDCRAFT_EDITION=solidcat`. The
installer is then a product of its own: the name SolidCat in the Start menu and in the list of
installed apps, the folder `Program Files\SolidCat` (or `%LocalAppData%\Programs\SolidCat`), and its own
upgrade code, component ids, and registry keys. It can be installed beside SolidCraft, and each is
updated and removed on its own. SolidCat is offered for design files and `solidcraft://` links ("Open
with" and Default apps), but never makes itself their owner.

SolidCat installers from before this are SolidCraft to Windows: the new one can't tell them from a
real SolidCraft, so it leaves them installed. Remove the old "SolidCraft" entry by hand.

## Web package and link preview

`SOLIDCRAFT_EDITION=solidcat packaging/web/package.sh` builds and zips SolidCat's site.
`link-preview.png` is what chat apps and social sites show for a link to it. After changing the cube
or the cat, draw it again with `python3 assets/icons/app/solidcat/make_link_preview.py`.

## No SolidCraft marks

SolidCat shows and ships none of SolidCraft's logo or icons. The in-app marks are under
`cfg(feature = "solidcat")`, `solidcat.svg` is the SpaceMouse display's icon, and the packages give
the file types the cat-ear cube too. `packaging/tests/solidcat_marks_test.py` checks the source and
the Linux icon staging. Check a finished web build or an unpacked package with:

```sh
python3 scripts/solidcat-no-sc-marks.py <directory or file>...
```

The build stops when one of these icons is missing
or when something of SolidCraft's that a step replaces isn't there as expected. The error names the step
and the file (`scripts/solidcat-lib.sh`, `scripts/solidcat-web-skin.sh`, `packaging/env.sh`). After changing
`apps/solidcraft-web/index.html`, its manifest, or the Linux desktop files, this checks in seconds
that every step still fits:

```sh
python3 -I packaging/tests/solidcat_skin_test.py
```

## Optional paw pointer

`cursor-32.png` is the approved original SolidCat paw pointer, copied unchanged
from the SolidCat cursor mock-up. Its hot spot is (5, 9) on the 32 px grid.
Preferences > General > Pointer enables it; it is off by default.
