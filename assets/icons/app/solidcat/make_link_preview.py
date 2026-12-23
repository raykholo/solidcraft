#!/usr/bin/env python3
"""Draw link-preview.png, the 1200 x 630 picture chat apps and social sites show for SolidCat's page.

The cat-ear cube (solidcat.svg) and the sitting cat (vendor/solidcat/art/make_cat.py), on the day
theme's colors, with the name and one line in IBM Plex Sans.

Authoring tool only: run it after changing one of those, and commit the PNG. No build runs it.
Needs Python 3.11+, Pillow, and ImageMagick's `magick`:

    python3 assets/icons/app/solidcat/make_link_preview.py
"""
import io
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
W, H = 1200, 630
# assets/styles/web/loading-solidcat.css, the day theme.
TOP, BOTTOM, INK = (253, 248, 240), (234, 219, 195), (58, 44, 32)
ORANGE = (154, 68, 14)  # the cube's orange, darkened until small text reads on the background
FLOOR = 520  # the line the cube and the cat stand on

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "vendor/solidcat/art"))
import make_cat  # noqa: E402


def drawn(svg, height):
    """An SVG drawing as pixels, cut to its outline, `height` tall."""
    png = subprocess.run(["magick", "-background", "none", "-density", "576", "svg:-", "png:-"], input=svg.encode(), capture_output=True, check=True)
    image = Image.open(io.BytesIO(png.stdout)).convert("RGBA")
    image = image.crop(image.getchannel("A").getbbox())
    return image.resize((round(image.width * height / image.height), height), Image.Resampling.LANCZOS)


def sitting_cat(height):
    svg = make_cat.Svg()
    make_cat.DRAW["sit"](svg, 0)
    return drawn(svg.text(*make_cat.SIZE["sit"]), height)


def font(size, weight):
    face = ImageFont.truetype(str(ROOT / "crates/look/fonts/ibm-plex-sans/IBMPlexSans-Variable.ttf"), size)
    face.set_variation_by_axes([weight, 100])
    return face


def main():
    card = Image.new("RGB", (W, H))
    draw = ImageDraw.Draw(card, "RGBA")
    for y in range(H):
        draw.line([(0, y), (W, y)], fill=tuple(round(a + (b - a) * y / (H - 1)) for a, b in zip(TOP, BOTTOM)))
    cube = drawn((HERE / "solidcat.svg").read_text(encoding="utf-8"), 380)
    cat = sitting_cat(230)
    left, beside = 80, 80 + cube.width + 6
    draw.ellipse([left + 20, FLOOR - 26, beside + cat.width - 10, FLOOR + 18], fill=(*INK, 28))
    for image, x in ((cube, left), (cat, beside)):
        card.paste(image, (x, FLOOR - image.height), image)
    x = beside + cat.width + 40
    draw.text((x, 300), "SolidCat", font=font(104, 700), fill=INK, anchor="ls")
    draw.text((x, 362), "Open-source parametric CAD,", font=font(33, 500), fill=ORANGE, anchor="ls")
    draw.text((x, 406), "with a cat", font=font(33, 500), fill=ORANGE, anchor="ls")
    card.save(HERE / "link-preview.png", optimize=True)


if __name__ == "__main__":
    main()
