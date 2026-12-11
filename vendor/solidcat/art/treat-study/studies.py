#!/usr/bin/env python3
"""Treat study and bowl study: atlas cells composited on the real app screenshot.
Same scale as the earlier studies: 2 px per point, cat size 0.66, 25 fps; walk 42 pt/s, trot 150 pt/s (the shader's speeds).
usage: studies.py treat|bowl"""
import json, math, os, subprocess, sys
import numpy as np

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# renders go to OUTDIR (not the repo); the background is a real screenshot of the app
HERE = os.environ.get("OUTDIR", "/var/tmp/fleet/solidcraft-upstream/work/catart/v9-treat")
CANVAS = os.environ.get("CANVAS", "/var/tmp/fleet/solidcraft-upstream/work/catart/canvas-day.png")
ATLAS = os.environ.get("ATLAS", REPO + "/src/cat-atlas.png")
LAY = json.load(open(REPO + "/art/atlas-layout.json"))
A = {a["name"]: a for a in LAY["animations"]}
CW, CH, COLS = LAY["cell_px"][0], LAY["cell_px"][1], LAY["columns"]
SC, K, FPS = 2, 0.66, 25
DT = 1.0 / FPS
FONT = "/usr/share/fonts/open-sans/OpenSans-Regular.ttf"
WORK = HERE + "/work"
os.makedirs(WORK, exist_ok=True)


def run(*a, **kw):
    return subprocess.run(list(a), check=True, **kw)


def raw(path, w=None, h=None):
    args = ["magick", path]
    if w:
        args += ["-filter", "Lanczos", "-resize", f"{w}x{h}!"]
    args += ["-depth", "8", "rgba:-"]
    data = subprocess.run(args, capture_output=True, check=True).stdout
    if not w:
        w, h = map(int, subprocess.run(["magick", "identify", "-format", "%w %h", path], capture_output=True, text=True, check=True).stdout.split())
    return np.frombuffer(data, np.uint8).reshape(h, w, 4).copy()


CELLS = {}


def cell(n, mult=1.0):
    key = (n, mult)
    if key not in CELLS:
        p = f"{WORK}/cell-{n:03d}.png"
        if not os.path.exists(p):
            run("magick", ATLAS, "-crop", f"{CW}x{CH}+{(n % COLS) * CW}+{(n // COLS) * CH}", "+repage", p)
        CELLS[key] = raw(p, round(CW / 1.5 * K * mult * SC), round(CH / 1.5 * K * mult * SC))
    return CELLS[key]


def blend(img, spr, left, top, alpha=1.0):
    H, W = img.shape[:2]
    h, w = spr.shape[:2]
    x0, y0, x1, y1 = max(left, 0), max(top, 0), min(left + w, W), min(top + h, H)
    if x1 <= x0 or y1 <= y0:
        return
    s = spr[y0 - top:y1 - top, x0 - left:x1 - left].astype(np.float32)
    a = s[..., 3:4] / 255.0 * alpha
    d = img[y0:y1, x0:x1, :3].astype(np.float32)
    img[y0:y1, x0:x1, :3] = np.clip(s[..., :3] * a + d * (1 - a) + 0.5, 0, 255).astype(np.uint8)


def stamp(img, n, ax, ay, wx, wy, flip=False, mult=1.0, alpha=1.0):
    """Cell n with its cell point (ax, ay) on world point (wx, wy) (crop points)."""
    c = cell(n, mult)
    pt = K * mult * SC
    if flip:
        c = c[:, ::-1]
        ax = CW / 1.5 - ax
    blend(img, c, int(round(wx * SC - ax * pt)), int(round(wy * SC - ay * pt)), alpha)


# ---------- small hand-made sprites ----------
def sprite(name, draw, w, h):
    p = f"{WORK}/{name}.png"
    run("magick", "-size", f"{w*4}x{h*4}", "xc:none", *draw, "-filter", "Lanczos", "-resize", f"{w}x{h}!", p)
    return raw(p)


def pointer_sprite():
    pts = [(0, 0), (0, 16), (4, 12.2), (7, 19), (10, 17.6), (7.2, 11.4), (12, 11.2)]
    ox = oy = 2
    poly = " ".join(f"{(x + ox) * SC * 4:.1f},{(y + oy) * SC * 4:.1f}" for x, y in pts)
    sh = " ".join(f"{(x + ox + 1.2) * SC * 4:.1f},{(y + oy + 1.6) * SC * 4:.1f}" for x, y in pts)
    w, h = 18 * SC, 24 * SC
    return sprite("pointer", ["-fill", "#00000040", "-draw", f"polygon {sh}", "-fill", "white", "-stroke", "#1b1b20", "-strokewidth", str(1.3 * SC * 4 / 2),
                              "-draw", f"polygon {poly}"], w, h), (ox * SC, oy * SC)


def kibble_sprite():
    return sprite("kibble", ["-fill", "#b9753c", "-stroke", "#6e4119", "-strokewidth", "3", "-draw", "ellipse 24,24 18,14 0,360",
                             "-stroke", "none", "-fill", "#6e4119", "-draw", "circle 22,22 3,3"], 6 * SC, 6 * SC), (3 * SC, 3 * SC)


def label_sprite(text):
    p = f"{WORK}/label-{text}.png"
    run("magick", "-background", "none", "-font", FONT, "-pointsize", str(7.5 * SC), "-fill", "#2f2f38", "-stroke", "#ffffffd0", "-strokewidth", "3",
        f"label:{text}", "(", "-background", "none", "-font", FONT, "-pointsize", str(7.5 * SC), "-fill", "#2f2f38", "-stroke", "none", f"label:{text}", ")",
        "-gravity", "center", "-compose", "over", "-composite", "-bordercolor", "none", "-border", "4", p)
    return raw(p)


def ease(t):
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


# ---------- gaits: the shader's distance-locked frame choice ----------
def gait_cell(name, s_world):
    a = A[name]
    stride_cell = a["speed"] * a["frames"] / a["fps"]
    cyc = stride_cell * K
    return a["first"] + int(math.floor(((s_world / cyc) % 1.0) * a["frames"] + 0.5)) % a["frames"]


WALK, TROT = A["walk"]["speed"] * K, A["run"]["speed"] * K     # 42 and 150 pt/s


def travel(x0, x1, walk_in=0.3, walk_out=25.0):
    """Frames of a cat going from x0 to x1: walks, then trots, then walks the last walk_out points.
    Returns [(x, cell)], the facing is the sign of x1 - x0."""
    d = 1 if x1 > x0 else -1
    x, s, out = x0, 0.0, []
    t = 0.0
    while (x1 - x) * d > 0.01:
        remaining = (x1 - x) * d
        gait = "walk" if (t < walk_in or remaining <= walk_out) else "run"
        v = WALK if gait == "walk" else TROT
        step = min(v * DT, remaining)
        x += d * step
        s += step
        t += DT
        out.append((x, gait_cell(gait, s)))
    return out


def hold(cellno, secs):
    return [cellno] * max(1, round(secs * FPS))


# ---------- the frame writer ----------
def write(name, frames_fn, n, bg, crop_w, crop_h, strip_keys, label_note=""):
    outdir = f"{HERE}/frames-{name}"
    os.makedirs(outdir, exist_ok=True)
    for f in os.listdir(outdir):
        os.remove(f"{outdir}/{f}")
    imgs = []
    for i in range(n):
        img = bg.copy()
        frames_fn(img, i)
        imgs.append(img)
    # the loop: the last frames cross-fade into the first, so the cut is not a pop
    fade = 8
    for k in range(fade):
        w = (k + 1) / (fade + 1)
        j = n - fade + k
        imgs[j] = np.clip(imgs[j].astype(np.float32) * (1 - w) + imgs[k].astype(np.float32) * w + 0.5, 0, 255).astype(np.uint8)
    H, W = bg.shape[:2]
    for i, img in enumerate(imgs):
        run("magick", "-size", f"{W}x{H}", "-depth", "8", "rgba:-", f"{outdir}/{i:04d}.png", input=img.tobytes())
    gif = f"{HERE}/{name}-study.gif"
    run("magick", "-delay", str(int(round(100 / FPS))), "-loop", "0", f"{outdir}/*.png", "-layers", "OptimizePlus", "+dither", "-colors", "128", gif)
    size = os.path.getsize(gif)
    print(f"{gif}: {size/1e6:.2f} MB, {n} frames, {n/FPS:.2f} s at {FPS} fps, {W}x{H} px")
    tiles = []
    for k, p in enumerate(strip_keys):
        t = f"{WORK}/{name}-tile{k}.png"
        run("magick", f"{outdir}/{p:04d}.png", "-resize", "60%", "-bordercolor", "#444", "-border", "1", t)
        tiles.append(t)
    run("magick", *tiles[:3], "+append", f"{WORK}/{name}-r1.png")
    run("magick", *tiles[3:], "+append", f"{WORK}/{name}-r2.png")
    run("magick", f"{WORK}/{name}-r1.png", f"{WORK}/{name}-r2.png", "-append", f"{HERE}/{name}-strip.png")
    print("strip frames", strip_keys)
    if size > 4_000_000:
        print("WARNING over 4 MB")


def background(x0, y0, w, h):
    p = f"{WORK}/bg-{x0}-{y0}.png"
    run("magick", CANVAS, "-crop", f"{w}x{h}+{x0}+{y0}", "+repage", "-filter", "Lanczos", "-resize", f"{SC*100}%", p)
    return raw(p)


PTR, PTR_TIP = pointer_sprite()
KIB, KIB_C = kibble_sprite()


def draw_pointer(img, x, y, scale=1.0):
    spr = PTR
    if scale != 1.0:
        h, w = spr.shape[:2]
        nw, nh = int(w * scale), int(h * scale)
        p = f"{WORK}/pointer-s{int(scale*100)}.png"
        if not os.path.exists(p):
            run("magick", f"{WORK}/pointer.png", "-filter", "Lanczos", "-resize", f"{nw}x{nh}!", p)
        spr = raw(p)
        tip = (PTR_TIP[0] * scale, PTR_TIP[1] * scale)
    else:
        tip = PTR_TIP
    blend(img, spr, int(round(x * SC - tip[0])), int(round(y * SC - tip[1])))


# =====================================================================
def treat_study():
    CX, CY, CWID, CHT = 540, 596, 400, 165
    FLOOR = 110.0
    bg = background(CX, CY, CWID, CHT)
    TREATM = A["treat"]["size_mult"]
    gd = A["treat"]["ground_dy_pt"][1] * K * TREATM     # centre-to-underside, world points
    tx = 300.0
    P = (tx, 50.0)                                       # the click
    T = A["treat"]["first"]
    S, E, H_, LP, STR = A["sit"]["first"], A["eat"]["first"], A["happy"]["first"], A["loaf"]["first"], A["stretch"]["first"]
    NOSE = A["eat"]["nose_pt"][0] - 85
    cat_eat_x = tx - NOSE * K + 4.0
    x_start = 70.0

    # ---- the cat's timeline as a list of (cell, x, flip) per frame
    cat = []
    cat += [(S + (k // 6) % 4, x_start) for k in range(round(1.2 * FPS))]            # sits, tail sways (4 fps)
    cat += [(S + 7, x_start)] * round(0.3 * FPS)                                       # ears forward: it noticed
    cat += [(STR, x_start)] * round(0.14 * FPS)                                        # rises
    cat += [(c, x) for x, c in travel(x_start, cat_eat_x - 22.0, walk_in=0.28, walk_out=22.0)]
    t_arrive = len(cat)
    cat += [(E, cat_eat_x)] * round(0.28 * FPS)
    chew = [E + 1, E + 2, E + 1, E + 2, E + 1, E + 2]
    t_chew0 = len(cat)
    for c in chew:
        cat += [(c, cat_eat_x)] * round(0.2 * FPS)
    t_chew_end = len(cat)
    cat += [(STR + 7, cat_eat_x)] * round(0.2 * FPS)                                   # looks up, settling
    cat += [(S, cat_eat_x)] * round(0.28 * FPS)
    cat += [(H_, cat_eat_x)] * round(0.36 * FPS)                                       # slow blink
    cat += [(H_ + 1, cat_eat_x)] * round(0.62 * FPS)
    cat += [(H_, cat_eat_x)] * round(0.3 * FPS)
    cat += [(LP, cat_eat_x)] * round(0.26 * FPS)                                       # settles into a loaf and purrs
    cat += [(LP + 1, cat_eat_x)] * round(0.26 * FPS)
    cat += [(LP + 2, cat_eat_x)] * round(0.26 * FPS)
    N = len(cat) + 8
    cat += [cat[-1]] * 8
    t_second_chew = t_chew0 + 2 * round(0.2 * FPS)
    print("treat study frames", N, "arrive", t_arrive, "chew0", t_chew0, "chew end", t_chew_end)

    # ---- the pointer: glides in, clicks, goes away
    def pointer(i):
        t = i * DT
        a = (400.0, -10.0)
        if t < 0.85:
            u = ease(t / 0.85)
            return (a[0] + (P[0] - a[0]) * u, a[1] + (P[1] - a[1]) * u, 1.0)
        if t < 0.95:                                                                    # the click: a small press
            return (P[0], P[1], 0.88 if t < 0.91 else 0.94)
        if t < 1.35:
            return (P[0], P[1], 1.0)
        u = ease((t - 1.35) / 0.9)
        if u >= 1:
            return None
        return (P[0] + 60 * u, P[1] - 70 * u, 1.0)

    # ---- the treat: dropped at the click, one bounce
    G = 760.0
    t_drop = 0.95
    h0 = (FLOOR - gd) - P[1]
    t_fall = math.sqrt(2 * h0 / G)
    vimp = G * t_fall
    vb = 0.34 * vimp
    t_bounce = 2 * vb / G

    def treat_state(i):
        """(cell, y centre, angle-free) or None."""
        t = i * DT - t_drop
        if t < 0:
            return None
        if i >= t_chew_end:
            return None
        if t < t_fall:
            return (T, P[1] + 0.5 * G * t * t)
        t2 = t - t_fall
        if t2 < t_bounce:
            return (T, FLOOR - gd - (vb * t2 - 0.5 * G * t2 * t2))
        return (T + 2 if i >= t_second_chew else T + 1, FLOOR - gd)

    def frame(img, i):
        ts = treat_state(i)
        if ts:
            cellno, y = ts
            stamp(img, cellno, 85, 55, tx, y, mult=TREATM)
        c, x = cat[i]
        stamp(img, c, 85, 104, x, FLOOR)
        p = pointer(i)
        if p:
            draw_pointer(img, *p)

    write("treat", frame, N, bg, CWID, CHT, [int(0.4 * FPS), int(1.2 * FPS), t_arrive - 14, t_chew0 + 8, t_chew_end + 12, N - 18])


# =====================================================================
def bowl_study():
    CX, CY, CWID, CHT = 1020, 560, 260, 220
    FLOOR = 175.0
    bg = background(CX, CY, CWID, CHT)
    BX = 190.0                                       # bowl centre, crop points (abs 1210, 56 pt in from the right edge)
    B = A["bowl"]["first"]
    S, E, LK, STR, LP = A["sit"]["first"], A["eat"]["first"], A["lookup"]["first"], A["stretch"]["first"], A["loaf"]["first"]
    NOSE = (A["eat"]["nose_pt"][0] - 85) * K
    eat_x = BX - 6.0 - NOSE                          # nose over the near half of the bowl
    sit_x = BX - 40.0
    RIM = FLOOR - (104 - 78) * K                     # rim height, world
    sec = lambda s: round(s * FPS)

    # kibble pieces: fall from the top of the view into the bowl
    G = 760.0
    pieces = []
    for k in range(8):
        t0 = 0.15 + 0.15 * k
        px = BX + [-8, 4, -2, 9, -10, 1, 7, -5][k]
        top = -6.0
        fall = math.sqrt(2 * (RIM - 2 - top) / G)
        pieces.append((t0, px, top, fall))
    land = [p[0] + p[3] for p in pieces]
    # bowl cell over time: filled by kibble, eaten down, the time-lapse, emptied
    t_half_fill = land[3]
    t_full = land[7]

    # ---- cat timeline
    cat = []     # (cell, x, flip) or None
    cat += [None] * sec(0.3)
    t_in = len(cat)
    for x, c in travel(-38.0, eat_x - 22.0, walk_in=0.15, walk_out=20.0):
        cat.append((c, x, False))
    t_arrive = len(cat)
    for c, secs in ((E, 0.22),):
        cat += [(c, eat_x, False)] * sec(secs)
    t_chew0 = len(cat)
    for c in [E + 1, E + 2, E + 1, E + 2, E + 1]:
        cat += [(c, eat_x, False)] * sec(0.2)
    t_chew_end = len(cat)
    cat += [(STR + 7, eat_x, False)] * sec(0.16)
    t_out = len(cat)
    for x, c in travel(eat_x, -44.0, walk_in=0.55, walk_out=0.0):     # wanders off to the left
        cat.append((c, x, True))
    t_gone = len(cat)
    # time-lapse and return
    t_later0 = t_gone
    t_later1 = t_later0 + sec(1.0)
    cat += [None] * sec(0.1)
    t_back = len(cat)
    for x, c in travel(-38.0, sit_x - 4.0, walk_in=0.15, walk_out=16.0):
        cat.append((c, x, False))
    cat += [(STR + 7, sit_x, False)] * sec(0.15)
    cat += [(S, sit_x, False)] * sec(0.15)
    t_sit = len(cat)
    # sits by the empty bowl: looks at it, now, and then glances up at the pointer
    glances = []
    seq = [(LK, 0.6), (LK + 1, 0.2), (LK + 2, 0.6), (LK + 1, 0.2), (LK, 0.5), (LK + 1, 0.2), (LK + 2, 0.5), (LK + 1, 0.2), (LK, 0.2)]
    for c, secs in seq:
        cat += [(c, sit_x, False)] * sec(secs)
    N = len(cat)
    print("bowl study frames", N, N / FPS, "s", dict(t_in=t_in, arrive=t_arrive, chew0=t_chew0, out=t_out, gone=t_gone, back=t_back, sit=t_sit))

    # the pointer: rests above the bowl; moves a little twice and the cat glances up each time
    g1 = t_sit + sec(0.6 + 0.2)
    g2 = g1 + sec(0.6 + 0.2 + 0.5 + 0.2)
    base = (BX - 12.0, 52.0)

    def pointer(i):
        if i < t_back - sec(0.2):
            return None
        u0 = min((i - (t_back - sec(0.2))) / sec(0.6), 1.0)
        if u0 < 1:                                                # slides in from the top right
            e = ease(u0)
            return (CWID + 20 + (base[0] - CWID - 20) * e, -20 + (base[1] + 20) * e, 1.0)
        x, y = base
        for g, dx, dy in ((g1 - sec(0.35), -26.0, 22.0), (g2 - sec(0.35), 30.0, -14.0)):
            if i >= g:
                e = ease((i - g) / sec(0.45))
                x, y = x + dx * e, y + dy * e
        return (x, y, 1.0)

    lapse = label_sprite("later")

    def frame(img, i):
        t = i * DT
        mix = 0.0
        if t < land[3]:
            b = B + 2
        elif t < land[7]:
            b = B + 1
        elif i < t_chew0 + sec(0.6):
            b = B
        elif i < t_later0 + sec(0.15):
            b = B + 1
        else:
            b = B + 1                                   # the time-lapse: half dissolves to empty
            mix = ease((i - (t_later0 + sec(0.15))) / sec(0.5))
        stamp(img, b, 85, 104, BX, FLOOR)
        if mix > 0:
            stamp(img, B + 2, 85, 104, BX, FLOOR, alpha=mix)
        for (t0, px, top, fall) in pieces:
            u = t - t0
            if 0 <= u < fall:
                blend(img, KIB, int(round(px * SC - KIB_C[0])), int(round((top + 0.5 * G * u * u) * SC - KIB_C[1])))
        if cat[i]:
            c, x, flip = cat[i]
            stamp(img, c, 85, 104, x, FLOOR, flip=flip)
        p = pointer(i)
        if p:
            draw_pointer(img, *p)
        if t_later0 - sec(0.1) <= i < t_later0 + sec(1.2):
            a = min(1.0, (i - (t_later0 - sec(0.1))) / sec(0.3), (t_later0 + sec(1.2) - i) / sec(0.3))
            blend(img, lapse, 10 * SC, 8 * SC, max(a, 0))

    write("bowl", frame, N, bg, CWID, CHT, [sec(1.0), t_arrive - 4, t_chew0 + 16, t_later0 + sec(0.6), t_sit + sec(1.0), g2 + sec(0.2)])


if __name__ == "__main__":
    {"treat": treat_study, "bowl": bowl_study}[sys.argv[1]]()
