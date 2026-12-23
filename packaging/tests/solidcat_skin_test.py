"""SolidCat's name, icon, and loading screen steps work on today's files, and stop when one is missing.

No build: each test copies the scripts and our art into a small made-up repository, and makes a
small site from the real index.html and manifest, as Trunk lays it out. So a change to the page that
a step no longer fits fails here, in seconds.
"""
import contextlib
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
WEB = ROOT / "apps/solidcraft-web"
APP_ID = "io.tangencylabs.solidcraft"
OURS = ["assets/icons/app/solidcat", "assets/styles/web"]
FILES = ["scripts/solidcat-lib.sh", "scripts/solidcat-web-skin.sh", "scripts/solidcat-no-sc-marks.py", "packaging/env.sh",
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
        self.assertEqual([p.name for p in self.site.rglob("*.solidcat")], [], "a working copy was left on the site")

    def test_a_missing_file_stops_the_build(self):
        art, styles = self.repo / "assets/icons/app/solidcat", self.repo / "assets/styles/web"
        for path, step in (
            (art / "solidcat-256.png", "icons"),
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
        self.assertIn("solidcat-web-skin.sh && cargo xtask web-offline", config)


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

    def test_linux_names(self):
        names = [f"{APP_ID}.desktop", f"{APP_ID}.workshop-links.desktop", f"{APP_ID}.metainfo.xml"]
        out = self.folder / "out"
        out.mkdir(exist_ok=True)

        def fresh():
            for name in names:
                shutil.copy(ROOT / "assets/platforms/linux" / (name + ".in" if name.endswith(".xml") else name), out / name)

        rename = f'solidcat_freedesktop_names "$2" "$2/{APP_ID}.metainfo.xml" "$APP_ID"'
        fresh()
        result = self.env(rename)
        self.assertEqual(result.returncode, 0, result.stderr)
        entry, links, info = ((out / name).read_text(encoding="utf-8") for name in names)
        self.assertIn("\nName=SolidCat\nName[ru]=SolidCat\n", entry)
        self.assertIn("\nName=SolidCat\nComment=Opens Workshop links in SolidCat\n", links)
        self.assertIn("<name>SolidCat</name>", info)
        self.assertNotIn("screenshot", info)
        self.assertTrue(info.endswith("</component>\n"))
        for name, old, step in (
            (names[0], "Name[ru]=SolidCraft", "desktop entry"),
            (names[1], "Comment=Opens Workshop links in SolidCraft", "Workshop link entry"),
            (names[2], "</screenshots>", "software center page"),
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
