#!/usr/bin/env python3
"""Find SolidCraft's logo, icons, and identity in finished SolidCat output.

Usage: solidcat-no-sc-marks.py [--identity] <directory or file>...

Point it at a web dist folder or an unpacked package. Zip and tar archives are opened; an
AppImage, .dmg, .msi, .deb, or .rpm has to be unpacked first. It looks for SolidCraft's marks:

  * stock icon files by content (sha256), under any name;
  * stock icon file names holding anything but a SolidCat icon (the web app keeps the file
    names, io.tangencylabs.solidcraft.png, with the cat inside);
  * the mark inside other files: its SVG paths, the coordinates the app draws it from, and
    pieces of its images as a Windows executable or an icon container holds them.

With --identity it looks instead for a Mac or Linux package that says it is SolidCraft: an unpacked
package, an .app, an AppDir, a staged tree, or one of their files. SolidCat and SolidCraft are
installed side by side, so these must be SolidCat's own:

  * file names: the id, the commands, the package's folders;
  * in the .app and its extensions: the bundle id and the program. The design types are SolidCraft's
    (io.tangencylabs.solidcraft.design, .part, ...): naming and importing them is right, exporting
    them or being their Owner is not. No solidcraft:// links;
  * in the .desktop, metainfo, and MIME files, AppRun, the package's own description, and a Flatpak's
    manifest or metadata: the id and the commands.

A program's own bytes aren't searched: it knows SolidCraft's id for good reasons (settings it takes
over, an organization's policies). `solidcat_built` in solidcat-lib.sh checks its id.

Exit status: 0 clean, 1 found (each place is listed), 2 it could not check, or one of the
directories given has no files to look at.
"""
import fnmatch
import hashlib
import io
import plistlib
import re
import struct
import sys
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# SolidCraft's marks in this repository: the logo, the app icons, the file types' document icons,
# and the disk image art with its name.
STOCK = [
    "assets/branding/logo/*",
    "assets/branding/web/**/*",
    "assets/icons/app/linux/**/*",
    "assets/icons/app/macos/**/*",
    "assets/icons/app/windows/**/*",
    "assets/icons/documents/source/*",
    "assets/icons/documents/linux/**/*",
    "assets/icons/documents/macos/**/*",
    "assets/icons/documents/windows/**/*",
    "assets/platforms/macos/dmg/background.tiff",
]
IMAGES = {".svg", ".png", ".ico", ".icns", ".car", ".tiff", ".jpg", ".jpeg", ".webp", ".gif"}
# Lower case. The document icons' exported names (part.ico) are too common to go by name.
NAMES = ["solidcraft*", "io.tangencylabs.solidcraft*", "ai.storyteller.solidcraft*", "assets.car"]
PACKED = (".appimage", ".dmg", ".msi", ".deb", ".rpm", ".snap", ".flatpak")
SLICE = 64


def floats(*points):
    return b"".join(struct.pack("<ff", x, y) for x, y in points)


# The mark as the app's code draws it (crates/viewport app_icon.rs, crates/look glyphs.rs).
DRAWN = {
    "SVG path of the mark": [b"M547.883 282.66 L709.797 188.211", b"M727.797 593.626 L727.797 407.136"],
    "window and command line icon's outlines": [
        floats((547.883, 282.66), (709.797, 188.211), (709.797, 375.985)),
        floats((727.797, 593.626), (727.797, 407.136), (889.571, 500.381)),
    ],
    "application bar mark's outlines": [
        floats((3.5, 105.9), (177.0, 5.8), (263.4, 55.6), (263.8, 156.0), (177.0, 406.4)),
        floats((263.8, 55.9), (263.8, 156.0), (177.1, 105.9)),
    ],
}


def files_of(patterns):
    found = []
    for pattern in patterns:
        files = [p for p in ROOT.glob(pattern) if p.is_file() and p.suffix.lower() in IMAGES]
        if not files:
            raise OSError(f"no SolidCraft images match {ROOT}/{pattern}, so its marks can't be recognized")
        found += files
    return found


def pieces(data, suffix):
    """The images a container holds, as an executable's resources or a bundle would hold them."""
    if suffix == ".ico" and len(data) > 6:
        for i in range(struct.unpack_from("<H", data, 4)[0]):
            size, offset = struct.unpack_from("<II", data, 6 + 16 * i + 8)
            yield data[offset : offset + size]
    elif suffix == ".icns":
        at = 8
        while at + 8 <= len(data):
            size = struct.unpack_from(">I", data, at + 4)[0]
            if size < 8:
                break
            yield data[at + 8 : at + size]
            at += size
    else:
        yield data


def telling_slice(piece, ours):
    """A stretch of `piece` varied enough to tell it apart, and in none of SolidCat's files."""
    for start in range(len(piece) // 2, len(piece) - SLICE, SLICE):
        cut = piece[start : start + SLICE]
        if len(set(cut)) >= 32 and not any(cut in own for own in ours):
            return cut
    return None


class Marks:
    def __init__(self):
        ours = [p.read_bytes() for p in (ROOT / "assets/icons/app/solidcat").iterdir() if p.is_file()]
        ours_hashes = {hashlib.sha256(d).hexdigest() for d in ours}
        # A SolidCat image may also sit under a stock name inside an icon container of ours.
        self.ours = ours_hashes
        self.hashes = {}
        self.signatures = [(label, sig) for label, sigs in DRAWN.items() for sig in sigs]
        stock = files_of(STOCK)
        if not ours:
            raise OSError(f"no icons in {ROOT}/assets/icons/app/solidcat: run the script from the repository")
        for path in stock:
            data = path.read_bytes()
            name = path.relative_to(ROOT).as_posix()
            digest = hashlib.sha256(data).hexdigest()
            if digest in ours_hashes:
                continue
            self.hashes.setdefault(digest, name)
            # SVG and Apple's catalog are found by their paths and by content.
            if path.suffix.lower() in {".png", ".ico", ".icns", ".tiff"}:
                for piece in pieces(data, path.suffix.lower()):
                    cut = telling_slice(piece, ours)
                    if cut:
                        self.signatures.append((f"image data of {name}", cut))

    def check(self, where, data):
        """What is wrong with the file `where` holding `data`."""
        name = where.replace("\\", "/").rsplit("/", 1)[-1].lower()
        digest = hashlib.sha256(data).hexdigest()
        if digest in self.hashes:
            return [f"{where}: is SolidCraft's {self.hashes[digest]}"]
        if digest in self.ours:
            return []
        problems = []
        if Path(name).suffix in IMAGES and any(fnmatch.fnmatchcase(name, n) for n in NAMES):
            problems.append(f"{where}: a SolidCraft icon file name, and not a SolidCat icon")
        seen = set()
        for label, signature in self.signatures:
            if label not in seen and signature in data:
                seen.add(label)
                problems.append(f"{where}: holds the {label}")
        return problems


def scan(marks, where, data, depth=0):
    """(files checked, problems) for one file, and for the members of an archive."""
    lower = where.lower()
    if lower.endswith(PACKED):
        raise OSError(f"{where}: unpack it first; its contents are compressed")
    checked, problems = 1, marks.check(where, data)
    if depth < 3 and lower.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for member in archive.infolist():
                if not member.is_dir():
                    n, p = scan(marks, f"{where}!{member.filename}", archive.read(member), depth + 1)
                    checked, problems = checked + n, problems + p
    elif depth < 3 and lower.endswith((".tar", ".tar.gz", ".tgz", ".tar.xz", ".tar.bz2")):
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            for member in archive:
                if member.isfile():
                    n, p = scan(marks, f"{where}!{member.name}", archive.extractfile(member).read(), depth + 1)
                    checked, problems = checked + n, problems + p
    return checked, problems


OWN_ID = "io.github.raykholo.solidcat"
STOCK_ID = "io.tangencylabs.solidcraft"
# SolidCraft's names for the kinds of design files, which SolidCat opens too.
STOCK_TYPES = {f"{STOCK_ID}.{kind}" for kind in ("design", "part", "assembly", "drawing", "drawing-template")}
# Names of installed files and folders that belong to SolidCraft's package. SolidCraft.sym.gz, in a
# folder of SolidCat's, is not one: the program looks for that name.
STOCK_NAME = re.compile(r"(?:io\.tangencylabs|ai\.storyteller)\.solidcraft.*|solidcraft(?:-cli)?(?:\.app)?|solidcraft\w*\.appex", re.I)
# Files a desktop, a package manager, or a sandbox reads. A README may well name SolidCraft's id.
READ_BY_THE_SYSTEM = (".desktop", ".xml", ".yml", ".yaml")
READ_BY_NAME = {"AppRun", "control", ".PKGINFO", "metadata"}
# Where a Flatpak of SolidCat kept its settings when it was packed under SolidCraft's id, and AppRun's
# list of ids whose leftovers it takes away.
FORMER = re.compile(rf"~/\.var/app/{re.escape(STOCK_ID)}/data/solidcat(?=[:;\s]|$)|^OLD_DESK_IDS=.*$", re.M)
STOCK_TEXT = [
    (re.compile(re.escape(STOCK_ID)), "SolidCraft's id"),
    (re.compile(r"x-scheme-handler/solidcraft"), "takes solidcraft:// links"),
    (re.compile(r"^(?:Try)?Exec=\S*solidcraft\b(?!\.)|^command: solidcraft\b|^command=solidcraft\b|<binary>solidcraft|/usr/bin/solidcraft\b", re.M),
     "SolidCraft's command"),
    (re.compile(r"^(?:name: |Package: |pkgname = |name=)(?:solidcraft|io\.tangencylabs\S*)$", re.M), "SolidCraft's package name"),
]


def plist_identity(data):
    try:
        plist = plistlib.loads(data)
    except Exception as error:  # plistlib raises what its XML and binary readers raise
        raise OSError(f"not a readable property list ({error})") from error
    problems = []
    own = plist.get("CFBundleIdentifier", "")
    if own != OWN_ID and not own.startswith(OWN_ID + "."):
        problems.append(f"CFBundleIdentifier is {own!r}")
    if plist.get("CFBundlePackageType") == "APPL" and plist.get("CFBundleExecutable") != "SolidCat":
        problems.append(f"CFBundleExecutable is {plist.get('CFBundleExecutable')!r}")
    for link in plist.get("CFBundleURLTypes", []):
        if "solidcraft" in map(str.lower, link.get("CFBundleURLSchemes", [])):
            problems.append("takes solidcraft:// links")
    for kind in plist.get("UTExportedTypeDeclarations", []):
        if kind.get("UTTypeIdentifier", "").startswith(STOCK_ID):
            problems.append(f"exports {kind['UTTypeIdentifier']}, which is SolidCraft's: import it")
    for kind in plist.get("CFBundleDocumentTypes", []):
        if kind.get("LSHandlerRank") not in ("Alternate", "None"):
            problems.append(f"LSHandlerRank of {kind.get('CFBundleTypeName')} is {kind.get('LSHandlerRank')!r}, not Alternate")

    def strings(value):
        if isinstance(value, dict):
            value = list(value.values())
        if isinstance(value, list):
            for one in value:
                yield from strings(one)
        elif isinstance(value, str):
            yield value

    rest = {k: v for k, v in plist.items() if k not in ("CFBundleIdentifier", "UTExportedTypeDeclarations")}
    problems += [f"names {text}" for text in strings(rest) if STOCK_ID in text and text not in STOCK_TYPES]
    return problems


def identity(top, path):
    """Where the file or folder `path` inside `top` says it is SolidCraft."""
    problems = []
    if path != top and STOCK_NAME.fullmatch(path.name):
        problems.append("is a name of SolidCraft's package")
    if not path.is_file() or path.is_symlink():
        return problems
    if path.name == "Info.plist":
        return problems + plist_identity(path.read_bytes())
    if path.suffix in READ_BY_THE_SYSTEM or path.name in READ_BY_NAME:
        text = FORMER.sub("", path.read_text(encoding="utf-8", errors="replace"))
        problems += [f"has {label} ({match[0]})" for pattern, label in STOCK_TEXT if (match := pattern.search(text))]
    if path.suffix == ".desktop":
        for key in ("StartupWMClass", "Icon"):
            value = re.search(rf"^{key}=(.*)$", text, re.M)
            if not value or value[1] != OWN_ID:
                problems.append(f"{key} is {value[1] if value else 'missing'}, not {OWN_ID}")
        if path.stem != OWN_ID:
            problems.append(f"is not named {OWN_ID}.desktop, after the window's app id")
    return problems


def check_identity(arguments):
    checked, problems = 0, []
    for argument in arguments:
        top = Path(argument)
        paths = [top, *sorted(top.rglob("*"))] if top.is_dir() else [top]
        files = sum(p.is_file() for p in paths)
        if not files:
            raise OSError(f"{argument} has no files to look at")
        checked += files
        for path in paths:
            if path.is_file() and path.name.lower().endswith(PACKED):
                raise OSError(f"{path}: unpack it first; its contents are compressed")
            try:
                problems += [f"{path}: {problem}" for problem in identity(top, path)]
            except OSError as error:
                raise OSError(f"{path}: {error}") from error
    return checked, problems


def main(arguments):
    if not arguments or arguments[0] in ("-h", "--help"):
        print(__doc__, file=sys.stderr)
        return 2
    if arguments[0] == "--identity":
        try:
            checked, problems = check_identity(arguments[1:])
            if not checked:
                raise OSError("--identity needs a directory or a file")
        except OSError as error:
            print(f"could not check: {error}", file=sys.stderr)
            return 2
        for problem in problems:
            print(problem)
        print(f"{checked} files checked, {len(problems)} places that say SolidCraft")
        return 1 if problems else 0
    try:
        marks = Marks()
        checked, problems = 0, []
        for argument in arguments:
            top = Path(argument)
            # Symbolic links are skipped: a file they name inside the tree is checked as itself.
            paths = sorted(p for p in top.rglob("*") if p.is_file() and not p.is_symlink()) if top.is_dir() else [top]
            if not paths:
                raise OSError(f"{argument} has no files to look at")
            for path in paths:
                n, p = scan(marks, str(path), path.read_bytes())
                checked, problems = checked + n, problems + p
    except (OSError, zipfile.BadZipFile, tarfile.TarError) as error:
        print(f"could not check: {error}", file=sys.stderr)
        return 2
    for problem in problems:
        print(problem)
    print(f"{checked} files checked, {len(problems)} SolidCraft marks found")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
