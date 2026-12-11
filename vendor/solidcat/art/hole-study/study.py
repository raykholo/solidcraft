#!/usr/bin/env python3
"""Cat walks to a hole, peers, dives in head first, tail swishes, head peeks, and blinks.
The cat's only knowledge of the part is depth.png (see hole.py); the only other inputs are the app screenshot
(drawn under the cat) and the atlas.  No hole position is entered here."""
import sys, os, json, math, subprocess
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hole

V8 = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(V8))
ATLAS = os.path.join(REPO, "src", "cat-atlas.png")
LAY = json.load(open(os.path.join(REPO, "art", "atlas-layout.json")))
A = {a["name"]: a for a in LAY["animations"]}
CW, CH = LAY["cell_px"]; COLS = LAY["columns"]
SIZE = 0.66          # the shader's default cat size; 1 point = 1 screenshot pixel
OS = 2               # output pixels per point
FPS = 15
CROP = (500, 262, 900, 482)   # x0, y0, x1, y1 in points
CV = "/var/tmp/fleet/solidcraft-upstream/work/catart/canvas-day.png"
DEPTH = os.environ.get("DEPTH", V8 + "/depth.png")
TEX = float(os.environ.get("TEXPT", "4"))
OUTDIR = os.environ.get("OUTDIR", V8 + "/frames")


def cell_rgba(i, mult):
    """Atlas cell i, resized to the output scale: float array (h, w, 4) in 0..1, anchor (85, 104) pt."""
    key = (i, mult)
    if key in cache:
        return cache[key]
    f = SIZE * mult * OS
    w, h = round(170 * f), round(110 * f)
    raw = subprocess.run(["magick", ATLAS, "-crop", f"{CW}x{CH}+{(i % COLS) * CW}+{(i // COLS) * CH}", "+repage", "-filter", "Lanczos",
                          "-resize", f"{w}x{h}!", "-depth", "8", "rgba:-"], capture_output=True).stdout
    a = np.frombuffer(raw, np.uint8).reshape(h, w, 4).astype(float) / 255.0
    cache[key] = (a, f)
    return cache[key]


cache = {}


def bg_image():
    x0, y0, x1, y1 = CROP
    raw = subprocess.run(["magick", CV, "-crop", f"{x1-x0}x{y1-y0}+{x0}+{y0}", "+repage", "-filter", "Lanczos", "-resize", f"{OS*100}%", "-depth", "8", "rgb:-"], capture_output=True).stdout
    return np.frombuffer(raw, np.uint8).reshape((y1 - y0) * OS, (x1 - x0) * OS, 3).astype(float) / 255.0


def composite(bg, scene, st):
    """st: cell, mult, x, py (plane point y), yoff (sprite ground line below the plane point; negative = in the air), px (plane point x)."""
    a, f = cell_rgba(st["cell"], st.get("mult", 1.0))
    h, w = a.shape[:2]
    x0, y0, x1, y1 = CROP
    gx, gy = st["x"], st["py"] + st["yoff"]
    ox = int(round((gx - x0) * OS - 85 * f)); oy = int(round((gy - y0) * OS - 104 * f))
    out = bg.copy()
    # clip to frame
    sx0, sy0 = max(0, -ox), max(0, -oy); sx1, sy1 = min(w, bg.shape[1] - ox), min(h, bg.shape[0] - oy)
    if sx1 <= sx0 or sy1 <= sy0:
        return out
    sub = a[sy0:sy1, sx0:sx1]
    jj, ii = np.meshgrid(np.arange(sx0, sx1), np.arange(sy0, sy1))
    X = x0 + (ox + jj + 0.5) / OS; Y = y0 + (oy + ii + 0.5) / OS
    vis, dcat = scene.visible(X, Y, st["px"], st["py"])
    below = np.clip((Y - st["py"]) / 55.0, 0, 1)          # under the surface: darker with depth
    shade = 1.0 - 0.5 * below
    al = sub[..., 3] * vis
    rgb = sub[..., :3] * shade[..., None]
    reg = out[oy + sy0:oy + sy1, ox + sx0:ox + sx1]
    out[oy + sy0:oy + sy1, ox + sx0:ox + sx1] = reg * (1 - al[..., None]) + rgb * al[..., None]
    return out


def gait_frame(x):
    a = A["walk"]
    stride = a["speed"] * a["frames"] / a["fps"]
    cyc = max(stride * SIZE, 1.0)
    return a["first"] + int(math.floor(((x / cyc) % 1.0) * a["frames"] + 0.5)) % a["frames"]


def snap_x(x):
    a = A["walk"]
    stride = a["speed"] * a["frames"] / a["fps"]
    q = max(stride * SIZE, 1.0) / a["frames"]
    return math.floor(x / q + 0.5) * q


def plan(h):
    """The whole story, from the found hole only."""
    t = h["tex"]
    x0b, y0b, x1b, y1b = h["bbox"]
    cx = (x0b + x1b) / 2
    cy = h["centroid"][1]
    Hh = y1b - y0b
    y_w = y0b + 0.30 * Hh                                 # walk along a row of the top face that meets the hole's left rim
    x_rim = hole.left_rim_x(h, y_w)
    x_stop = x_rim - 46                                   # the nose ends up at the rim
    x_start = x_stop - 105
    assert hole.row_clear(h, y_w, x_start - 56, x_rim - 4), "the walking row is not on the top plane"
    fr = []
    P = dict
    # 1 walk (distance-locked frames, the shader's speed)
    x = x_start
    while x < x_stop:
        fr.append(P(cell=gait_frame(x), x=snap_x(x), px=x, py=y_w, yoff=0))
        x += A["walk"]["speed"] * SIZE / FPS
    for _ in range(3):
        fr.append(P(cell=A["walk"]["first"], x=x_stop, px=x_stop, py=y_w, yoff=0))
    # 2 peer
    for c in [0, 0, 1, 1, 1, 2, 2, 2, 1, 1, 2, 2, 2, 1, 1, 1]:
        fr.append(P(cell=A["peer"]["first"] + c, mult=1.0, x=x_stop, px=x_stop, py=y_w, yoff=0))
    # 3 crouch and push (pounce cells), then the hop over the rim and the head-first dive
    for c in [1, 2, 2, 2, 3, 4, 3, 12]:
        cell = 93 if c == 12 else A["pounce"]["first"] + c
        fr.append(P(cell=cell, mult=1.0, x=x_stop, px=x_stop, py=y_w, yoff=0))
    x_in, y_in = cx - 4, cy + 4                           # where it drops in: the hole's middle
    seq = [A["pounce"]["first"] + 5, A["pounce"]["first"] + 6, A["pounce"]["first"] + 6, A["pounce"]["first"] + 7, A["pounce"]["first"] + 7]
    seq += [(A["duck"]["first"] + 0, 1.273)] * 1 + [(A["duck"]["first"] + 1, 1.273)] * 2 + [(A["duck"]["first"] + 2, 1.273)] * 2 + [(A["duck"]["first"] + 3, 1.273)] * 2 + [(A["duck"]["first"] + 4, 1.273)] * 6
    nfly = 8
    for k, c in enumerate(seq):
        cell, mult = (c if isinstance(c, tuple) else (c, 1.0))
        s = min(1.0, (k + 1) / nfly)
        s2 = s * s * (3 - 2 * s)
        px = x_stop + (x_in - x_stop) * s2
        py = y_w + (y_in - y_w) * s2
        lift = -26 * 4 * s * (1 - s)
        kk = max(0, k + 1 - nfly)
        fr.append(P(cell=cell, mult=mult, x=px, px=px, py=py, yoff=lift + 1.4 * kk * kk))
    for _ in range(5):
        fr.append(None)
    # 4 tail up: the cat is below the surface inside the hole, only the tail comes up
    tx, ty = cx + 8, cy + 8
    for k in range(5):
        fr.append(P(cell=A["tail_up"]["first"] + 1, mult=1.3, x=tx, px=tx, py=ty, yoff=26 - 12 * (1 - (k / 4) ** 0.5) * 0 + (4 - k) * 9))
    for c in [0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1]:
        for _ in range(2):
            fr.append(P(cell=A["tail_up"]["first"] + c, mult=1.3, x=tx, px=tx, py=ty, yoff=26))
    for k in range(5):
        fr.append(P(cell=A["tail_up"]["first"] + 1, mult=1.3, x=tx, px=tx, py=ty, yoff=26 + (k + 1) * 11))
    for _ in range(4):
        fr.append(None)
    # 5 the head comes up behind the near rim, blinks, goes down
    y_n = hole.near_rim_y(h, cx)
    pk_py = cy + 12
    base = y_n - 3 - pk_py                                # the paws sit on the rim
    for k, (c, off) in enumerate([(0, 64), (0, 54), (0, 44), (1, 34), (1, 28), (1, 24)]):
        fr.append(P(cell=A["peek"]["first"] + c, mult=1.4, x=cx, px=cx, py=pk_py, yoff=base - 3 + off - 24 + 3))
    off = base
    for c in [1] * 6 + [2, 3, 3, 2] + [4] * 4 + [1] * 5 + [2, 3, 3, 2] + [1] * 6 + [4] * 3 + [1] * 3:
        fr.append(P(cell=A["peek"]["first"] + c, mult=1.4, x=cx, px=cx, py=pk_py, yoff=off))
    for k, c in enumerate([1, 1, 0, 0, 0, 0]):
        fr.append(P(cell=A["peek"]["first"] + c, mult=1.4, x=cx, px=cx, py=pk_py, yoff=off + (k + 1) * 9))
    for _ in range(8):
        fr.append(None)
    return fr


def main():
    D = hole.load(DEPTH)
    h = hole.find_hole(D, TEX)
    assert h is not None, "no hole found in the depth texture"
    scene = hole.Scene(D, h)
    fr = plan(h)
    bg = bg_image()
    os.makedirs(OUTDIR, exist_ok=True)
    for f in os.listdir(OUTDIR):
        os.remove(os.path.join(OUTDIR, f))
    for n, st in enumerate(fr):
        im = bg if st is None else composite(bg, scene, st)
        raw = (np.clip(im, 0, 1) * 255 + 0.5).astype(np.uint8)
        p = f"{OUTDIR}/{n:04d}.rgb"
        open(p, "wb").write(raw.tobytes())
        subprocess.run(["magick", "-size", f"{im.shape[1]}x{im.shape[0]}", "-depth", "8", f"rgb:{p}", f"{OUTDIR}/{n:04d}.png"], check=True)
        os.remove(p)
    print(len(fr), "frames", im.shape[1], "x", im.shape[0])
    json.dump(dict(frames=len(fr)), open(OUTDIR + "/n.json", "w"))


if __name__ == "__main__":
    main()
