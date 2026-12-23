#!/usr/bin/env python3
"""Self-test of scripts/web-programs-ahead.py without a browser: python3 -I scripts/ci/test_web_programs_ahead.py"""
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("web_programs_ahead", ROOT / "scripts/web-programs-ahead.py")
ahead = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ahead)

V, F = ahead.VERTEX_SHADER, ahead.FRAGMENT_SHADER


def link(vertex, fragment, attributes=()):
    return {"shaders": [[V, vertex], [F, fragment]], "attributes": [list(a) for a in attributes]}


def seen(*links, supported=("EXT_float_blend",)):
    return {"glsl": "WebGL GLSL ES 3.00 (OpenGL ES GLSL ES 3.0 Chromium)", "supported": list(supported), "links": list(links)}


class ListTest(unittest.TestCase):
    def test_programs_keep_their_order_and_texts_are_written_once(self):
        contents = ahead.listed(seen(link("v", "first"), link("v", "second", [(2, "b"), (1, "a")]), link("v", "first")))
        (variant,) = contents["variants"]
        self.assertEqual(variant["shaders"], ["v", "first", "second"])
        self.assertEqual([(p["vertex"], p["fragment"], p["attributes"]) for p in variant["programs"]], [(0, 1, []), (0, 2, [[1, "a"], [2, "b"]])])
        self.assertEqual((variant["glsl"], variant["with"], variant["without"]), ("WebGL GLSL ES 3.00", [], ahead.TEXT_EXTENSIONS))

    def test_the_same_programs_give_the_same_bytes(self):
        # The order in which a browser lists its extensions, and those that change no text, don't count.
        one = ahead.written(ahead.listed(seen(link("v", "é"), supported=["A", "B"])))
        self.assertEqual(one, ahead.written(ahead.listed(seen(link("v", "é"), supported=["B"]))))
        self.assertEqual(json.loads(one)["variants"][0]["shaders"][1], "é")

    def test_an_unusable_visit_is_refused(self):
        half = {"shaders": [[V, "v"]], "attributes": []}
        for links in ([], [half], [{"shaders": [[V, "v"], [F, None]], "attributes": []}]):
            with self.assertRaises(ahead.Failed):
                ahead.listed(seen(*links))

    def run_on_a_site(self, **patches):
        with tempfile.TemporaryDirectory() as folder, mock.patch.multiple(ahead, **patches):
            Path(folder, "index.html").write_text("<html>")
            old = Path(folder, ahead.FILE)
            old.write_text("an older build's")
            out = io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
                code = ahead.main([folder])
            return code, out.getvalue(), old.read_bytes() if old.exists() else None

    def test_without_chrome_or_after_a_failure_no_file_stays_and_one_line_says_so(self):
        code, said, file = self.run_on_a_site(find_chrome=lambda: None)
        self.assertEqual((code, said.count("\n"), file), (0, 1, None))
        self.assertIn("ships without", said)
        # A Chrome that isn't there, and one that ends at once.
        for chrome in (os.path.join(os.sep, "no", "chrome"), os.path.realpath(os.__file__)):
            code, said, file = self.run_on_a_site(find_chrome=lambda: chrome)
            self.assertEqual((code, said.count("\n"), file), (1, 1, None), said)

    def test_a_finished_visit_is_written(self):
        contents = ahead.listed(seen(link("v", "f")))
        code, said, file = self.run_on_a_site(find_chrome=lambda: "chrome", record=lambda *_: contents)
        self.assertEqual((code, file), (0, ahead.written(contents)))
        self.assertIn("1 programs", said)


if __name__ == "__main__":
    unittest.main()
