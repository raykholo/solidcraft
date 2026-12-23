"""SolidCat's name, icon, link preview, loading screen, and installer steps work on today's files, and stop when one is missing.

No build: each test copies the scripts and our art into a small made-up repository, and makes a
small site from the real index.html and manifest, as Trunk lays it out. So a change to the page that
a step no longer fits fails here, in seconds.
"""
import contextlib
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ElementTree
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
WEB = ROOT / "apps/solidcraft-web"
APP_ID = "io.tangencylabs.solidcraft"
OURS = ["assets/icons/app/solidcat", "assets/styles/web"]
FILES = ["scripts/solidcat-lib.sh", "scripts/solidcat-web-skin.sh", "scripts/solidcat-no-sc-marks.py", "packaging/env.sh",
         "packaging/web/package.sh",
         "assets/platforms/macos/dmg/background-solidcat.tiff", "assets/platforms/macos/dmg/background.tiff"]
# The marks the scan compares with. The tests only read them: links are enough.
STOCK = ["assets/branding", "assets/icons/documents", "assets/icons/app/linux", "assets/icons/app/macos", "assets/icons/app/windows"]
# In memory where there is such a folder, so a busy disk doesn't turn seconds into a minute.
FAST = "/dev/shm" if os.access("/dev/shm", os.W_OK) else None
COPIED = re.compile(r'<link data-trunk rel="copy-file" href="([^"]+)"(?: data-target-path="([^"]+)")? />')


def change(path, old, new):
    text = path.read_text(encoding="utf-8")
    if old not in text:
        raise AssertionError(f"the test is out of date: {path.name} has no {old!r}")
    path.write_text(text.replace(old, new), encoding="utf-8")


@unittest.skipUnless(shutil.which("bash"), "needs bash")
class Case(unittest.TestCase):
    """One made-up repository for the class: a test that takes a file away puts it back."""

    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory(dir=FAST)
        cls.addClassCleanup(folder.cleanup)
        cls.folder = pathlib.Path(folder.name)
        cls.repo = cls.folder / "repo"
        for name in OURS:
            shutil.copytree(ROOT / name, cls.repo / name)
        for name in FILES:
            (cls.repo / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / name, cls.repo / name)
        for name in STOCK:
            (cls.repo / name).symlink_to(ROOT / name)

    @contextlib.contextmanager
    def with_file(self, path, data):
        """`path` holding `data`, or missing for None, until the block ends."""
        whole = path.read_bytes()
        path.unlink() if data is None else path.write_bytes(data)
        try:
            yield
        finally:
            path.write_bytes(whole)

    def bash(self, *arguments, **environment):
        environment = {**os.environ, "DIST": str(self.folder / "dist"), "SOLIDCRAFT_VERSION": "0.0.0", **environment}
        return subprocess.run(["bash", *map(str, arguments)], env=environment, capture_output=True, text=True)

    def assertStops(self, result, *parts):
        self.assertNotEqual(result.returncode, 0, "it went on: " + result.stdout)
        errors = [line for line in result.stderr.splitlines() if line.startswith("error: ")]
        self.assertEqual(len(errors), 1, result.stderr)
        for part in parts:
            self.assertIn(part, errors[0])


class WebSkin(Case):
    def setUp(self):
        self.site = self.folder / "site"
        self.fresh_site()

    def fresh_site(self):
        shutil.rmtree(self.site, ignore_errors=True)
        self.site.mkdir()
        source = (WEB / "index.html").read_text(encoding="utf-8")
        for href, target in COPIED.findall(source):
            if not target.startswith("fonts"):  # megabytes the skin has no part in
                (self.site / target).mkdir(parents=True, exist_ok=True)
                shutil.copy(WEB / href, self.site / target)
        # Trunk takes its own tags out of the page.
        page = "".join(line for line in source.splitlines(keepends=True) if "<link data-trunk" not in line)
        (self.site / "index.html").write_text(page, encoding="utf-8")

    def skin(self):
        return self.bash(self.repo / "scripts/solidcat-web-skin.sh", self.site)

    def test_a_complete_site_becomes_solidcats(self):
        result = self.skin()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        page = (self.site / "index.html").read_text(encoding="utf-8")
        self.assertIn("<title>SolidCat</title>", page)
        self.assertIn('<img src="loading-logo.svg" alt="SolidCat"', page)
        self.assertNotIn("SolidCraft", page)
        self.assertEqual((self.site / "loading-logo.svg").read_bytes(), (ROOT / "assets/styles/web/loading-logo-solidcat.svg").read_bytes())
        self.assertFalse((self.site / "solidcraft-mark.svg").exists())
        self.assertIn((ROOT / "assets/styles/web/loading-solidcat.css").read_text(encoding="utf-8"), page)
        for size in (32, 256, 512):
            icon = self.site / f"icons/{size}x{size}/{APP_ID}.png"
            self.assertEqual(icon.read_bytes(), (ROOT / f"assets/icons/app/solidcat/solidcat-{size}.png").read_bytes())
        picture = (self.site / "link-preview.png").read_bytes()
        self.assertEqual(picture, (ROOT / "assets/icons/app/solidcat/link-preview.png").read_bytes())
        self.assertEqual(struct.unpack(">II", picture[16:24]), (1200, 630))
        about = "Open-source parametric CAD with a cat, in your browser or on your desktop."
        for name, content in (
            ("og:title", "SolidCat: try it in your browser"), ("twitter:title", "SolidCat: try it in your browser"),
            ("description", about), ("og:description", about), ("twitter:description", about),
            ("og:url", "https://raykholo.github.io/solidcat/"),
            ("og:image", "https://raykholo.github.io/solidcat/link-preview.png"),
            ("twitter:image", "https://raykholo.github.io/solidcat/link-preview.png"),
            ("og:image:width", "1200"), ("og:image:height", "630"),
        ):
            self.assertEqual(re.findall(rf'<meta (?:name|property)="{name}" content="([^"]*)">', page), [content], name)
        self.assertIn('<link rel="canonical" href="https://raykholo.github.io/solidcat/">', page)
        self.assertNotIn("solidcraft.io", page)
        self.assertEqual([p.name for p in self.site.rglob("*.solidcat")], [], "a working copy was left on the site")

    def test_a_missing_file_stops_the_build(self):
        art, styles = self.repo / "assets/icons/app/solidcat", self.repo / "assets/styles/web"
        for path, step in (
            (art / "solidcat-256.png", "icons"),
            (art / "link-preview.png", "link preview"),
            (styles / "loading-logo-solidcat.svg", "loading screen logo"),
            (styles / "loading-solidcat.css", "loading screen colors"),
            (self.site / "manifest.webmanifest", "installed app names"),
            (self.site / f"icons/512x512/{APP_ID}.png", "icons"),
            (self.site / "solidcraft-mark.svg", "loading screen logo"),
            (self.site / "index.html", "page names"),
        ):
            with self.subTest(path.name):
                self.fresh_site()
                with self.with_file(path, None):
                    self.assertStops(self.skin(), f"SolidCat, {step}: ", path.name, "is missing.")

    def test_an_empty_file_stops_the_build(self):
        with self.with_file(self.repo / "assets/icons/app/solidcat/solidcat-32.png", b""):
            self.assertStops(self.skin(), "icons", "solidcat-32.png", "is empty.")

    def test_a_changed_page_stops_the_build(self):
        for name, old, new, step in (
            ("index.html", "<title>SolidCraft</title>", "<title>CAD</title>", "page names"),
            # How the loading screen once kept SolidCraft's logo: the page took another file.
            ("index.html", 'src="solidcraft-mark.svg"', 'src="mark.svg"', "loading screen logo"),
            ("index.html", "</head>", "", "loading screen colors"),
            ("index.html", 'property="og:image" content="https://docs.solidcraft.io/og.png"', 'property="og:image" content="card.png"', "link preview"),
            ("index.html", 'property="og:url" content="https://app.solidcraft.io/"', "", "link preview"),
            ("index.html", 'href="icons/32x32/', 'href="icons/small/', "icons"),
            ("manifest.webmanifest", '"short_name": "SolidCraft"', '"short_name": "CAD"', "installed app names"),
        ):
            with self.subTest(old):
                self.fresh_site()
                change(self.site / name, old, new)
                self.assertStops(self.skin(), f"SolidCat, {step}: ", name, "0 times, expected 1.")

    def test_a_text_there_twice_stops_the_build(self):
        change(self.site / "index.html", "<title>SolidCraft</title>", "<title>SolidCraft</title><title>SolidCraft</title>")
        self.assertStops(self.skin(), "page names", "index.html", "2 times, expected 1.")

    def test_a_new_name_on_the_page_stops_the_build(self):
        change(self.site / "index.html", "</body>", "<p>Welcome to SolidCraft</p></body>")
        self.assertStops(self.skin(), "leftover names", "index.html", "1 times, expected 0.")

    def test_a_logo_no_step_replaces_stops_the_build(self):
        shutil.copy(ROOT / "assets/branding/logo/solidcraft-mark.svg", self.site / "splash.svg")
        result = self.skin()
        self.assertStops(result, "leftover marks")
        self.assertIn("splash.svg", result.stdout)


class WebHooks(unittest.TestCase):
    def test_the_offline_list_is_written_after_the_skin(self):
        # Trunk starts all hooks of a stage at the same time, so the order has to be in one hook.
        config = (WEB / "Trunk.solidcat.toml").read_text(encoding="utf-8")
        self.assertEqual(config.count('stage = "post_build"'), 1)
        self.assertRegex(config, r"solidcat-web-skin\.sh && (.* && )?cargo xtask web-offline")


class WebPackage(Case):
    """packaging/web/package.sh with a stand-in for trunk: it notes how it was called and lays out a small site."""

    TRUNK = """#!/usr/bin/env bash
echo "$PWD: $*" >>"$TRUNK_LOG"
case "$*" in *solidcat*) site=web-solidcat name="$SOLIDCAT_TITLE" ;; *) site=web name=SolidCraft ;; esac
mkdir -p "../../dist/$site"
echo "<title>$name</title>" >"../../dist/$site/index.html"
"""

    def package(self, edition, *arguments, title="SolidCat"):
        tools = self.folder / "tools"
        shutil.rmtree(self.repo / "dist", ignore_errors=True)
        (self.repo / "apps/solidcraft-web").mkdir(parents=True, exist_ok=True)
        tools.mkdir(exist_ok=True)
        (tools / "trunk").write_text(self.TRUNK, encoding="utf-8")
        (tools / "trunk").chmod(0o755)
        log = self.folder / "trunk.log"
        log.write_text("")
        result = self.bash(self.repo / "packaging/web/package.sh", *arguments, SOLIDCRAFT_EDITION=edition, TRUNK_LOG=str(log), SOLIDCAT_TITLE=title,
                           CARGO_TARGET_DIR=str(self.folder / "target"), PATH=f"{tools}{os.pathsep}{os.environ['PATH']}")
        return result, [line.split(": ", 1)[1] for line in log.read_text().splitlines()]

    @unittest.skipUnless(shutil.which("zip"), "needs zip")
    def test_each_edition_builds_and_zips_its_own_site(self):
        for edition, command, title in (("", "build --release", "SolidCraft"), ("solidcat", "--config Trunk.solidcat.toml build --release", "SolidCat")):
            with self.subTest(title):
                result, calls = self.package(edition)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(calls, [command])
                with zipfile.ZipFile(self.folder / "dist/solidcraft-web-0.0.0.zip") as archive:
                    self.assertIn(f"<title>{title}</title>", archive.read("solidcraft-web-0.0.0/index.html").decode())
        self.assertIn('dist = "../../dist/web-solidcat"', (WEB / "Trunk.solidcat.toml").read_text(encoding="utf-8"))

    def test_a_site_that_is_not_solidcats_is_not_zipped(self):
        self.assertStops(self.package("solidcat", title="SolidCraft")[0], "SolidCat, web page: ", "index.html", "0 times, expected 1.")
        self.assertNotEqual(self.package("solidcat", "--skip-build")[0].returncode, 0, "there is no build to package")


class Installer(unittest.TestCase):
    """The Windows installer's source as WiX reads it for each edition. WiX itself runs in packaging-lint's Windows job."""

    FOLDER = ROOT / "assets/platforms/windows"
    WIX = "{http://wixtoolset.org/schemas/v4/wxs}"

    def expand(self, name, given):
        """The file with its `<?ifdef?>`, `<?define?>`, `<?include?>`, and $(var.X) worked out."""
        out, taken = [], []
        for part in re.split(r"(<\?.*?\?>)", re.sub(r"<!--.*?-->", "", (self.FOLDER / name).read_text(encoding="utf-8"), flags=re.S)):
            word, _, rest = part[2:-2].strip().partition(" ") if part.startswith("<?") else ("", "", "")
            if word in ("ifdef", "ifndef"):
                taken.append((rest.strip() in given) == (word == "ifdef"))
            elif word == "else":
                taken[-1] = not taken[-1]
            elif word == "endif":
                taken.pop()
            elif not all(taken) or word == "xml":
                continue
            elif word == "define":
                key, _, value = rest.partition("=")
                given[key.strip()] = value.strip().strip('"')
            elif word == "include":
                out.append(re.sub(r"</?Include[^>]*>", "", self.expand(rest.strip(), given)))
            else:
                self.assertEqual(word, "", f"{name} has a <?{word}?> this test doesn't know")
                out.append(re.sub(r"\$\(var\.(\w+)\)", lambda m: given.get(m[1], m[0]), part))
        self.assertEqual(taken, [])
        return "".join(out)

    def setUp(self):
        self.stock, self.ours = (ElementTree.fromstring(self.expand("solidcraft.wxs", dict(given))) for given in ({}, {"SolidCat": "1"}))

    def all(self, tree, tag):
        return list(tree.iter(self.WIX + tag))

    def values(self, tree):
        return {(e.get("Root"), e.get("Key"), e.get("Name")) for e in self.all(tree, "RegistryValue")}

    def test_everything_the_user_sees_says_solidcat(self):
        package, = self.all(self.ours, "Package")  # its Name is the uninstall entry's
        folder, = (e for e in self.all(self.ours, "Directory") if e.get("Id") == "INSTALLFOLDER")
        shortcut, = self.all(self.ours, "Shortcut")
        self.assertEqual([e.get("Name") for e in (package, folder, shortcut)], ["SolidCat"] * 3)
        for element in self.ours.iter():
            for name, value in element.attrib.items():
                self.assertNotIn("SolidCraft", value, f"{element.tag} {name}")
        words = (self.FOLDER / "solidcraft.en-us.wxl", self.FOLDER / "solidcat.en-us.wxl")
        stock, ours = ({e.get("Id"): e for e in ElementTree.parse(path).getroot()} for path in words)
        self.assertEqual(set(ours), {name for name, e in stock.items() if "SolidCraft" in e.get("Value")})
        for name, e in ours.items():
            self.assertEqual(stock[name].get("Overridable"), "yes")
            self.assertNotIn("SolidCraft", e.get("Value"))

    def test_solidcat_shares_nothing_with_an_installed_solidcraft(self):
        def codes(tree):
            return [e.get(name) for e in tree.iter() for name in ("UpgradeCode", "Guid") if e.get(name)]

        self.assertEqual(len(codes(self.ours)), len(set(codes(self.ours))))
        self.assertEqual(len(codes(self.ours)), len(codes(self.stock)))
        self.assertEqual(set(codes(self.stock)) & set(codes(self.ours)), set())
        self.assertEqual(self.values(self.stock) & self.values(self.ours), set())
        # A ProgId element's Extension takes the file type over: SolidCat has none.
        self.assertEqual([len(self.all(tree, "Extension")) for tree in (self.stock, self.ours)], [5, 0])
        removed = [e.get("Name") for e in self.all(self.ours, "RemoveFile")]
        self.assertEqual(removed, ["SolidCat.lnk"])

    def test_solidcraft_keeps_its_identity(self):
        package, = self.all(self.stock, "Package")
        self.assertEqual((package.get("Name"), package.get("UpgradeCode")), ("SolidCraft", "6A145FD6-D285-428D-AE84-A69570CDF4DB"))
        self.assertIn(("HKMU", r"Software\SolidCraft", "InstallDir"), self.values(self.stock))

    def test_the_app_reads_the_record_the_installer_writes(self):
        self.assertIn(("HKMU", r"Software\SolidCat", "InstallDir"), self.values(self.ours))
        self.assertIn(r'SOLIDCAT { r"Software\SolidCat" }', (ROOT / "crates/ui-egui/src/update.rs").read_text(encoding="utf-8"))

    def test_the_package_script_asks_for_the_edition(self):
        script = (ROOT / "packaging/windows/package.ps1").read_text(encoding="utf-8")
        for needed in ("'-d', 'SolidCat=1', '-loc'", "assets/platforms/windows/solidcat.en-us.wxl", '-d "IconPath=$Icon" @WixEdition'):
            self.assertIn(needed, script)


class Packages(Case):
    def env(self, script="true", edition="solidcat"):
        return self.bash("-c", f'set -euo pipefail; . "$1"; {script}', "bash", self.repo / "packaging/env.sh", self.folder / "out",
                         SOLIDCRAFT_EDITION=edition)

    def test_a_package_without_the_whole_icon_set_stops_before_the_build(self):
        self.assertEqual(self.env().returncode, 0)
        for name in ("solidcat-16.png", "solidcat-512.png", "solidcat.ico", "solidcat.icns"):
            with self.subTest(name):
                with self.with_file(self.repo / "assets/icons/app/solidcat" / name, None):
                    self.assertStops(self.env("echo went on"), "SolidCat, icon set: ", name, "is missing.")
                    self.assertEqual(self.env(edition="").returncode, 0, "SolidCraft's package needs none of ours")

    def test_a_mistyped_edition_stops(self):
        self.assertStops(self.env(edition="SolidCat"), 'SOLIDCRAFT_EDITION is "SolidCat"')

    def test_a_program_built_without_the_feature_stops(self):
        program = self.folder / "solidcraft"
        check = f"solidcat_built '{program}'; echo went on"
        source = (ROOT / "apps/solidcraft/src/lib.rs").read_text(encoding="utf-8")
        mark, = re.findall(r'#\[cfg\(feature = "solidcat"\)\]\nconst SOLIDCAT_MARK: &str = "([^"]+)";', source)
        self.assertIn("black_box(SOLIDCAT_MARK)", source)
        program.write_bytes(b"\x7fELF\x00\xff\n" + mark.encode() + b"\x00\xfe")
        self.assertEqual(self.env(check).stdout, "went on\n")
        program.write_bytes(b"\x7fELF\x00\xff\nSolidCat Dark\x00\xfe")  # a theme's name, which every edition has
        self.assertStops(self.env(check), "SolidCat, program: ", str(program), "was built without the solidcat feature.")
        program.unlink()
        self.assertStops(self.env(check), "SolidCat, program: ", "is missing.")

    def test_every_unix_package_checks_the_program(self):
        for system, checks in (("linux", 1), ("freebsd", 1), ("macos", 2)):  # macOS: --build-only too
            with self.subTest(system):
                script = (ROOT / f"packaging/{system}/package.sh").read_text(encoding="utf-8")
                self.assertEqual(len(re.findall(r'solidcat_built "[^"]*/solidcraft"', script)), checks)
                self.assertLess(script.rindex("solidcat_built"), script.index('rm -rf "$WORK"'), "before anything is packaged")

    def test_linux_names(self):
        cat = "io.github.raykholo.solidcat"
        names = [f"applications/{cat}.desktop", f"mime/packages/{cat}.xml", f"metainfo/{cat}.metainfo.xml"]
        out = self.folder / "out"

        def fresh():
            for name, source in zip(names, (".desktop", ".mime.xml", ".metainfo.xml.in")):
                (out / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy(ROOT / f"assets/platforms/linux/{APP_ID}{source}", out / name)

        rename = 'solidcat_freedesktop "$2"'
        fresh()
        result = self.env(rename)
        self.assertEqual(result.returncode, 0, result.stderr)
        entry, types, info = ((out / name).read_text(encoding="utf-8") for name in names)
        self.assertIn("\nName=SolidCat\nName[ru]=SolidCat\n", entry)
        self.assertIn(f"\nStartupWMClass={cat}\n", entry)
        self.assertIn(f"\nIcon={cat}\n", entry)
        self.assertIn("\nExec=solidcat %f\n", entry)
        self.assertIn('<mime-type type="application/x-solidcraft">', types)
        self.assertIn(f"<id>{cat}</id>", info)
        self.assertIn("<name>SolidCat</name>", info)
        self.assertNotIn("screenshot", info)
        self.assertTrue(info.endswith("</component>\n"))
        for name, old, step in (
            (names[0], "Name[ru]=SolidCraft", "desktop entry"),
            (names[2], "<name>SolidCraft</name>", "software center page"),
        ):
            with self.subTest(old):
                fresh()
                change(out / name, old, "")
                self.assertStops(self.env(rename), f"SolidCat, {step}: ", name, "0 times, expected 1.")

    def test_the_disk_images_read_me_still_fits(self):
        # packaging/macos/package.sh only runs on a Mac: run its read-me steps on the real file.
        script = (ROOT / "packaging/macos/package.sh").read_text(encoding="utf-8")
        steps = [line.strip() for line in script.splitlines() if line.strip().startswith(("solidcat_copy ", "solidcat_replace "))]
        self.assertEqual(len(steps), 3)
        readme = ROOT / "assets/platforms/macos/README.txt"
        result = self.env(f"mkdir -p \"$2\"; DMG_README='{readme}'; WORK=\"$2\"; " + "; ".join(steps))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotIn("SolidCraft", (self.folder / "out/README.txt").read_text(encoding="utf-8"))


class Scan(unittest.TestCase):
    def test_the_link_preview_card_is_known(self):
        with tempfile.TemporaryDirectory(dir=FAST) as folder:
            shutil.copy(ROOT / "assets/branding/web/source/og.png", pathlib.Path(folder) / "card.png")
            self.assertEqual(self.scan(folder).returncode, 1)

    def scan(self, *paths):
        return subprocess.run([sys.executable, "-I", str(ROOT / "scripts/solidcat-no-sc-marks.py"), *map(str, paths)],
                              capture_output=True, text=True)

    def test_a_folder_without_files_is_not_called_clean(self):
        with tempfile.TemporaryDirectory(dir=FAST) as folder:
            empty, full = pathlib.Path(folder) / "empty", pathlib.Path(folder) / "full"
            empty.mkdir()
            full.mkdir()
            (full / "a.txt").write_text("a")
            self.assertEqual(self.scan(full).returncode, 0)
            for paths in ([empty], [full, empty]):
                result = self.scan(*paths)
                self.assertEqual(result.returncode, 2, result.stdout)
                self.assertIn(f"{empty} has no files to look at", result.stderr)


if __name__ == "__main__":
    unittest.main()
