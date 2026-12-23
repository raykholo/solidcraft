#!/usr/bin/env python3
"""Put the cat's pictures beside SolidCat's web page, where its program fetches them from.

    python3 scripts/solidcat-web-pictures.py <the built site's folder>

The pictures are those of crates/ui-egui/assets/cat/web-pictures.txt. Each goes to
cat/<name>-<the first 16 digits of its SHA-256>.png, the name crates/ui-egui/build.rs gives the
program. scripts/solidcat-web-skin.sh runs this before `cargo xtask web-offline` lists the site's
files, so the pictures are kept for offline use as the others are. A program that doesn't name every
picture is another build's, and would show no cat: that fails the build. Python's standard library only.
"""
import hashlib
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
LIST = ROOT / "crates/ui-egui/assets/cat/web-pictures.txt"


def pictures():
    """(name beside the page, bytes) of each picture in the list."""
    lines = (line.strip() for line in LIST.read_text(encoding="utf-8").splitlines())
    for path in (ROOT / line for line in lines if line and not line.startswith("#")):
        data = path.read_bytes()
        yield f"cat/{path.stem}-{hashlib.sha256(data).hexdigest()[:16]}.png", data


def write(site):
    """Write the pictures to the folder `site`; returns their names."""
    programs = [path.read_bytes() for path in site.glob("*_bg.wasm")]
    if not programs:
        raise SystemExit(f"cat pictures: {site} has no program (*_bg.wasm)")
    names = []
    for name, data in pictures():
        if not all(name.encode() in program for program in programs):
            raise SystemExit(f"cat pictures: the program doesn't ask for {name}; was it built with --features solidcat from these files?")
        (site / name).parent.mkdir(exist_ok=True)
        (site / name).write_bytes(data)
        names.append(name)
    return names


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    print(f"cat pictures: {len(write(Path(sys.argv[1])))} files beside the page")
