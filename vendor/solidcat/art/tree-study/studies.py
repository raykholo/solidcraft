#!/usr/bin/env python3
"""v10-tree: the cat on the cat-tree view navigator.  Runs the real WGSL (tests/shader_runner + shaderrun) on the real
atlas, composites the cat, and the toy over canvas-day.png with iso_200px.png as the navigator, writes tree-study.gif,
tree-strip.png, tree-200.png and tree-100.png next to this file.
usage: studies.py [study|stills]
What comes from the app and what is approximated (also stamped on the GIF):
  * the navigator images are the app's own renders (tree_nav_100.png, tree_nav_200.png, transparent) and the anchors
    (perch, door, hook, zu) are the app's, in those images' pixels (tree_nav_N.anchors.json); the post foot is derived:
    perch + 57 zu down (perch top z60, post foot z3).  The in-app square is sized by UI scale, so the anchors scale with the card size composited.
  * the stock axes navigator is painted out of canvas-day.png (the tree replaces it): canvas-day-nonav.png
  * the turning view is APPROXIMATED: the navigator image is squeezed horizontally about the post (x' = 100 + (x-100)cos(a))
    and the anchors follow; the angle sweeps 0 to 40 degrees at 20 degrees per second while idle_turn() is 20, and the
    doorway is kept in sight."""

import json, math, os, subprocess, sys, shutil
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
WT = os.path.expanduser("~/builds/worktrees/cat-tree")
sys.path.insert(0, os.path.join(WT, "tests"))
os.environ.setdefault("SHADERRUN", os.path.expanduser("~/builds/cat-tools/shaderrun"))
import shader_runner as R

CATART = os.path.dirname(HERE)
CANVAS = os.path.join(CATART, "canvas-day-nonav.png")      # canvas-day.png with the stock axes navigator painted out (the tree replaces it)
SHOTS = "/var/home/ray/builds/sc3000-lanes/raycube/shots/tree"
W, H = 1280, 800
DT = 0.1
FPS = 30
WORK = os.path.join(HERE, "work")
os.makedirs(WORK, exist_ok=True)

def load_anchors(n):
    d = json.load(open(f"{SHOTS}/tree_nav_{n}.anchors.json"))
    zu = d["zu_px_per_mm"]
    return dict(perch=tuple(d["perch"]), door=tuple(d["door"]), hook=tuple(d["hook"]), foot=(d["perch"][0], d["perch"][1] + 57.0 * zu), zu=zu, size=n)


A200, A100 = load_anchors(200), load_anchors(100)


def sh(*a):
    subprocess.run([str(x) for x in a], check=True)


def raw(path, crop=None):
    cmd = ["magick", path]
    if crop:
        cmd += ["-crop", "%dx%d+%d+%d" % (crop[2], crop[3], crop[0], crop[1]), "+repage"]
    cmd += ["-depth", "8", "rgba:-"]
    return subprocess.run(cmd, capture_output=True, check=True).stdout


def save_rgb(arr, path, scale=1):
    h, w = arr.shape[:2]
    p = subprocess.Popen(["magick", "-size", f"{w}x{h}", "-depth", "8", "rgb:-"] + (["-filter", "point", "-resize", f"{scale*100}%"] if scale != 1 else []) + [path], stdin=subprocess.PIPE)
    p.communicate(arr.astype(np.uint8).tobytes())


class Scene:
    """canvas + navigator card + tree image for a navigator of size N placed at the top right."""
    def __init__(self, a):
        self.a = a
        n = a["size"]
        self.n = n
        self.ox, self.oy = W - 10 - n, 174 if n == 200 else 190
        self.pad = 8
        self.cache = {}

    def bg(self, phi):
        key = round(math.degrees(phi) * 2) / 2
        if key in self.cache:
            return self.cache[key]
        n, a = self.n, self.a
        c = math.cos(math.radians(key))
        tree = os.path.join(WORK, f"tree{n}-{key:.1f}.png")
        card = os.path.join(WORK, f"card{n}.png")
        out = os.path.join(WORK, f"bg{n}-{key:.1f}.png")
        wx = max(int(round(n * c)), 1)
        sh("magick", f"{SHOTS}/tree_nav_{n}.png", "-filter", "triangle", "-resize", f"{wx}x{n}!", "-background", "none", "-gravity", "center", "-extent", f"{n}x{n}", tree)
        sh("magick", CANVAS, tree, "-geometry", f"+{self.ox}+{self.oy}", "-composite", out)      # no card: the tree sits straight on the view, as in the app
        self.cache[key] = out
        return out

    def anchors(self, phi):
        a = self.a; c = math.cos(phi)
        def tr(p): return (self.ox + 100.0 * 0 + (a["perch"][0] + (p[0] - a["perch"][0]) * c), self.oy + p[1])
        pe, do, ho = tr(a["perch"]), tr(a["door"]), tr(a["hook"])
        return [pe[0], pe[1], do[0], do[1], 1.0, ho[0], ho[1], a["zu"]]


def sim(scene, phi_fn, n_idle=3010, n_after=2000, move_t=None, render=False, outdir=None, frames_from=None):
    ts = [i * DT for i in range(n_idle)]
    t = ts[-1]
    for i in range(n_after):
        t += 1.0 / FPS
        ts.append(t)
    fr = []
    for t in ts:
        f = dict(t=t, values=scene.anchors(phi_fn(t)))
        if move_t is not None and t >= move_t:
            f["p"] = (700.0, 420.0)
        fr.append(f)
    return R.run(fr, view=(W, H, 1.0), render=1 if render else 0, render_from=n_idle if frames_from is None else frames_from, outdir=outdir), ts


def find_phase(o, ts, act, ph):
    a, p = o["tex"][:, 4, 0], o["tex"][:, 4, 1]
    i = np.nonzero((a == act) & (p == ph))[0]
    return (i[0], ts[i[0]], i[-1], ts[i[-1]]) if len(i) else None


def plan(scene):
    """Two passes: find when it bats, then turn the view while it does, and put it back at the pointer move."""
    o, ts = sim(scene, lambda t: 0.0)
    b = find_phase(o, ts, 5, 7)
    tb = b[1]
    move_t = tb + 10.0
    amp, om = math.radians(40.0), math.radians(20.0) / math.radians(40.0)     # +-40 degrees, 20 degrees a second at the middle
    def phi_fn(t):
        if t < tb: return 0.0
        if t < move_t: return abs(amp * math.sin(om * (t - tb)))
        return max(0.0, abs(amp * math.sin(om * (move_t - tb))) * (1.0 - (t - move_t) / 0.4))
    for _ in range(3):
        o, ts = sim(scene, phi_fn, move_t=move_t)
        b2 = find_phase(o, ts, 5, 7)
        if abs(b2[1] - tb) < 0.05:
            break
        tb = b2[1]; move_t = tb + 10.0
    return phi_fn, move_t, o, ts


def phase_name(act, ph):
    if act != 5: return ""
    return {0: "walks to the tree", 1: "climbs the post", 2: "leaps to the doorway", 3: "curled up in the condo", 4: "leaps to the perch", 5: "naps on the perch",
            6: "steps to the toy", 7: "bats the toy: idle_turn() = 20, view turns", 8: "pointer moved: hops down", 9: "trots off"}.get(int(ph), "")


def stills(scene_hi, scene_lo):
    for sc_, name in ((scene_hi, "tree-200.png"), (scene_lo, "tree-100.png")):
        o, ts = sim(sc_, lambda t: 0.0, n_after=1500)
        nap = find_phase(o, ts, 5, 5)
        i0 = nap[0] + int((nap[2] - nap[0]) * 0.55)       # in the middle of the nap
        o2, _ = sim(sc_, lambda t: 0.0, n_after=i0 - 3010 + 2, render=True, outdir=os.path.join(WORK, f"stills-{sc_.n}"), frames_from=i0)
        frame = os.path.join(WORK, f"stills-{sc_.n}", f"{i0:04d}.png")
        compose_one(sc_, 0.0, frame, os.path.join(HERE, name), crop_card=True, zoom=3)


def compose_one(scene, phi, overlay_png, out, crop_card=False, zoom=2, crop=None):
    n, pad = scene.n, scene.pad
    box = crop or (scene.ox - pad - 40, scene.oy - pad - 20, n + 2 * pad + 40 + 10, n + 2 * pad + 60 + 20)
    box = (max(box[0], 0), max(box[1], 0), min(box[2], W - box[0]), min(box[3], H - box[1]))
    bgp = scene.bg(phi)
    b = np.frombuffer(raw(bgp, box), np.uint8).reshape(box[3], box[2], 4)[:, :, :3].astype(np.float32)
    ov = np.frombuffer(raw(overlay_png, box), np.uint8).reshape(box[3], box[2], 4).astype(np.float32)
    a = ov[:, :, 3:4] / 255.0
    res = b * (1 - a) + ov[:, :, :3]
    save_rgb(np.clip(res, 0, 255), out, zoom)


def study(scene):
    phi_fn, move_t, o, ts = plan(scene)
    outdir = os.path.join(WORK, "study-frames")
    shutil.rmtree(outdir, ignore_errors=True)
    o, ts = sim(scene, phi_fn, move_t=move_t, render=True, outdir=outdir)
    act, ph = o["tex"][:, 4, 0], o["tex"][:, 4, 1]
    i0 = 3010
    end = np.nonzero((act[i0:] == 0) & (np.arange(len(act) - i0) > 60))[0]
    last = i0 + (end[0] if len(end) else len(act) - i0 - 1)
    box = (1030, 150, 250, 250)         # crop of the canvas: the navigator card and the strip under it
    gdir = os.path.join(WORK, "gif"); shutil.rmtree(gdir, ignore_errors=True); os.makedirs(gdir)
    step = 3                              # 30 fps -> 10 fps
    names = []
    keyframes = {}
    for k, i in enumerate(range(i0, last + 1, step)):
        t = ts[i]
        phi = phi_fn(t)
        p = os.path.join(gdir, f"f{k:04d}.png")
        src = os.path.join(outdir, f"{i:04d}.png")
        if not os.path.exists(src):                       # no sprite shown this frame
            sh("magick", "-size", f"{W}x{H}", "xc:none", src)
        compose_one(scene, phi, src, p, zoom=2, crop=box)
        names.append((p, phase_name(act[i], ph[i]), phi, i))
        key = (int(act[i]), int(ph[i]))
        keyframes.setdefault(key, []).append((p, i))
    # captions
    caps = {}
    for p, txt, phi, i in names:
        label = txt or ""
        if phi > 0.001:
            label += f"   (view turned {math.degrees(phi):.0f} deg, 2D squeeze)"
        if label:
            sh("magick", p, "-gravity", "South", "-background", "#00000099", "-fill", "white", "-font", "DejaVu-Sans", "-pointsize", "13",
               "-splice", "0x0", "-undercolor", "#000000aa", "-annotate", "+0+6", label, p)
    pal = os.path.join(WORK, "pal.png")           # one palette for the whole GIF keeps it small (ffmpeg's paletteuse kept one frame here)
    sh("ffmpeg", "-y", "-loglevel", "error", "-framerate", "10", "-i", os.path.join(gdir, "f%04d.png"), "-vf", "palettegen=max_colors=96:stats_mode=full", pal)
    frames_ = sorted(os.path.join(gdir, f) for f in os.listdir(gdir) if f.endswith(".png"))
    sh("magick", "-delay", "10", "-loop", "0", *frames_, "-dither", "None", "-remap", pal, "-layers", "OptimizeTransparency", os.path.join(HERE, "tree-study.gif"))
    # the strip: one frame each from six moments
    pick = []
    want = [(5, 0), (5, 1), (5, 3), (5, 5), (5, 7), (5, 8)]
    for key in want:
        lst = keyframes.get(key)
        if lst:
            pick.append(lst[len(lst) // 2 if key != (5, 7) else (len(lst) * 3) // 5][0])
    sh("magick", "montage", *pick, "-tile", f"{len(pick)}x1", "-geometry", "+3+0", "-background", "#222", os.path.join(HERE, "tree-strip.png"))
    print("frames", len(names), "gif", os.path.getsize(os.path.join(HERE, "tree-study.gif")))


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else "study"
    hi, lo = Scene(A200), Scene(A100)
    if what in ("study", "all"):
        study(hi)
    if what in ("stills", "all"):
        stills(hi, lo)
