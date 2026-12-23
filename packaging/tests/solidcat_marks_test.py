"""SolidCat must not embed or package SolidCraft's logo or icons, or say it is SolidCraft to the system."""
import io
import os
import pathlib
import plistlib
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
            self.assertTrue((out / "hicolor/256x256/mimetypes/io.github.raykholo.solidcat.part.png").is_file())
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


STOCK, CAT = "io.tangencylabs.solidcraft", "io.github.raykholo.solidcat"
LINUX = ROOT / "assets/platforms/linux"
# Stand-ins for the compiler and the tools of each system: the real scripts run, without a build.
STAND_INS = {
    "cargo": 'while [ $# -gt 0 ]; do [ "$1" = --out ] && { mkdir -p "$(dirname "$2")"; echo sym >"$2"; }; shift; done',
    "strip": "exit 0",
    "nfpm": 'while [ $# -gt 0 ]; do [ "$1" = -f ] && cp "$2" "$KEEP/nfpm.yaml"; shift; done; exit 0',
    "appimagetool": 'a=("$@"); echo "$*" >"$KEEP/appimagetool"; cp -a "${a[$((${#a[@]}-2))]}" "$KEEP/AppDir"; echo x >"${a[$((${#a[@]}-1))]}"',
    "xcrun": "echo /stub",
    "lipo": 'case "$1" in -archs) echo arm64;; *) echo "Non-fat file: x";; esac',
    "codesign": 'echo "com.apple.security.app-sandbox flags=runtime"; echo "$*" >>"$KEEP/codesign"',
    "plutil": "exit 0",
    # The Mac script makes a Python environment for the disk image, which only a Mac can make: stop there.
    "python3": f'[ "${{1:-}}" = -m ] && exit 77; exec "{sys.executable}" "$@"',
}


def identity(*paths):
    return subprocess.run([sys.executable, "-I", str(SCANNER), "--identity", *map(str, paths)], capture_output=True, text=True)


@unittest.skipUnless(shutil.which("bash") and sys.platform == "linux", "needs bash and GNU tools")
class OwnIdentity(unittest.TestCase):
    """What the Linux and macOS scripts pack for each edition, up to the tools that need a Mac."""

    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory(dir="/dev/shm" if os.access("/dev/shm", os.W_OK) else None)
        cls.addClassCleanup(folder.cleanup)
        cls.top = pathlib.Path(folder.name)
        tools = cls.top / "tools"
        tools.mkdir()
        for name, script in STAND_INS.items():
            (tools / name).write_text(f"#!/usr/bin/env bash\n{script}\n")
            (tools / name).chmod(0o755)
        runs = [cls.start(tools, edition, system) for edition in ("solidcraft", "solidcat") for system in ("linux", "macos")]
        for (name, wanted, run) in runs:
            output = run.communicate(timeout=120)[0]
            if run.returncode != wanted:
                raise AssertionError(f"{name}: {run.returncode}, expected {wanted}\n{output[-3000:]}")

    @classmethod
    def start(cls, tools, edition, system):
        out = cls.top / f"{edition}-{system}"
        programs = out / "target" / ("release" if system == "linux" else "aarch64-apple-darwin/release")
        programs.mkdir(parents=True)
        for name in ("solidcraft", "solidcraft-cli", "solidcraft-cli-bundle", "solidcraft-thumbnail-extension", "solidcraft-preview-extension"):
            (programs / name).write_text(f'#!/bin/sh\n# solidcraft-edition:solidcat app-id:{CAT}\necho "$0" "$@"\n')
            (programs / name).chmod(0o755)
        (programs / "solidcraft.sym.gz").write_text("sym")
        environment = {**os.environ, "PATH": f"{tools}:{os.environ['PATH']}", "KEEP": str(out), "DIST": str(out / "dist"),
                       "CARGO_TARGET_DIR": str(out / "target"), "SOLIDCRAFT_VERSION": "1.2.3", "SOLIDCRAFT_BUILD_DATE": "2026-01-02",
                       "SOLIDCRAFT_EDITION": "" if edition == "solidcraft" else edition, "APPIMAGETOOL": str(tools / "appimagetool")}
        arguments = ["--skip-build"] if system == "linux" else ["--arch", "aarch64", "--skip-build"]
        run = subprocess.Popen(["bash", str(ROOT / f"packaging/{system}/package.sh"), *arguments], env=environment,
                               stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        return f"{edition} {system}", 0 if system == "linux" else 77, run

    def share(self, edition):
        return self.top / f"{edition}-linux/AppDir/usr/share"

    def app(self, edition, name):
        found, = (self.top / f"{edition}-macos").rglob(f"{name}.app")
        return found

    def test_solidcat_says_it_is_solidcat(self):
        for tree in (self.top / "solidcat-linux/AppDir", self.app("solidcat", "SolidCat"), self.top / "solidcat-linux/nfpm.yaml"):
            result = identity(tree)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for tree in (self.top / "solidcraft-linux/AppDir", self.app("solidcraft", "SolidCraft"), self.top / "solidcraft-linux/nfpm.yaml"):
            self.assertEqual(identity(tree).returncode, 1, f"SolidCraft's {tree.name} passes as SolidCat's")

    def test_the_two_packages_have_no_file_in_common(self):
        def files(edition):
            top = self.top / f"{edition}-linux/AppDir/usr"
            return {str(p.relative_to(top)) for p in top.rglob("*") if not p.is_dir()}
        self.assertEqual(files("solidcraft") & files("solidcat"), set())
        self.assertTrue({"bin/solidcat", "bin/solidcat-cli", f"share/applications/{CAT}.desktop"} <= files("solidcat"))
        self.assertEqual([p for p in files("solidcat") if "workshop-links" in p], [])

    def test_solidcrafts_files_are_the_repositorys(self):
        def filled(path):
            text = path.read_text(encoding="utf-8").replace("@VERSION@", "1.2.3").replace("@DATE@", "2026-01-02")
            return text.replace("@SHORT_VERSION@", "1.2.3")
        share, app = self.share("solidcraft"), self.app("solidcraft", "SolidCraft")
        pairs = [(share / f"applications/{STOCK}.desktop", LINUX / f"{STOCK}.desktop"),
                 (share / f"applications/{STOCK}.workshop-links.desktop", LINUX / f"{STOCK}.workshop-links.desktop"),
                 (share / f"mime/packages/{STOCK}.xml", LINUX / f"{STOCK}.mime.xml"),
                 (share / f"metainfo/{STOCK}.metainfo.xml", LINUX / f"{STOCK}.metainfo.xml.in"),
                 (self.top / "solidcraft-linux/AppDir/AppRun", ROOT / "packaging/linux/AppRun"),
                 (app / "Contents/Info.plist", ROOT / "assets/platforms/macos/Info.plist.in")]
        for name in ("Thumbnail", "Preview"):
            pairs.append((app / f"Contents/PlugIns/SolidCraft{name}.appex/Contents/Info.plist",
                          ROOT / f"assets/platforms/macos/{name}Extension.Info.plist.in"))
        for packed, source in pairs:
            with self.subTest(source.name):
                self.assertEqual(packed.read_text(encoding="utf-8"), filled(source))
        self.assertIn("gh-releases-zsync|", (self.top / "solidcraft-linux/appimagetool").read_text())
        self.assertNotIn("gh-releases-zsync|", (self.top / "solidcat-linux/appimagetool").read_text())

    def test_the_mac_app_opens_designs_and_leaves_them_to_solidcraft(self):
        stock, ours = (plistlib.loads((self.app(*edition) / "Contents/Info.plist").read_bytes())
                       for edition in (("solidcraft", "SolidCraft"), ("solidcat", "SolidCat")))
        self.assertEqual((ours["CFBundleIdentifier"], ours["CFBundleExecutable"], ours["CFBundleName"]), (CAT, "SolidCat", "SolidCat"))
        self.assertEqual(ours["UTImportedTypeDeclarations"][:len(stock["UTExportedTypeDeclarations"])], stock["UTExportedTypeDeclarations"])
        self.assertFalse({"UTExportedTypeDeclarations", "CFBundleURLTypes", "CFBundleIconName"} & set(ours))
        opened = [kind for kind in ours["CFBundleDocumentTypes"] if f"{STOCK}.design" in kind.get("LSItemContentTypes", [])]
        self.assertEqual([(kind["CFBundleTypeRole"], kind["LSHandlerRank"]) for kind in opened], [("Editor", "Alternate")])
        self.assertIn(f"--identifier {CAT}.cli", (self.top / "solidcat-macos/codesign").read_text())

    def test_the_program_and_the_packages_have_the_same_names(self):
        source = (ROOT / "crates/io/src/legacy_dir.rs").read_text(encoding="utf-8")
        for name, ours, stock in (("APP_ID", CAT, STOCK), ("PACKAGE_NAME", "solidcat", "solidcraft"), ("CLI_NAME", "solidcat-cli", "solidcraft-cli")):
            line = re.search(rf"^pub const {name}: &str = (.*);$", source, re.M)[1]
            self.assertEqual(re.findall(r'\{ "([^"]+)" \}', line), [ours, stock], name)
        marker = "# solidcat-cli wrapper written by the SolidCat AppImage"
        self.assertIn(f'CLI_MARKER="{marker}"', (self.top / "solidcat-linux/AppDir/AppRun").read_text(encoding="utf-8"))
        self.assertIn(f'"{marker}"', (ROOT / "crates/engine/src/agent_setup.rs").read_text(encoding="utf-8"))

    @unittest.skipUnless(shutil.which("update-mime-database"), "needs shared-mime-info")
    def test_both_packages_together_leave_the_file_types_and_their_icons_as_they_were(self):
        read = {}
        for name, editions in (("alone", ["solidcraft"]), ("both", ["solidcraft", "solidcat"])):
            mime = self.top / name / "mime"
            (mime / "packages").mkdir(parents=True)
            for edition in editions:
                for path in (self.share(edition) / "mime/packages").iterdir():
                    shutil.copy(path, mime / "packages")
            subprocess.run(["update-mime-database", str(mime)], check=True, capture_output=True)
            # A type both packages describe the same way is listed twice.
            read[name] = {file: set((mime / file).read_text().splitlines()) for file in ("globs2", "icons", "subclasses")}
        self.assertIn(f"application/x-solidcraft-part:{STOCK}.part", read["alone"]["icons"])
        self.assertEqual(read["alone"], read["both"])

    def test_the_appimage_takes_away_only_an_older_solidcats_menu_entry(self):
        image = self.top / "solidcat-linux/AppDir/AppRun"
        old = "[Desktop Entry]\nName={}\nExec=\"/x/old.AppImage\" %f\nIcon=" + STOCK + "\n{}"
        made = "X-SolidCraft-Generated=true\n"
        for name, mark, stays in (("SolidCat", made, False), ("SolidCraft", made, True), ("SolidCat", "", True)):
            with self.subTest(name=name, mark=mark), tempfile.TemporaryDirectory(dir=self.top) as home:
                data = pathlib.Path(home) / ".local/share"
                (data / "applications").mkdir(parents=True)
                entry, icon = data / f"applications/{STOCK}.desktop", data / f"icons/hicolor/256x256/apps/{STOCK}.png"
                entry.write_text(old.format(name, mark))
                icon.parent.mkdir(parents=True)
                icon.write_bytes(b"old")
                file = pathlib.Path(home) / "SolidCat.AppImage"
                file.write_text("")
                result = subprocess.run([str(image), "a.sc"], env={"PATH": os.environ["PATH"], "HOME": home, "APPIMAGE": str(file)},
                                        capture_output=True, text=True, check=True)
                self.assertTrue(result.stdout.endswith("/usr/bin/solidcat a.sc\n"), result.stdout)
                self.assertEqual((entry.exists(), icon.exists()), (stays, stays))
                self.assertTrue((data / f"applications/{CAT}.desktop").is_file())
                self.assertIn(str(file), (pathlib.Path(home) / ".local/bin/solidcat-cli").read_text())
                self.assertFalse((pathlib.Path(home) / ".local/bin/solidcraft-cli").exists())

    def test_the_flatpak_is_solidcats(self):
        manifest = self.top / f"{CAT}.yml"
        shutil.copy(LINUX.parents[2] / f"packaging/linux/flatpak/{STOCK}.bundle.yml", manifest)
        self.assertEqual(identity(manifest).returncode, 1)
        subprocess.run(["bash", "-c", 'set -euo pipefail; . "$1"; solidcat_flatpak "$2"; solidcat_own_identity "$2"', "bash",
                        str(ROOT / "scripts/solidcat-lib.sh"), str(manifest)], check=True, capture_output=True)
        text = manifest.read_text(encoding="utf-8")
        for needed in (f"\nid: {CAT}\n", "\ncommand: solidcat\n", f"~/.var/app/{STOCK}/data/solidcat:ro"):
            self.assertIn(needed, text)
        self.assertNotIn("workshop-links", text)

    def test_the_check_finds_each_leftover(self):
        entry, plist = f"usr/share/applications/{CAT}.desktop", "Contents/Info.plist"
        cases = [
            ("linux", entry, f"StartupWMClass={CAT}", f"StartupWMClass={STOCK}"),
            ("linux", entry, f"Icon={CAT}", "Icon=other"),
            ("linux", entry, "Exec=solidcat %f", "Exec=solidcraft %f"),
            ("linux", entry, "MimeType=", "MimeType=x-scheme-handler/solidcraft;"),
            ("linux", f"usr/share/metainfo/{CAT}.metainfo.xml", f"<id>{CAT}</id>", f"<id>{STOCK}</id>"),
            ("linux", f"usr/share/mime/packages/{CAT}.xml", f"{CAT}.part", f"{STOCK}.part"),
            ("linux", "AppRun", f"DESK_ID={CAT}", f"DESK_ID={STOCK}"),
            ("macos", plist, f"<string>{CAT}</string>", f"<string>{STOCK}</string>"),
            ("macos", plist, "UTImportedTypeDeclarations", "UTExportedTypeDeclarations"),
            ("macos", plist, "<string>Alternate</string>", "<string>Owner</string>"),
            ("macos", "Contents/PlugIns/SolidCatPreview.appex/Contents/Info.plist", f"{CAT}.preview", f"{STOCK}.preview"),
        ]
        for system, name, right, wrong in cases:
            tree = self.top / "solidcat-linux/AppDir" if system == "linux" else self.app("solidcat", "SolidCat")
            path = tree / name
            good = path.read_text(encoding="utf-8")
            self.assertIn(right, good, name)
            with self.subTest(wrong):
                try:
                    path.write_text(good.replace(right, wrong, 1), encoding="utf-8")
                    result = identity(tree)
                finally:
                    path.write_text(good, encoding="utf-8")
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertIn(path.name, result.stdout)
        for name in ("usr/bin/solidcraft-cli", f"usr/share/icons/hicolor/64x64/apps/{STOCK}.png"):
            with self.subTest(name):
                path = self.top / "solidcat-linux/AppDir" / name
                path.write_text("")
                result = identity(self.top / "solidcat-linux/AppDir")
                path.unlink()
                self.assertEqual(result.returncode, 1, result.stderr)


if __name__ == "__main__":
    unittest.main()
