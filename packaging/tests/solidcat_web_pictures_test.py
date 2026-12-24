#!/usr/bin/env python3
"""SolidCat's web site gets the cat's pictures beside the page, under the names its program has."""
import hashlib
import importlib.util
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("pictures", ROOT / "scripts/solidcat-web-pictures.py")
pictures = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pictures)


class Pictures(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.site = Path(folder.name)
        self.names = [name for name, _ in pictures.pictures()]

    def program(self, names):
        (self.site / "solidcraft-web-1234_bg.wasm").write_bytes(b"\0".join([b"\0asm", *(n.encode() for n in names)]))

    def test_each_picture_is_written_under_its_own_hash(self):
        self.program(self.names)
        self.assertEqual(pictures.write(self.site), self.names)
        self.assertIn("cat-atlas", " ".join(self.names))
        for name in self.names:
            digest = hashlib.sha256((self.site / name).read_bytes()).hexdigest()
            large = name.startswith(("cat/cat-atlas-", "cat/cat-mask-"))
            self.assertTrue(name.endswith(f"-{digest[:16]}{'.webp' if large else '.png'}"), name)
        self.assertEqual(pictures.write(self.site), self.names, "a second run on the same site")

    def test_a_program_that_asks_for_other_pictures_fails_the_build(self):
        self.program(self.names[1:])
        with self.assertRaises(SystemExit):
            pictures.write(self.site)

    def listed(self, line):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        with open(Path(folder.name) / "list.txt", "w", encoding="utf-8") as file:
            file.write(line)
        self.addCleanup(setattr, pictures, "LIST", pictures.LIST)
        pictures.LIST = Path(file.name)
        return list(pictures.pictures())

    def test_a_missing_picture_or_one_made_from_another_png_fails_the_build(self):
        lines = (line.split() for line in pictures.LIST.read_text(encoding="utf-8").splitlines() if not line.startswith("#"))
        png, webp, made_from = next(line for line in lines if len(line) == 3)
        self.assertEqual(len(self.listed(f"{png} {webp} {made_from}")), 1)
        for line in ("cat/none.png", f"{png} cat/none.webp {made_from}", f"{png} {webp} {'0' * 64}", f"{png} {webp}"):
            with self.subTest(line), self.assertRaises(SystemExit):
                self.listed(line)

    def test_the_service_worker_leaves_the_large_pictures_for_later(self):
        source = (ROOT / "xtask/src/web_offline.rs").read_text(encoding="utf-8")
        for name in (name for name in self.names if name.endswith(".webp")):
            self.assertIn(f'("cat", "{name.rsplit("-", 1)[0]}-")', source)

    def test_a_folder_without_a_program_fails_the_build(self):
        with self.assertRaises(SystemExit):
            pictures.write(self.site)

    def test_the_file_list_is_written_after_the_pictures(self):
        hooks = (ROOT / "apps/solidcraft-web/Trunk.solidcat.toml").read_text(encoding="utf-8")
        self.assertEqual(hooks.count('stage = "post_build"'), 1, "Trunk runs a stage's hooks at the same time")
        order = [hooks.index(step) for step in ("solidcat-web-skin.sh &&", "solidcat-web-pictures.py", "&& cargo xtask web-offline")]
        self.assertEqual(order, sorted(order))


if __name__ == "__main__":
    unittest.main()
