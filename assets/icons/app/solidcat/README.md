# SolidCAT app icon

The cat-ear cube, drawn for SolidCAT. `solidcat-<size>.png` are made from the 512 px master with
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
name and sets the desktop Name (including the Russian Name) to SolidCAT. Icon,
desktop id and StartupWMClass keep that id because the window's app id remains
unchanged. AppImage's root desktop entry and `.DirIcon` use these same staged
resources. The shared Linux staging also gives deb, rpm, and tar packages the cat
icon and desktop name.

macOS produces `SolidCat.app`, with SolidCAT as CFBundleName and
CFBundleDisplayName and `SolidCat.icns` as CFBundleIconFile. It omits SolidCraft's
Composer catalog and CFBundleIconName so they cannot override the cat icon. The
DMG volume uses the cat icon and SolidCAT name too. Executable names, bundle ids,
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

## Optional paw pointer

`cursor-32.png` is the approved original SolidCAT paw pointer, copied unchanged
from the SolidCAT cursor mock-up. Its hot spot is (5, 9) on the 32 px grid.
Preferences > General > Pointer enables it; it is off by default.
