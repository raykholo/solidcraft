"""SolidCat must not embed or package SolidCraft's logo or icons."""
import io
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
SCANNER = ROOT / "scripts/solidcat-no-sc-marks.py"
STOCK_ONLY = '#[cfg(not(feature = "solidcat"))]'

# An embedded file that is SolidCraft's mark.
EMBED = re.compile(
    r"include_(?:bytes|str|image)!\s*\([^;]*?"
    r"(?:assets/branding/|assets/icons/app/(?!solidcat/)|assets/icons/documents/|solidcraft-mark|io\.tangencylabs\.solidcraft[\w.-]*\.(?:png|ico|icns|svg))"
)
# The mark's own coordinates, where code draws it.
DRAWN = re.compile(r"\(547\.883, 282\.66\)|\(263\.4, 55\.6\)")
ITEM = re.compile(r"^(?:pub(?:\([^)]*\))? )?(?:const|static|fn|mod) ")


def rust_sources():
    for top in ("apps", "crates"):
        for folder, folders, names in os.walk(ROOT / top):
            folders[:] = [f for f in folders if f not in ("target", "tests", "node_modules")]
            for name in names:
                if name.endswith(".rs") and not name.endswith("_tests.rs"):
                    yield pathlib.Path(folder) / name


def stock_only(lines, at):
    """Whether line `at` is in a top-level item compiled only without `solidcat`."""
    while at > 0 and not ITEM.match(lines[at]):
        at -= 1
    at -= 1
    while at >= 0 and lines[at].startswith(("#", "//")):
        if lines[at] == STOCK_ONLY:
            return True
        at -= 1
    return False


def unguarded(pattern, text):
    lines = text.splitlines()
    found = []
    for match in pattern.finditer(text):
        at = text.count("\n", 0, match.start())
        if not stock_only(lines, at):
            found.append(at + 1)
    return found


class SourceEmbedsNoMark(unittest.TestCase):
    def test_every_embed_and_drawing_of_the_mark_is_stock_only(self):
        found = []
        for path in rust_sources():
            text = path.read_text(encoding="utf-8")
            found += [f"{path.relative_to(ROOT)}:{line}" for p in (EMBED, DRAWN) for line in unguarded(p, text)]
        self.assertEqual(found, [], f"SolidCraft's mark in a SolidCat build: put it under {STOCK_ONLY}")

    def test_the_check_bites(self):
        embed = 'const A: &str = include_str!("../../assets/branding/logo/solidcraft-mark.svg");\n'
        self.assertEqual(unguarded(EMBED, embed), [1])
        self.assertEqual(unguarded(EMBED, f"{STOCK_ONLY}\n{embed}"), [])
        self.assertEqual(unguarded(EMBED, embed.replace("branding/logo/solidcraft-mark", "icons/app/solidcat/solidcat")), [])
        drawn = "/// The faces.\nconst FACES: [P; 1] = [\n    (547.883, 282.66),\n];\n"
        self.assertEqual(unguarded(DRAWN, drawn), [3])
        self.assertEqual(unguarded(DRAWN, f"{STOCK_ONLY}\n{drawn}"), [])


def scan(*paths):
    return subprocess.run([sys.executable, "-I", str(SCANNER), *map(str, paths)], capture_output=True, text=True)


class Scanner(unittest.TestCase):
    def test_stock_icons_are_found_by_content_name_bytes_and_in_archives(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = pathlib.Path(folder)
            mark = (ROOT / "assets/branding/logo/solidcraft-mark.svg").read_bytes()
            ico = (ROOT / "assets/icons/app/windows/exports/solidcraft-executable.ico").read_bytes()
            (folder / "renamed.bin").write_bytes(mark)
            (folder / "solidcraft.svg").write_bytes(b"<svg/>")
            # An executable holds an icon file's images, not the file.
            (folder / "app.exe").write_bytes(b"MZ" + bytes(100) + ico[6:])
            with zipfile.ZipFile(folder / "portable.zip", "w", zipfile.ZIP_DEFLATED) as archive:
                archive.writestr("a/logo.svg", mark)
            result = scan(folder)
            self.assertEqual(result.returncode, 1, result.stderr)
            for name in ("renamed.bin", "solidcraft.svg", "app.exe", "portable.zip!a/logo.svg"):
                self.assertIn(name, result.stdout)

    def test_solidcats_icons_pass_under_the_app_ids_name(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = pathlib.Path(folder)
            shutil.copy(ROOT / "assets/icons/app/solidcat/solidcat-256.png", folder / "io.tangencylabs.solidcraft.png")
            ico = (ROOT / "assets/icons/app/solidcat/solidcat.ico").read_bytes()
            (folder / "app.exe").write_bytes(b"MZ" + bytes(100) + ico[6:])
            result = scan(folder)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_a_packed_package_is_not_called_clean(self):
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "solidcat.AppImage"
            path.write_bytes(b"\x7fELF")
            self.assertEqual(scan(path).returncode, 2)


@unittest.skipUnless(shutil.which("bash"), "needs bash")
class PackagedIcons(unittest.TestCase):
    """The icons Linux and FreeBSD packages take (packaging/env.sh), as each edition stages them."""

    def stage(self, folder, edition):
        out = pathlib.Path(folder) / "icons"
        environment = {**os.environ, "DIST": str(pathlib.Path(folder) / "dist"), "SOLIDCRAFT_EDITION": edition}
        subprocess.run(["bash", "-c", 'set -e; . "$1"; make_icons unused "$2"', "bash", str(ROOT / "packaging/env.sh"), str(out)],
                       env=environment, check=True, capture_output=True)
        return out

    def test_solidcat_stages_no_solidcraft_mark(self):
        with tempfile.TemporaryDirectory() as folder:
            out = self.stage(folder, "solidcat")
            self.assertTrue((out / "hicolor/256x256/mimetypes/io.tangencylabs.solidcraft.part.png").is_file())
            result = scan(out)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_stock_stages_solidcrafts_icons(self):
        with tempfile.TemporaryDirectory() as folder:
            out = self.stage(folder, "")
            stock = ROOT / "assets/icons/documents/linux/exports/hicolor/256x256/mimetypes/io.tangencylabs.solidcraft.part.png"
            self.assertEqual((out / "hicolor/256x256/mimetypes" / stock.name).read_bytes(), stock.read_bytes())
            self.assertEqual(scan(out).returncode, 1)


class MacAndWindowsPackages(unittest.TestCase):
    """Those scripts only run on their own systems: hold them to their SolidCat branches."""

    def test_the_scripts_take_solidcats_art(self):
        macos = (ROOT / "packaging/macos/package.sh").read_text(encoding="utf-8")
        for needed in ("solidcat/solidcat.icns", "background-solidcat.tiff", '[ "$BUNDLE_NAME" != SolidCat ] || doc_icon="$BUNDLE_ICON"'):
            self.assertIn(needed, macos)
        windows = (ROOT / "packaging/windows/package.ps1").read_text(encoding="utf-8")
        self.assertEqual(windows.count("assets/icons/app/solidcat/solidcat.ico"), 1)
        for needed in ("solidcat') { $SolidCatIcon } else", "solidcat') { $Icon = $SolidCatIcon }"):
            self.assertIn(needed, windows)
        art = (ROOT / "assets/platforms/macos/dmg/background-solidcat.tiff").read_bytes()
        self.assertNotEqual(art, (ROOT / "assets/platforms/macos/dmg/background.tiff").read_bytes())


if __name__ == "__main__":
    unittest.main()
