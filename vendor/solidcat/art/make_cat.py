#!/usr/bin/env python3
"""Draw the Cat chases mouse sprites: one SVG per frame from a simple anatomical rig, then a PNG atlas.

Original drawing, CC0-1.0. Units are points in a 170 x 110 cell; the ground is at y = 104.
The walk, trot, and stalk are computed from limb kinematics (see art/GAIT.md): every planted paw
moves back through the cell at exactly the animation's ground speed, which atlas-layout.json states
(speed, frames, fps) and the checks at the top of main() assert.
Frame order, counts, and fps come from art/atlas-layout.json.
usage: make_cat.py OUTDIR [name,name] | make_cat.py OUTDIR --append ATLAS FIRST_NEW_CELL   (optional: redraw only those animations; writes OUTDIR/frames/*.svg, *.png and OUTDIR/cat-atlas.png)
"""
import json, math, os, subprocess, sys

W, H, GROUND = 170.0, 110.0, 104.0
S = 1.5  # atlas scale (px per point); keep in step with art/atlas-layout.json

# palette: ginger tabby, white chest, and paws, green eyes, warm dark outline
LINE = "#4a2614"
FUR_TOP, FUR_BOT = "#f3a052", "#df7a2c"
FUR_FAR = "#c56a32"
LEG_TOP, LEG_BOT = "#e08a44", "#cf7535"   # legs a little darker and flatter than the body: secondary
LEG_LINE, LEG_LW = "#a0684a", 0.7   # muted warm outline for legs and paws, thinner than the body's
LEGK = 0.61   # leg length relative to the first walk rig: short legs, body close to the ground
STRIPE = "#c25f22"
WHITE, WHITE_FAR = "#fff6ea", "#e9dccb"
PINK, NOSE = "#f2a3a3", "#e07b84"
EYE, EYE_RIM, PUPIL = "#8fd06a", "#3f7d2e", "#1d140e"
LW = 1.25  # outline width (pt)


# ---------- geometry helpers ----------
def lerp(a, b, t):
    return a + (b - a) * t


def catmull(pts, n=10, closed=False):
    """Dense points along a Catmull-Rom spline through pts."""
    out = []
    P = pts[:]
    if closed:
        P = [P[-1]] + P + [P[0], P[1]]
    else:
        P = [P[0]] + P + [P[-1]]
    segs = len(P) - 3
    for i in range(segs):
        p0, p1, p2, p3 = P[i], P[i + 1], P[i + 2], P[i + 3]
        for k in range(n):
            t = k / n
            t2, t3 = t * t, t * t * t
            x = 0.5 * ((2 * p1[0]) + (-p0[0] + p2[0]) * t + (2 * p0[0] - 5 * p1[0] + 4 * p2[0] - p3[0]) * t2 + (-p0[0] + 3 * p1[0] - 3 * p2[0] + p3[0]) * t3)
            y = 0.5 * ((2 * p1[1]) + (-p0[1] + p2[1]) * t + (2 * p0[1] - 5 * p1[1] + 4 * p2[1] - p3[1]) * t2 + (-p0[1] + 3 * p1[1] - 3 * p2[1] + p3[1]) * t3)
            out.append((x, y))
    if not closed:
        out.append(pts[-1])
    return out


def path_from(points, closed=True):
    """A smooth SVG path through points (Catmull-Rom converted to cubic beziers)."""
    P = points
    n = len(P)
    if n < 3:
        return ""
    d = [f"M{P[0][0]:.2f},{P[0][1]:.2f}"]
    rng = range(n) if closed else range(n - 1)
    for i in rng:
        p0 = P[(i - 1) % n] if closed or i > 0 else P[0]
        p1 = P[i]
        p2 = P[(i + 1) % n]
        p3 = P[(i + 2) % n] if closed or i + 2 < n else P[-1]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d.append(f"C{c1[0]:.2f},{c1[1]:.2f} {c2[0]:.2f},{c2[1]:.2f} {p2[0]:.2f},{p2[1]:.2f}")
    if closed:
        d.append("Z")
    return " ".join(d)


def tube(centre, widths, n=8):
    """Outline of a tapered tube along a polyline (round caps), as a smooth closed path."""
    pts = catmull(centre, n)
    m = len(pts)
    ws = []
    for i in range(m):
        t = i / (m - 1) * (len(widths) - 1)
        j = min(int(t), len(widths) - 2)
        ws.append(lerp(widths[j], widths[j + 1], t - j) / 2)
    left, right = [], []
    for i in range(m):
        a = pts[max(i - 1, 0)]
        b = pts[min(i + 1, m - 1)]
        dx, dy = b[0] - a[0], b[1] - a[1]
        L = math.hypot(dx, dy) or 1
        nx, ny = -dy / L, dx / L
        left.append((pts[i][0] + nx * ws[i], pts[i][1] + ny * ws[i]))
        right.append((pts[i][0] - nx * ws[i], pts[i][1] - ny * ws[i]))

    def cap(c, r, a0, a1, k=6):
        return [(c[0] + r * math.cos(lerp(a0, a1, s / k)), c[1] + r * math.sin(lerp(a0, a1, s / k))) for s in range(1, k)]

    def ang(p, c):
        return math.atan2(p[1] - c[1], p[0] - c[0])

    end, start = pts[-1], pts[0]
    a0 = ang(left[-1], end)
    a1 = ang(right[-1], end)
    if (a1 - a0) % (2 * math.pi) < math.pi:  # go round the far side
        a1 -= 2 * math.pi
    else:
        a1 = a0 - ((a0 - a1) % (2 * math.pi))
    tip = cap(end, ws[-1], a0, a1)
    b0 = ang(right[0], start)
    b1 = ang(left[0], start)
    b1 = b0 - ((b0 - b1) % (2 * math.pi))
    tail = cap(start, ws[0], b0, b1)
    ring = left + tip + right[::-1] + tail
    # thin the ring for a lighter path
    ring = ring[::2] if len(ring) > 60 else ring
    return path_from(ring)


def ellipse_pts(cx, cy, rx, ry, rot=0.0, k=16, squash=None):
    out = []
    for i in range(k):
        a = 2 * math.pi * i / k
        x, y = rx * math.cos(a), ry * math.sin(a)
        if squash:
            y *= squash(a)
        c, s = math.cos(rot), math.sin(rot)
        out.append((cx + x * c - y * s, cy + x * s + y * c))
    return out


def two_bone(hip, foot, l1, l2, bend):
    """Knee for a two-segment leg; bend=+1 knee forward (+x), -1 knee back."""
    dx, dy = foot[0] - hip[0], foot[1] - hip[1]
    d = min(math.hypot(dx, dy), l1 + l2 - 0.01)
    a = math.atan2(dy, dx)
    cosk = (l1 * l1 + d * d - l2 * l2) / (2 * l1 * d)
    k = math.acos(max(-1, min(1, cosk)))
    ka = a - bend * k
    return (hip[0] + l1 * math.cos(ka), hip[1] + l1 * math.sin(ka))


class _Body(list):
    """The drawing list: everything appended while svg.dy is set is drawn that much lower."""
    def __init__(self, svg):
        super().__init__()
        self.svg = svg

    def append(self, x):
        dy = self.svg.dy
        super().append(f'<g transform="translate(0 {dy:.2f})">{x}</g>' if dy else x)


class Svg:
    def __init__(self):
        self.dy = 0.0
        self.place = None     # (cell x, cell y, degrees) puts the rig point (pivot, ground) there, turned clockwise
        self.body_at = None   # where the last body() began: near legs put their outline behind it
        self.defs, self.body, self.n = [], _Body(self), 0

    def uid(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def path(self, d, fill, stroke=LINE, sw=LW, extra=""):
        s = f' stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round" stroke-linecap="round"' if stroke else ""
        self.body.append(f'<path d="{d}" fill="{fill}"{s} {extra}/>')

    def grad(self, top, bot, x1=0, y1=0, x2=0, y2=1):
        g = self.uid("g")
        self.defs.append(f'<linearGradient id="{g}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bot}"/></linearGradient>')
        return f"url(#{g})"

    def clip(self, d):
        c = self.uid("c")
        self.defs.append(f'<clipPath id="{c}"><path d="{d}"/></clipPath>')
        return c

    def group(self, inner, attrs=""):
        self.body.append(f"<g {attrs}>" + "".join(inner) + "</g>")

    def text(self, scale=1.0, pivot_x=85.0):
        if self.place:
            px, py, ang = self.place
            g = f'transform="translate({px:.2f} {py:.2f}) rotate({ang:.2f}) scale({scale}) translate({-pivot_x:.2f} {-GROUND})"'
        else:
            g = f'transform="translate({W/2:.2f} {GROUND}) scale({scale}) translate({-pivot_x:.2f} {-GROUND})"'
        return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{int(W*S)}" height="{int(H*S)}" viewBox="0 0 {W} {H}">'
                f'<defs>{"".join(self.defs)}</defs><g {g}>{"".join(self.body)}</g></svg>')


# ---------- parts ----------
SOFT = 0.62   # how far each joint is drawn toward the hip-to-paw line: soft legs, no visible knee, or hock


def soften(pts, k=SOFT):
    """Pull the inner joints of a leg toward the straight hip-to-paw line, so it reads as one smoothly
    bending tapered tube rather than a jointed limb.  The paw (the planted point) never moves."""
    a, b = pts[0], pts[-1]
    out = [a]
    for p in pts[1:-1]:
        dx, dy = b[0] - a[0], b[1] - a[1]
        L2 = dx * dx + dy * dy or 1.0
        u = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / L2
        q = (a[0] + u * dx, a[1] + u * dy)
        out.append((lerp(p[0], q[0], k), lerp(p[1], q[1], k)))
    out.append(b)
    return out


def leg(svg, hip, foot, l1, l2, bend, w, far, paw_dir=1.0, reach=False):
    foot = (foot[0], min(foot[1], GROUND - 3.6))  # the sole, not the leg's centre line, meets the ground
    hip = (hip[0], hip[1] + svg.dy)                 # the body above it was drawn svg.dy lower
    d = math.hypot(foot[0] - hip[0], foot[1] - hip[1])
    l1, l2 = max(l1 * LEGK, d * 0.56), max(l2 * LEGK, d * 0.56)
    if reach:   # a leap: the leg stretches out nearly straight, longer than it stands
        l1 = l2 = d * 0.505
    knee = two_bone(hip, foot, l1, l2, bend)
    fur = FUR_FAR if far else svg.grad(LEG_TOP, LEG_BOT)
    hip_, knee_, foot_ = soften([hip, knee, foot])
    keep, svg.dy = svg.dy, 0.0
    leg_path(svg, tube([hip_, knee_, foot_], [w * 1.3, w * 0.95, w * 0.72]), fur, far)
    paw(svg, foot, w * 0.62, far, paw_dir)
    svg.dy = keep


def paw(svg, foot, r, far=False, d=1.0, lift=0.0, mask_region=None):
    """A mitten-shaped paw: flat sole, rounded top, two toe lines; d=1 points right."""
    x0, y0 = foot[0], foot[1] + 1.0
    pts = [(-0.85, 0.0), (-0.95, -0.55), (-0.45, -1.0), (0.35, -0.98), (1.05, -0.62), (1.25, -0.15), (1.0, 0.05), (0.0, 0.1)]
    rot = math.radians(-lift)
    q = []
    for px, py in pts:
        px *= d
        x, y = px * r, py * r
        q.append((x0 + x * math.cos(rot) - y * math.sin(rot), y0 + x * math.sin(rot) + y * math.cos(rot)))
    svg.path(path_from(q), WHITE_FAR if far else WHITE, stroke=LEG_LINE, sw=LEG_LW)
    if not far:
        for tx in (0.35, 0.8):
            a = (x0 + tx * r * d, y0 - 0.05 * r)
            b = (x0 + (tx - 0.08) * r * d, y0 - 0.5 * r)
            svg.body.append(f'<path d="M{a[0]:.2f},{a[1]:.2f} L{b[0]:.2f},{b[1]:.2f}" stroke="{LEG_LINE}" stroke-width="0.5" stroke-linecap="round" opacity="0.75"/>')


def tail(svg, base, ctrl, w=6.0, stripes=True):
    d = tube([base] + ctrl, [w, w * 0.95, w * 0.85, w * 0.75][: len(ctrl) + 1] + [w * 0.7] * max(0, len(ctrl) + 1 - 4))
    svg.path(d, svg.grad(FUR_TOP, FUR_BOT))
    if stripes:
        c = svg.clip(d)
        pts = catmull([base] + ctrl, 6)
        bands = []
        for t in (0.35, 0.55, 0.75, 0.92):
            i = int(t * (len(pts) - 1))
            a, b = pts[max(i - 1, 0)], pts[min(i + 1, len(pts) - 1)]
            dx, dy = b[0] - a[0], b[1] - a[1]
            L = math.hypot(dx, dy) or 1
            nx, ny = -dy / L * w, dx / L * w
            p = pts[i]
            bands.append(f'<path d="M{p[0]+nx:.2f},{p[1]+ny:.2f} L{p[0]-nx:.2f},{p[1]-ny:.2f}" stroke="{STRIPE}" stroke-width="{w*0.32:.2f}" stroke-linecap="round"/>')
        svg.group(bands, f'clip-path="url(#{c})"')
        svg.path(d, "none")


def body(svg, pts, widths, chest=True, stripes=True):
    svg.body_at = len(svg.body)
    d = tube(pts, widths, 10)
    svg.path(d, svg.grad(FUR_TOP, FUR_BOT))
    c = svg.clip(d)
    inner = []
    # soft belly shadow
    mid = pts[len(pts) // 2]
    inner.append(f'<ellipse cx="{mid[0]:.2f}" cy="{mid[1]+widths[1]*0.55:.2f}" rx="{abs(pts[-1][0]-pts[0][0])*0.55+6:.2f}" ry="{widths[1]*0.32:.2f}" fill="{FUR_FAR}" opacity="0.35"/>')
    if stripes:
        # tabby stripes across the back
        for k in range(4):
            t = 0.18 + k * 0.17
            p = catmull(pts, 10)
            i = int(t * (len(p) - 1))
            q = p[i]
            w = widths[0] * 0.55
            inner.append(f'<path d="M{q[0]-1.5:.2f},{q[1]-w-1:.2f} Q{q[0]+2.5:.2f},{q[1]-w*0.35:.2f} {q[0]+0.5:.2f},{q[1]-w*0.05:.2f}" stroke="{STRIPE}" stroke-width="2.6" fill="none" stroke-linecap="round"/>')
    if chest:
        f = pts[-1]
        inner.append(f'<ellipse cx="{f[0]+2:.2f}" cy="{f[1]+widths[-1]*0.28:.2f}" rx="{widths[-1]*0.38:.2f}" ry="{widths[-1]*0.42:.2f}" fill="{WHITE}"/>')
    svg.group(inner, f'clip-path="url(#{c})"')
    svg.path(d, "none")


def head(svg, cx, cy, tilt=0.0, eyes="open", ear_l=0.0, ear_r=0.0, scale=1.0, mouth=False, tongue=False):
    r = 13.5 * scale
    rot = f'transform="rotate({tilt:.2f} {cx:.2f} {cy:.2f})"'
    parts = Svg()
    parts.n = svg.n + 1000

    def ear(sx, a, far):
        base_l = (cx + (sx - 7.5) * scale, cy - r * 0.55)
        base_r = (cx + (sx + 4.5) * scale, cy - r * 0.78)
        tip = (cx + (sx - 2.0) * scale + a * 0.12, cy - r * 1.55 + abs(a) * 0.05)
        d = path_from([base_l, (lerp(base_l[0], tip[0], 0.55) - 1.2, lerp(base_l[1], tip[1], 0.55)), tip, (lerp(base_r[0], tip[0], 0.5) + 1.0, lerp(base_r[1], tip[1], 0.5)), base_r, (cx + sx * scale, cy - r * 0.5)])
        rotate = f'transform="rotate({a:.2f} {tip[0]:.2f} {base_l[1]:.2f})"'
        fill = FUR_FAR if far else FUR_TOP
        inner_d = path_from([(lerp(base_l[0], tip[0], 0.25) + 1.2, lerp(base_l[1], tip[1], 0.25)), (lerp(base_l[0], tip[0], 0.75) + 0.4, lerp(base_l[1], tip[1], 0.75)), (lerp(base_r[0], tip[0], 0.7) - 0.3, lerp(base_r[1], tip[1], 0.7)), (lerp(base_r[0], tip[0], 0.2) - 1.0, lerp(base_r[1], tip[1], 0.2))])
        return f'<g {rotate}><path d="{d}" fill="{fill}" stroke="{LINE}" stroke-width="{LW}" stroke-linejoin="round"/><path d="{inner_d}" fill="{PINK}" opacity="{0.6 if far else 0.9}"/></g>'

    out = [ear(-2.0, ear_l, True), ear(9.0, ear_r, False)]
    # head shape: round with cheek fluff
    hp = ellipse_pts(cx, cy, r * 1.08, r * 0.95, 0, 20, squash=lambda a: 1.08 if math.sin(a) > 0.2 else 1.0)
    # cheek tufts
    hp[5] = (hp[5][0] + 1.6 * scale, hp[5][1] + 1.4 * scale)
    hp[7] = (hp[7][0] - 1.0 * scale, hp[7][1] + 1.6 * scale)
    hd = path_from(hp)
    gid = svg.grad(FUR_TOP, FUR_BOT)
    out.append(f'<path d="{hd}" fill="{gid}" stroke="{LINE}" stroke-width="{LW}" stroke-linejoin="round"/>')
    cid = svg.clip(hd)
    marks = []
    for k, dx in enumerate((-3.0, 1.0, 5.0)):
        marks.append(f'<path d="M{cx+dx*scale:.2f},{cy-r*1.0:.2f} Q{cx+(dx+0.8)*scale:.2f},{cy-r*0.72:.2f} {cx+(dx+0.2)*scale:.2f},{cy-r*0.5:.2f}" stroke="{STRIPE}" stroke-width="{2.0*scale:.2f}" fill="none" stroke-linecap="round"/>')
    # Mask-only blaze follows the head's scale, tilt, and clipping on every pose.
    if getattr(svg, 'coat_mask', False):
        d = (f'M{cx+5*scale},{cy+6*scale} '
             f'Q{cx+8*scale},{cy-2*scale} {cx+8*scale},{cy-10*scale} '
             f'Q{cx+10*scale},{cy-5*scale} {cx+13*scale},{cy+3*scale} '
             f'Q{cx+10*scale},{cy+8*scale} {cx+5*scale},{cy+6*scale} Z')
        marks.append(f'<path d="{d}" fill="#050000"/>')
    # white muzzle
    mx, my = cx + 7.5 * scale, cy + 4.5 * scale
    marks.append(f'<ellipse cx="{mx:.2f}" cy="{my:.2f}" rx="{6.8*scale:.2f}" ry="{5.0*scale:.2f}" fill="{WHITE}"/>')
    out.append(f'<g clip-path="url(#{cid})">' + "".join(marks) + "</g>")
    # eye
    ex, ey = cx + 5.0 * scale, cy - 1.5 * scale
    if eyes == "open":
        ed = path_from([(ex - 3.4 * scale, ey), (ex, ey - 2.9 * scale), (ex + 3.4 * scale, ey - 0.3 * scale), (ex, ey + 2.6 * scale)])
        out.append(f'<path d="{ed}" fill="{EYE}" stroke="{EYE_RIM}" stroke-width="0.7"/>')
        out.append(f'<ellipse cx="{ex+0.6*scale:.2f}" cy="{ey-0.1*scale:.2f}" rx="{0.95*scale:.2f}" ry="{2.3*scale:.2f}" fill="{PUPIL}"/>')
        out.append(f'<circle cx="{ex+1.2*scale:.2f}" cy="{ey-1.2*scale:.2f}" r="{0.6*scale:.2f}" fill="#ffffff"/>')
        out.append(f'<path d="M{ex-3.6*scale:.2f},{ey-0.2*scale:.2f} Q{ex:.2f},{ey-3.6*scale:.2f} {ex+3.6*scale:.2f},{ey-0.6*scale:.2f}" stroke="{LINE}" stroke-width="0.9" fill="none" stroke-linecap="round"/>')
    elif eyes == "half":
        out.append(f'<path d="M{ex-3.4*scale:.2f},{ey:.2f} Q{ex:.2f},{ey+1.8*scale:.2f} {ex+3.4*scale:.2f},{ey-0.2*scale:.2f}" stroke="{LINE}" stroke-width="1.0" fill="none" stroke-linecap="round"/>')
        out.append(f'<path d="M{ex-3.0*scale:.2f},{ey-0.4*scale:.2f} Q{ex:.2f},{ey-1.2*scale:.2f} {ex+3.0*scale:.2f},{ey-0.6*scale:.2f}" stroke="{LINE}" stroke-width="0.7" fill="none" stroke-linecap="round"/>')
    else:  # closed: a happy curve
        out.append(f'<path d="M{ex-3.4*scale:.2f},{ey-0.2*scale:.2f} Q{ex:.2f},{ey+2.2*scale:.2f} {ex+3.4*scale:.2f},{ey-0.4*scale:.2f}" stroke="{LINE}" stroke-width="1.1" fill="none" stroke-linecap="round"/>')
    # nose and mouth
    nx, ny = cx + 13.4 * scale, cy + 2.6 * scale
    out.append(f'<path d="M{nx-1.6*scale:.2f},{ny-1.0*scale:.2f} L{nx+0.8*scale:.2f},{ny-1.1*scale:.2f} L{nx-0.2*scale:.2f},{ny+0.8*scale:.2f} Z" fill="{NOSE}" stroke="{LINE}" stroke-width="0.6" stroke-linejoin="round"/>')
    out.append(f'<path d="M{nx-0.2*scale:.2f},{ny+0.8*scale:.2f} Q{nx-0.6*scale:.2f},{ny+2.6*scale:.2f} {nx-2.6*scale:.2f},{ny+2.4*scale:.2f}" stroke="{LINE}" stroke-width="0.7" fill="none" stroke-linecap="round"/>')
    if mouth:
        out.append(f'<path d="M{nx-2.0*scale:.2f},{ny+2.6*scale:.2f} Q{nx-0.8*scale:.2f},{ny+5.0*scale:.2f} {nx+0.4*scale:.2f},{ny+2.4*scale:.2f}" fill="{PINK}" stroke="{LINE}" stroke-width="0.6"/>')
    if tongue:
        out.append(f'<path d="M{nx-2.4*scale:.2f},{ny+2.5*scale:.2f} q{-0.5*scale:.2f},{3.6*scale:.2f} {1.5*scale:.2f},{3.4*scale:.2f} q{1.9*scale:.2f},{-0.2*scale:.2f} {1.3*scale:.2f},{-3.0*scale:.2f} Z" fill="{PINK}" stroke="{LINE}" stroke-width="0.5" stroke-linejoin="round"/>')
    # whiskers
    for k, (dy, a) in enumerate(((0.6, -4), (2.0, 2), (3.4, 8))):
        x0, y0 = nx - 3.0 * scale, ny + dy * scale
        out.append(f'<path d="M{x0:.2f},{y0:.2f} q{7*scale:.2f},{(a*0.25-1)*scale:.2f} {11*scale:.2f},{a*0.45*scale:.2f}" stroke="{LINE}" stroke-width="0.45" fill="none" opacity="0.7" stroke-linecap="round"/>')
    eye_state = 3 if (mouth or tongue) else {"open": 0, "half": 1}.get(eyes, 2)
    mark = f'data-head="{cx:.3f} {cy:.3f} {scale:.4f} {eye_state}"'
    svg.body.append(f"<g {rot} {mark}>" + "".join(out) + "</g>")


# ---------- the Persian head ----------
# A frontal head with its chest ruff, in its own atlas cells.  The shader lays it over the house head of
# every pose.  PERSIAN_AT is the cell point of the skull centre and PERSIAN_K the scale the cells are drawn at.
PERSIAN_AT = (85.0, 48.0)
PERSIAN_K = 1.2
# The cells are drawn in the Persian's own cream and copper, so antialiased edges carry no ginger or green;
# the coat mask still lets another coat recolour them.
PERSIAN_FUR, PERSIAN_SHADE, PERSIAN_EYE = "#eee4d8", "#e4d9cc", "#f2a93e"
PERSIAN_LOCK = "#776655"


def persian_head(svg, i):
    """i: 0 eyes open, 1 half, 2 shut, 3 mouth open."""
    cx, cy = PERSIAN_AT

    def at(x, y):
        return f"{cx+x:.2f},{cy+y:.2f}"

    fur = svg.grad(PERSIAN_FUR, PERSIAN_SHADE)
    # ears: small and round, low on the sides of the head; the head's fur covers their roots
    for d in (-1, 1):
        svg.path(f"M{at(d*10, -11.5)} Q{at(d*19.5, -17.5)} {at(d*22, -12)} Q{at(d*23.6, -7.4)} {at(d*16.5, -1)} Z", fur)
        svg.path(f"M{at(d*14.6, -11)} Q{at(d*19, -14)} {at(d*20.2, -11)} Q{at(d*21, -8.6)} {at(d*17.6, -5.6)} "
                 f"Q{at(d*17.4, -10)} {at(d*14.6, -11)} Z", PINK, stroke=None)
    # head and ruff are one outline, so the cream runs unbroken from the cheeks to the chest.  Each entry is
    # (bulge x, bulge y, end x, end y): rounded tufts of uneven size, right side from the crown to the chest.
    crown = (13.5, -13)
    right = [(18.6, -7.5, 17.8, -1.5), (22.6, 1, 19.6, 4.6), (23.8, 8.6, 19, 10.4), (24.6, 15.4, 17.6, 15.6),
             (21.4, 22.6, 13, 20.4), (13.6, 27.4, 6.4, 23.8)]
    left = [(18.2, -7.8, 17.6, -2), (22, 0.4, 19.8, 4), (24.8, 8, 19.4, 11), (23, 15.2, 18.4, 15),
            (22.6, 22.2, 13.8, 20), (14.6, 26.6, 7, 23.4)]
    d = f"M{at(-crown[0], crown[1])} Q{at(0, -19.6)} {at(*crown)}"
    d += "".join(f" Q{at(a, b)} {at(x, y)}" for a, b, x, y in right)
    d += f" Q{at(2.8, 29.6)} {at(-1, 24.4)} Q{at(-3.6, 27.8)} {at(-7, 23.4)}"
    back = [(-left[k][2], left[k][3]) for k in range(len(left))]
    for k in range(len(left) - 1, -1, -1):
        end = back[k - 1] if k else (-crown[0], crown[1])
        d += f" Q{at(-left[k][0], left[k][1])} {at(*end)}"
    svg.path(d + " Z", fur)
    # a few soft locks inside the fur
    lock = PERSIAN_LOCK
    for x0, y0, qx, qy, x1, y1 in ((-17, 8, -16, 12, -12.5, 13), (16.5, 9.5, 15.5, 13.5, 11.5, 14), (-10, 16, -9, 19.5, -6, 20),
                                   (9.5, 16.5, 8, 19.5, 5, 19.5), (-2.5, 16.5, -0.5, 20, 2.5, 17)):
        svg.path(f"M{at(x0, y0)} Q{at(qx, qy)} {at(x1, y1)}", "none", stroke=lock, sw=0.9)
    # round cheek pads under a short muzzle
    for d in (-1, 1):
        svg.path(f"M{at(d*12.6, 4.4)} Q{at(d*11.5, 11.4)} {at(d*4.2, 11)} Q{at(d*1.4, 10.6)} {at(0, 8.6)}", "none", stroke=lock, sw=0.8)
    eyes = ("open", "half", "closed", "half")[i]
    for d in (-1, 1):
        ex, ey = cx + d * 7.4, cy - 1.2
        if eyes == "open":
            svg.body.append(f'<circle cx="{ex:.2f}" cy="{ey:.2f}" r="4.3" fill="{PERSIAN_EYE}" stroke="{LINE}" stroke-width="0.9"/>')
            svg.body.append(f'<ellipse cx="{ex:.2f}" cy="{ey+0.1:.2f}" rx="1.9" ry="2.8" fill="{PUPIL}"/>')
            svg.body.append(f'<circle cx="{ex+1.2:.2f}" cy="{ey-1.5:.2f}" r="1.15" fill="#ffffff"/>')
            svg.path(f"M{ex-4.7:.2f},{ey-0.8:.2f} Q{ex:.2f},{ey-7.0:.2f} {ex+4.7:.2f},{ey-0.8:.2f}", "none", sw=0.9)
        else:
            drop = 2.4 if eyes == "half" else 3.0
            svg.path(f"M{ex-4.2:.2f},{ey:.2f} Q{ex:.2f},{ey+drop:.2f} {ex+4.2:.2f},{ey:.2f}", "none", sw=1.1)
            if eyes == "half":
                svg.path(f"M{ex-3.6:.2f},{ey-0.5:.2f} Q{ex:.2f},{ey-1.6:.2f} {ex+3.6:.2f},{ey-0.5:.2f}", "none", sw=0.7)
    # small nose high between the eyes, a short muzzle under it
    svg.path(f"M{cx-2.1:.2f},{cy+1.2:.2f} Q{cx:.2f},{cy+0.3:.2f} {cx+2.1:.2f},{cy+1.2:.2f} L{cx:.2f},{cy+3.3:.2f} Z", NOSE, sw=0.6)
    if i == 3:
        svg.path(f"M{cx-2.6:.2f},{cy+5.4:.2f} Q{cx:.2f},{cy+11.6:.2f} {cx+2.6:.2f},{cy+5.4:.2f} Q{cx:.2f},{cy+4.4:.2f} {cx-2.6:.2f},{cy+5.4:.2f} Z", PINK, sw=0.7)
    svg.path(f"M{cx:.2f},{cy+3.3:.2f} L{cx:.2f},{cy+4.8:.2f} M{cx-3.6:.2f},{cy+5.0:.2f} Q{cx-1.8:.2f},{cy+6.8:.2f} {cx:.2f},{cy+4.8:.2f} Q{cx+1.8:.2f},{cy+6.8:.2f} {cx+3.6:.2f},{cy+5.0:.2f}", "none", sw=0.8)
    for d in (-1, 1):
        for dy, a in ((3.6, -2.0), (5.6, 0.6), (7.6, 3.2)):
            svg.body.append(f'<path d="M{cx+d*7.5:.2f},{cy+dy:.2f} q{d*8:.2f},{a*0.25-1:.2f} {d*15.5:.2f},{a:.2f}" stroke="{LINE}" stroke-width="0.5" fill="none" opacity="0.6" stroke-linecap="round"/>')


# ---------- gait kinematics ----------
# The walk and trot are computed, not hand-posed.  Every planted paw moves backward through the
# cell at exactly the ground speed of the animation (stride / cycle time), so it does not slide.
HERE = os.path.dirname(os.path.abspath(__file__))
LAYOUT = json.load(open(os.path.join(HERE, "atlas-layout.json")))
ANIM = {a["name"]: a for a in LAYOUT["animations"]}
FOOT_Y = GROUND - 1.9      # paw centre while planted (sole on the ground line)
SH_HIP = None              # set per gait from the stride (direct register)


class Gait:
    def __init__(self, name, scale, pivot, duty, offs, hip_h, sh_h, lift, bob, wrist_flex, **kw):
        a = ANIM[name]
        self.name, self.scale, self.pivot = name, scale, pivot
        self.N, self.fps, self.speed = a["frames"], a["fps"], a["speed"]  # speed: cell pt/s at size 1
        self.duty, self.offs = duty, offs
        self.hip_h, self.sh_h, self.lift, self.bob, self.wrist_flex = hip_h * LEGK, sh_h * LEGK, lift * 0.55, bob, wrist_flex
        self.v = self.speed / scale                 # rig units / s
        self.T = self.N / self.fps                  # s per cycle
        self.stride = self.v * self.T               # rig units per cycle
        self.Ls = duty * self.stride                # stance excursion
        self.kw = kw
        self.hip_x = kw.get("hip_x", pivot - 12)
        self.sh_x = self.hip_x + kw.get("sh_hip", 0.75 * self.stride)


GAITS = {}
L_HIND = tuple(v * LEGK for v in (13.0, 14.0, 9.5))   # thigh, shank, metatarsus
L_FORE = tuple(v * LEGK for v in (14.0, 15.0, 7.5))   # humerus, forearm, pastern


def smooth(v):
    return v * v * (3 - 2 * v)


def hermite(p0, p1, m0, m1, v):
    v2, v3 = v * v, v * v * v
    return (2 * v3 - 3 * v2 + 1) * p0 + (v3 - 2 * v2 + v) * m0 + (-2 * v3 + 3 * v2) * p1 + (v3 - v2) * m1


def toe_path(g, t, off, ax):
    """(toe x, toe y, planted?, swing v) for a leg whose stance is centred under x = ax."""
    u = (t - off) % 1.0
    Ls = g.Ls
    if u < g.duty:
        return ax + Ls / 2 - Ls * (u / g.duty), FOOT_Y, True, u / g.duty, None
    v = (u - g.duty) / (1 - g.duty)
    slope = -0.55 * g.v * (1 - g.duty) * g.T       # leaves and lands moving back relative to the body
    x = hermite(ax - Ls / 2, ax + Ls / 2, slope, slope, v)
    y = FOOT_Y - g.lift * math.sin(math.pi * v) ** 1.4
    return x, y, False, None, v


def solve_leg(hip, toe, lens, angle, bend):
    """Hip, knee/elbow, hock/wrist, toe for a three-segment leg whose last segment leans by `angle`
    degrees (toe forward of the joint when positive)."""
    l1, l2, l3 = lens
    a = math.radians(angle)
    joint = (toe[0] - l3 * math.sin(a), toe[1] - l3 * math.cos(a))
    d = math.hypot(joint[0] - hip[0], joint[1] - hip[1])
    if d > l1 + l2 - 0.05:
        raise ValueError(f"leg over-extended: {d:.2f} > {l1 + l2:.2f}")
    return hip, two_bone(hip, joint, l1, l2, bend), joint, toe


def gait_pose(g, t):
    """All joints for the cycle phase t (0..1).  Returns a dict used by the drawing and the checks."""
    N = 2 * math.pi
    nh, nf, fh, ff = g.offs
    # girdles rise at mid-stance of their own legs (twice a cycle each)
    hb = g.bob * math.cos(4 * math.pi * (t - nh - g.duty / 2))
    sb = g.bob * math.cos(4 * math.pi * (t - nf - g.duty / 2))
    hip = (g.hip_x, GROUND - g.hip_h - hb)
    sho = (g.sh_x, GROUND - g.sh_h - sb)
    legs = {}
    for key, off, anchor, lens, bend, kind in (
        ("far_hind", fh, hip, L_HIND, +1, "hind"), ("far_fore", ff, sho, L_FORE, -1, "fore"),
        ("near_hind", nh, hip, L_HIND, +1, "hind"), ("near_fore", nf, sho, L_FORE, -1, "fore")):
        far = key.startswith("far")
        fdx = g.kw.get("far_dx", 3.5)
        ax = anchor[0] + (fdx if far else 0.0)
        tx, ty, planted, s, v = toe_path(g, t, off, ax)
        if kind == "hind":
            b_td, b_to, flex = g.kw.get("hind_td", 38), g.kw.get("hind_to", 14), g.kw.get("hind_flex", 38)
            if planted:
                ang = b_td + (b_to - b_td) * s ** 1.6
            else:
                ang = b_to + (b_td - b_to) * smooth(v) - flex * math.sin(math.pi * v) ** 0.9
        else:
            w_td, w_to, flex = g.kw.get("fore_td", 14), g.kw.get("fore_to", -22), g.wrist_flex
            if planted:
                ang = w_td + (w_to - w_td) * s ** 1.4
            else:
                ang = w_to + (w_td - w_to) * smooth(v) - flex * math.sin(math.pi * v) ** 0.8
        pts = solve_leg((ax, anchor[1]), (tx, ty), lens, ang, bend)
        legs[key] = dict(pts=pts, planted=planted, ang=ang, toe=(tx, ty), far=far, kind=kind)
    return dict(t=t, hip=hip, sho=sho, legs=legs, hb=hb, sb=sb)
# ---------- gait drawing ----------
W_HIND = [17.0, 13.0, 10.0, 8.0, 6.6, 5.8, 5.2]
W_FORE = [12.5, 10.0, 8.2, 6.9, 6.0, 5.5, 5.1]


def leg_path(svg, d, fur, far):
    """A leg drawn so its top blends into the body: a near leg's outlined copy goes behind the body
    (only the part outside the body shows its muted outline), and an unoutlined copy on top hides the
    body's own outline where the leg joins it.  Far legs get a fainter outline."""
    if far:
        svg.path(d, fur, stroke=LEG_LINE, sw=LEG_LW * 0.8)
    elif svg.body_at is not None:
        list.insert(svg.body, svg.body_at,
                    f'<path d="{d}" fill="{fur}" stroke="{LEG_LINE}" stroke-width="{LEG_LW}" stroke-linejoin="round"/>')
        svg.body_at += 1
        svg.path(d, fur, stroke=None)
    else:
        svg.path(d, fur, stroke=LEG_LINE, sw=LEG_LW)


def leg_tube(svg, leg, widths, far, paw_r, wscale=1.0):
    h, k, j, toe = soften(list(leg["pts"]))
    mid = lambda a, b: ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
    pts = [h, mid(h, k), k, mid(k, j), j, mid(j, toe), toe]
    ws = [w * wscale * (0.9 if far else 1.0) for w in widths]
    fur = FUR_FAR if far else svg.grad(LEG_TOP, LEG_BOT)
    leg_path(svg, tube(pts, ws, 7), fur, far)
    lift = leg.get("paw_lift", 0.0)
    paw(svg, toe, paw_r * (0.92 if far else 1.0), far, 1.0, lift)


def paw_lift_for(leg, g, v):
    """A planted paw lies flat; a swinging one follows its pastern."""
    if v is None:
        return 0.0
    w = smooth(min(1.0, v / 0.18)) * smooth(min(1.0, (1 - v) / 0.3))
    return leg["ang"] * w


def tail_points(g, t, root, kind):
    """A low relaxed tail with a slow S travelling down it (phase lags along the length)."""
    L = {"walk": 41.0, "run": 44.0, "stalk": 40.0, "side": 3.0}[kind]
    out = []
    for s, drop, amp in ((0.25, 0.8, 0.9), (0.5, 2.4, 2.4), (0.75, 3.8, 3.4), (1.0, 4.2, 4.0)):
        ph = 2 * math.pi * (t - 0.85 * s)
        y = root[1] + drop + amp * math.sin(ph)
        if kind == "run":
            y -= 6.5 * s ** 1.4 + 0.5
        if kind == "side":   # on a wall the tail trails up behind and curls out, away from the edge
            y -= 3.0 + 18.0 * s ** 1.2
        if kind == "stalk":
            y += 0.0
        out.append((root[0] - L * s, y))
    if kind == "stalk":   # a slow tip twitch
        x, y = out[-1]
        out[-1] = (x, y - 2.0 + 2.2 * math.sin(4 * math.pi * t))
    return out


def draw_gait(svg, g, t, kind=None):
    P = gait_pose(g, t)
    kind = kind or g.name
    hip, sho = P["hip"], P["sho"]
    rump = (hip[0] - 8.5, hip[1] - 10.0)
    chest = (sho[0] + 5.0, sho[1] - 10.0 - g.kw.get("chest_up", 0.0))
    mid = (((rump[0] + chest[0]) / 2), (rump[1] + chest[1]) / 2 - 0.7 + 0.35 * (P["hb"] - P["sb"]))
    legs = P["legs"]
    paw_r = {"fore": 4.0, "hind": 4.3}
    for key in ("far_hind", "far_fore"):
        lg = legs[key]
        lg["paw_lift"] = paw_lift_for(lg, g, None if lg["planted"] else (((t - g.offs[["near_hind", "near_fore", "far_hind", "far_fore"].index(key)]) % 1.0 - g.duty) / (1 - g.duty)))
        leg_tube(svg, lg, W_HIND if lg["kind"] == "hind" else W_FORE, True, paw_r[lg["kind"]], g.kw.get("legw", 1.0))
    root = (rump[0] - 7.0, rump[1] - 5.0 + (0 if kind != "stalk" else 3.0))
    tc = tail_points(g, t, root, kind)
    tail(svg, root, tc, w=6.0)
    if kind == "stalk":   # shoulder blades riding up over the low back (drawn behind the body: only the bump shows)
        svg.path(path_from(ellipse_pts(chest[0] - 7.0, chest[1] - 10.5, 8.5, 5.5, -0.15, 16)), svg.grad(FUR_TOP, FUR_BOT))
    body(svg, [rump, mid, chest], g.kw.get("widths", [23.0, 22.0, 24.0]))
    for key in ("near_hind", "near_fore"):
        lg = legs[key]
        off = g.offs[["near_hind", "near_fore", "far_hind", "far_fore"].index(key)]
        v = None if lg["planted"] else ((t - off) % 1.0 - g.duty) / (1 - g.duty)
        lg["paw_lift"] = paw_lift_for(lg, g, v)
        leg_tube(svg, lg, W_HIND if lg["kind"] == "hind" else W_FORE, False, paw_r[lg["kind"]], g.kw.get("legw", 1.0))
    # head: held level, a little ahead of the shoulders; it bobs far less than the shoulders do
    hb = 0.35 * P["sb"] + 0.4 * math.cos(2 * math.pi * t + 0.6)
    hx = chest[0] + g.kw.get("head_dx", 11.0)
    hy = chest[1] - g.kw.get("head_dy", 9.0) + hb
    ears = g.kw.get("ears", (0.0, 2.0))
    head(svg, hx, hy, tilt=g.kw.get("tilt", 0.0), ear_l=ears[0], ear_r=ears[1], scale=g.kw.get("head_scale", 1.0) * (0.92 if kind == "side" else 1.0))
    return P


# ---------- three-segment legs for the static poses ----------
def leg3(svg, kind, anchor, toe, ang, far=False, lift=0.0, bend=None):
    lens, bend0, widths, r = (L_HIND, +1, W_HIND, 4.9) if kind == "hind" else (L_FORE, -1, W_FORE, 4.6)
    bend = bend0 if bend is None else bend
    pts = solve_leg(anchor, toe, lens, ang, bend)
    leg_tube(svg, dict(pts=pts, paw_lift=lift), widths, far, r)
    return pts


def tail_free(svg, root, pts, w=6.2):
    tail(svg, root, pts, w=w)


# ---------- walk, trot, stalk ----------
GAITS["walk"] = Gait("walk", 1.2, 99.0, 0.62, (0.0, 0.25, 0.5, 0.75), 33.0, 33.5, 5.5, 1.1, 70.0, widths=[24.0, 21.0, 26.0], hip_x=99.0, sh_hip=29.5, head_scale=0.96, hind_td=24, hind_to=8, fore_td=10, fore_to=-12)
GAITS["run"] = Gait("run", 1.2, 84.0, 0.45, (0.0, 0.5, 0.5, 0.0), 33.0, 32.0, 8.5, 2.0, 85.0, widths=[23.0, 20.0, 25.0],
                    hind_td=40, hind_to=8, hind_flex=55, fore_td=18, fore_to=-30, sh_hip=28.6, hip_x=86.0,
                    head_dy=6.0, head_dx=12.0, tilt=4.0, ears=(-14.0, -10.0))
GAITS["stalk"] = Gait("stalk", 1.25, 84.0, 0.72, (0.0, 0.25, 0.5, 0.75), 27.0, 23.5, 2.5, 0.4, 30.0, widths=[22.0, 19.0, 22.0], legw=0.84,
                      sh_hip=33.0, hip_x=78.0, chest_up=0.0, head_dy=-1.0, head_dx=13.0, tilt=10.0, ears=(6.0, 8.0),
                      hind_td=24, hind_to=8, hind_flex=22, fore_td=6, fore_to=-8, far_dx=-2.0)


# ---------- sit ----------
def sit_cat(svg, tail_tip=(22.0, 95.0), tail_mid=0.0, ears=(0.0, 0.0), eyes="open", tilt=-8.0, hdx=0.0, hdy=0.0, tucked_paw=False):
    cx = 88
    # hind foot lying forward under the haunch, then the haunch
    svg.path(tube([(cx - 8, 99.5), (cx + 2, 100.4), (cx + 11, 100.8)], [9, 7.5, 6.5]), FUR_FAR)
    haunch = ellipse_pts(cx - 7, 87, 18, 15, -0.15, 20)
    svg.path(path_from(haunch), svg.grad(FUR_TOP, FUR_BOT))
    body(svg, [(cx - 7, 88), (cx + 1, 74), (cx + 7, 62)], [28, 25, 24])
    leg(svg, (cx + 11, 70), (cx + 15, 102), 17, 17, 1, 7.2, True)
    leg(svg, (cx + 6, 72), (cx + 7, 102), 17, 17, 1, 7.8, False)
    # The lifted tail cuts this paw off in the first two flick frames.
    # Its exposed tip must lean with the tail, including its drawn outline.
    paw(svg, (cx + 12, 101.0), 5.4, mask_region=3 if tucked_paw else None)
    # tail round the front of the paws
    tx, ty = tail_tip
    tail(svg, (cx - 21, 96), [(cx - 22, 100), (cx - 6, 101.4), (cx + 12, 100.6 - tail_mid), (cx + tx, ty)], w=6.2)
    head(svg, cx + 12 + hdx, 46 + hdy, tilt=tilt, eyes=eyes, ear_l=ears[0], ear_r=ears[1])


EARS_FRONT = (7.0, 8.0)     # alert, turned toward a pointer in front
EARS_BACK = (-26.0, -24.0)  # turned back toward a pointer behind


def sit(svg, i):
    """0-3 tail sway (ears at rest), 4-6 slow blink, 7 ears front, 8 ears back, 9-11 tail flick."""
    sway = [0.0, 1.0, 0.0, -1.0][i] if i < 4 else 0.0
    if i < 4:
        sit_cat(svg, (22.0 + sway * 2.0, 95.0 - abs(sway) * 1.5 + 1.0 * (i == 1)), ears=(0.0, 0.6 * sway), tilt=-8 + 1.2 * sway)
    elif i < 7:
        sit_cat(svg, eyes=["half", "closed", "half"][i - 4], tilt=-6.5)
    elif i == 7:
        sit_cat(svg, ears=EARS_FRONT, tilt=-10)
    elif i == 8:
        sit_cat(svg, ears=EARS_BACK, tilt=-6)
    else:
        k = i - 9
        tip = [(24.0, 84.0), (20.0, 77.0), (25.0, 86.0)][k]
        sit_cat(svg, tip, tail_mid=[1.5, 2.5, 1.0][k], ears=(0.0, 3.0), tilt=-8, tucked_paw=k in (0,1))


# ---------- loaf ----------
def loaf_cat(svg, br=0.0, eyes="open", ears=(0.0, 0.0), tail_lift=0.0, tilt=-4.0):
    cx = 88.0
    cy = 89.0
    sy = 1.0 + 0.035 * br
    g = f'transform="translate({cx} {GROUND}) scale(1 {sy:.3f}) translate({-cx} {-GROUND})"'
    inner = Svg()
    inner.n = svg.n + 500
    # tail lying along the ground behind the loaf, its tip free to lift
    tail(inner, (cx - 27, 97), [(cx - 38, 100.4), (cx - 49, 100.0 - tail_lift * 0.3), (cx - 58, 98.0 - tail_lift)], w=6.2)
    loaf = ellipse_pts(cx, cy, 35, 15.2, 0, 24, squash=lambda a: 0.8 if math.sin(a) > 0 else 1.0)
    d = path_from(loaf)
    inner.path(d, inner.grad(FUR_TOP, FUR_BOT))
    c = inner.clip(d)
    st = []
    for k in range(5):
        x = cx - 22 + k * 9
        st.append(f'<path d="M{x:.2f},{cy-15:.2f} Q{x+3:.2f},{cy-8:.2f} {x+1:.2f},{cy-2:.2f}" stroke="{STRIPE}" stroke-width="2.6" fill="none" stroke-linecap="round"/>')
    st.append(f'<ellipse cx="{cx+28:.2f}" cy="{cy+3:.2f}" rx="8" ry="9" fill="{WHITE}"/>')
    inner.group(st, f'clip-path="url(#{c})"')
    inner.path(d, "none")
    # hind foot and tucked forepaws peeking out
    inner.path(path_from(ellipse_pts(cx - 24, cy + 11.4, 6.0, 3.0)), WHITE)
    inner.path(path_from(ellipse_pts(cx + 28, cy + 11.4, 7.4, 3.2)), WHITE)
    svg.defs += inner.defs
    svg.body.append(f"<g {g}>" + "".join(inner.body) + "</g>")
    head(svg, cx + 31, cy - 12 + 0.7 * br, tilt=tilt, eyes=eyes, ear_l=ears[0], ear_r=ears[1])


def loaf(svg, i):
    """0-2 breathing, 3-5 slow blink, 6 ears front, 7 ears back, 8-10 tail flick."""
    if i < 3:
        loaf_cat(svg, br=[0.0, 1.0, 0.5][i])
    elif i < 6:
        loaf_cat(svg, br=0.5, eyes=["half", "closed", "half"][i - 3], tilt=-2.5)
    elif i == 6:
        loaf_cat(svg, br=0.5, ears=EARS_FRONT, tilt=-6)
    elif i == 7:
        loaf_cat(svg, br=0.5, ears=EARS_BACK, tilt=-3)
    else:
        k = i - 8
        loaf_cat(svg, br=0.5, tail_lift=[10.0, 17.0, 8.0][k], ears=(0.0, 3.0))


# ---------- groom ----------
def groom_cat(svg, paw_at, hoff=(0.0, 0.0), tilt=-8.0, eyes="open", tongue=False, ears=(0.0, 0.0)):
    cx = 88
    svg.path(tube([(cx - 8, 99.5), (cx + 2, 100.4), (cx + 11, 100.8)], [9, 7.5, 6.5]), FUR_FAR)
    haunch = ellipse_pts(cx - 7, 87, 18, 15, -0.15, 20)
    svg.path(path_from(haunch), svg.grad(FUR_TOP, FUR_BOT))
    body(svg, [(cx - 7, 88), (cx + 1, 74), (cx + 7, 62)], [28, 25, 24])
    leg(svg, (cx + 11, 70), (cx + 15, 102), 17, 17, 1, 7.2, True)
    tail(svg, (cx - 21, 96), [(cx - 22, 100), (cx - 6, 101.4), (cx + 12, 100.6), (cx + 22, 96)], w=6.2)
    hx, hy = cx + 12 + hoff[0], 46 + hoff[1]
    head(svg, hx, hy, tilt=tilt, eyes=eyes, ear_l=ears[0], ear_r=ears[1], tongue=tongue)
    # the near forelimb raised to the face (or resting when paw_at is None)
    if paw_at is None:
        leg(svg, (cx + 6, 72), (cx + 7, 102), 17, 17, 1, 7.8, False)
        paw(svg, (cx + 12, 101.0), 5.4)
    else:
        sh = (cx + 6, 71.0)
        P = (cx + paw_at[0], paw_at[1])
        elbow = two_bone(sh, P, 15.0, 14.0, -1)
        svg.path(tube([sh, elbow, P], [9.0, 7.0, 6.0]), svg.grad(FUR_TOP, FUR_BOT))
        paw(svg, P, 5.2, False, 1.0, paw_at[2] if len(paw_at) > 2 else 0.0)
        paw(svg, (cx + 12, 101.0), 5.4, True)


GROOM_POSES = [
    # paw target (x rel cx, y, lift deg), head offset, tilt, eyes, tongue
    dict(paw_at=None),                                                              # 0 settled
    dict(paw_at=(23, 66, 20), hoff=(1, 1), tilt=-2),                                # 1 paw lifts
    dict(paw_at=(25, 58, 50), hoff=(2, 4), tilt=6, tongue=True),                    # 2 lick
    dict(paw_at=(25, 60, 40), hoff=(2, 3), tilt=9, tongue=False),                   # 3 lick, other side
    dict(paw_at=(24, 53, 75), hoff=(0, 1), tilt=0, eyes="closed"),                  # 4 wipe: cheek
    dict(paw_at=(22, 43, 95), hoff=(-1, 1), tilt=-3, eyes="closed"),                # 5 wipe: over the eye
    dict(paw_at=(15, 34, 100), hoff=(-2, 2), tilt=-6, eyes="closed", ears=(0, -8)), # 6 wipe: past the ear
    dict(paw_at=(23, 57, 60), hoff=(0, 3), tilt=3),                                 # 7 back to the mouth
    dict(paw_at=(21, 78, 10), hoff=(1, 1), tilt=-5, eyes="half"),                   # 8 lowering
]


def groom(svg, i):
    groom_cat(svg, **GROOM_POSES[i])


# ---------- stretch ----------
def stretch_cat(svg, hip_h, sh_h, reach, head_up, rear_lift=0.0, mouth=False, eyes="open", tail_up=0.0, fore_ang=70.0, fbend=-1,
                hdx=0.0, hdy=0.0, tilt_add=0.0, ears=None, tongue=False, near_toe=None):
    hip_h, sh_h, reach = hip_h * LEGK, sh_h * LEGK, reach * LEGK
    hx = 80.0
    sx = hx + 28.6
    hip = (hx, GROUND - hip_h)
    sho = (sx, GROUND - sh_h)
    rump = (hip[0] - 8.5, hip[1] - 10.0)
    chest = (sho[0] + 5.0, sho[1] - 10.0)
    mid = ((rump[0] + chest[0]) / 2, (rump[1] + chest[1]) / 2 - 1.0)
    # far legs
    leg3(svg, "hind", (hip[0] + 1.5, hip[1]), (hx + 4.5, FOOT_Y), 32.0, True)
    leg3(svg, "fore", (sho[0] + 1.5, sho[1]), (sx + 1.5 + reach * 0.82, FOOT_Y), fore_ang, True, bend=fbend)
    root = (rump[0] - 7.0, rump[1] - 5.0)
    tail(svg, root, [(root[0] - 7.0, root[1] - 6.0 - 3 * tail_up), (root[0] - 10.0, root[1] - 15.0 - 6 * tail_up),
                     (root[0] - 8.0 + 3 * tail_up, root[1] - 21.0 - 9 * tail_up), (root[0] - 3.0 + 4 * tail_up, root[1] - 25.0 - 11 * tail_up)], w=6.0)
    body(svg, [rump, mid, chest], [24.0, 21.0, 26.0])
    # near hind: planted, or stretched out straight behind
    rl = rear_lift
    toe = (hx + 4.0 - 32.0 * LEGK * rl, FOOT_Y - 21.0 * LEGK * rl)
    ang = 32.0 - 112.0 * rl
    leg3(svg, "hind", hip, toe, ang, False, lift=ang * rl)
    leg3(svg, "fore", sho, (sx + reach, FOOT_Y) if near_toe is None else (sx + reach + near_toe[0], FOOT_Y + near_toe[1]), fore_ang, False, bend=fbend,
         lift=0.0 if near_toe is None else near_toe[2])
    el, er = ears if ears is not None else (-8 * (1 - head_up), -6 * (1 - head_up))
    head(svg, chest[0] + 11.0 + hdx, chest[1] - 9.0 + 20.0 * (1 - head_up) * 0.45 + hdy, tilt=24.0 * (1 - head_up) + tilt_add, eyes=eyes, mouth=mouth,
         ear_l=el, ear_r=er, tongue=tongue)


STRETCH_POSES = [
    dict(hip_h=26.0, sh_h=22.0, reach=10.0, head_up=0.9, fore_ang=45.0),                                         # 0 lean forward
    dict(hip_h=30.0, sh_h=15.0, reach=24.0, head_up=0.3, fore_ang=75.0, tail_up=0.5, fbend=1),                           # 1 down
    dict(hip_h=31.5, sh_h=11.5, reach=28.0, head_up=0.1, fore_ang=82.0, mouth=True, eyes="closed", tail_up=0.9, fbend=1),  # 2 full stretch, yawn
    dict(hip_h=31.0, sh_h=12.0, reach=28.0, head_up=0.15, fore_ang=82.0, mouth=True, eyes="closed", tail_up=1.0, fbend=1), # 3 hold
    dict(hip_h=28.0, sh_h=22.0, reach=14.0, head_up=0.8, fore_ang=55.0, eyes="half", tail_up=0.3),               # 4 rise
    dict(hip_h=27.5, sh_h=25.0, reach=6.0, head_up=1.0, rear_lift=0.45, eyes="half", fore_ang=30.0),             # 5 hind leg starts back
    dict(hip_h=27.5, sh_h=24.0, reach=8.0, head_up=1.0, rear_lift=1.0, eyes="closed", fore_ang=35.0),            # 6 hind leg stretched
    dict(hip_h=27.5, sh_h=26.5, reach=2.0, head_up=1.0, rear_lift=0.25, fore_ang=20.0),                          # 7 settling
]


def stretch(svg, i):
    stretch_cat(svg, **STRETCH_POSES[i])


# ---------- curl up to sleep ----------
def curl_cat(svg, c, br=0.0, tw=0.0):
    """c = 0 loaf, 0.5 half curled, 1 curled with the tail tucked under the chin; br breathes; tw twitches an ear."""
    cx = 86.0
    ry = 14.8 + 4.5 * c
    rx = 34.5 - 5.0 * c
    cy = GROUND - 0.8 * ry - 0.8
    sy = 1.0 + 0.045 * br
    g = f'transform="translate({cx} {GROUND}) scale(1 {sy:.3f}) translate({-cx} {-GROUND})"'
    inner = Svg()
    inner.n = svg.n + 500
    loaf_pts = ellipse_pts(cx, cy, rx, ry, 0, 24, squash=lambda a: 0.8 if math.sin(a) > 0 else 1.0)
    d = path_from(loaf_pts)
    inner.path(d, inner.grad(FUR_TOP, FUR_BOT))
    cid = inner.clip(d)
    st = []
    for k in range(5):
        x = cx - 22 + k * 9.5
        st.append(f'<path d="M{x:.2f},{cy-ry-1:.2f} Q{x+3:.2f},{cy-ry*0.5:.2f} {x+1:.2f},{cy:.2f}" stroke="{STRIPE}" stroke-width="2.6" fill="none" stroke-linecap="round"/>')
    inner.group(st, f'clip-path="url(#{cid})"')
    inner.path(d, "none")
    # The rear paw is tucked beneath the tail and follows it when the cat leans.
    inner.body.append('<g data-region="3">' if c == 1 else '<g>')
    inner.path(path_from(ellipse_pts(cx - 24, cy + ry * 0.8, 6.0, 2.8)), WHITE)
    inner.body.append('</g>')
    svg.defs += inner.defs
    svg.body.append(f"<g {g}>" + "".join(inner.body) + "</g>")
    # head: lifts at c = 0, tucked down onto the forepaws at c = 1
    hx = cx + lerp(31.0, 27.0, c)
    hy = lerp(cy - 12.0, cy - 2.0, c) + 0.5 * br
    inner2 = Svg()
    inner2.n = svg.n + 900
    paws = path_from(ellipse_pts(cx + 29, cy + ry * 0.78, 8.2, 3.4))
    # The forepaw stays with the chin resting on it, including the whisker ink.
    svg.body.append('<g data-region="0">' if c == 1 else '<g>')
    svg.path(paws, WHITE)
    svg.body.append('</g>')
    # tail: along the ground and round the front of the paws, its tip tucked under the chin. It is
    # drawn before the head, so the face (closed eyes, nose) always shows above it.
    wrap = [(cx - 31, cy + 5.0), (cx - 20, cy + ry * 0.8 - 3.5), (cx + 4, cy + ry * 0.8 - 3.2), (cx + 26, cy + ry * 0.8 - 3.6)]
    tip = (cx + lerp(30.0, 36.0, c), cy + ry * 0.8 - lerp(3.5, 5.5, c))
    tail(svg, (cx - 30, cy + 3.0), wrap[1:] + [tip], w=6.4)
    head(svg, hx, hy, tilt=lerp(-2.0, 38.0, c), eyes="half" if c < 0.2 else "closed", ear_l=tw * 0.4 - 4 * c, ear_r=tw - 5 * c, scale=0.98)


def nap(svg, i):
    """0-2 curling in, 3-6 breathing, 7-8 ear twitch."""
    if i < 3:
        curl_cat(svg, [0.0, 0.5, 1.0][i])
    elif i < 7:
        curl_cat(svg, 1.0, br=[0.0, 0.6, 1.0, 0.6][i - 3])
    else:
        curl_cat(svg, 1.0, br=0.2, tw=[-16.0, 7.0][i - 7])
# ---------- the pounce (A) ----------
# One connected silhouette, keyed by phase (timing lives in POUNCE_TIMING, mirrored by the shader):
# notice, crouch (2), wiggle (2, played back, and forth), launch, flight (2: stretch, apex hang),
# landing (2: front paws first, then the hind legs swing under), settle (2: pin, head down, tail flick).
# Planted paws keep the same cell x through crouch and wiggle (the cat hasn't moved yet) and through
# landing and settle (it has arrived), so they never slide.
HIND0, FORE0 = 68.0, 114.0      # paws before the leap (cell x)
FORE1 = 124.0                   # front paws where they land
P_KEYS = [
    # rump, chest, head (x, y, tilt), hind paw (x, y, reach), fore paw (x, y, reach), tail [3], ears
    dict(rump=(66, 77), chest=(110, 78), head=(125, 69, -2), hind=(HIND0, 103, 0), fore=(FORE0, 103, 0),
         tail=[(52, 74), (40, 74), (29, 77)], ears=(6, 8)),                                          # 0 notice
    dict(rump=(66, 80), chest=(110, 87), head=(125, 82, -3), hind=(HIND0, 103, 0), fore=(FORE0, 103, 0),
         tail=[(52, 79), (40, 81), (28, 83)], ears=(6, 8)),                                          # 1 crouch, going down
    dict(rump=(67, 82), chest=(110, 94), head=(125, 89, -5), hind=(HIND0, 103, 0), fore=(FORE0, 103, 0),
         tail=[(52, 83), (40, 85), (28, 87)], ears=(6, 8)),                                          # 2 crouch, chest low, hind legs gathered, rump up
    dict(rump=(65, 80), chest=(110, 93), head=(125, 88, -5), hind=(HIND0, 103, 0), fore=(FORE0, 103, 0),
         tail=[(51, 82), (39, 84), (28, 83)], ears=(6, 8)),                                          # 3 wiggle, rear up left
    dict(rump=(69, 80), chest=(110, 93), head=(125, 88, -5), hind=(HIND0, 103, 0), fore=(FORE0, 103, 0),
         tail=[(55, 82), (43, 84), (31, 87)], ears=(6, 8)),                                          # 4 wiggle, rear up right
    dict(rump=(78, 66), chest=(114, 45), head=(129, 38, -12), hind=(HIND0, 103, 1), fore=(142, 54, 1),
         tail=[(64, 66), (50, 66), (37, 64)], ears=(-2, 0)),                                         # 5 late push: hind paw still planted at HIND0, legs straight, body up ~30 deg, front legs reaching
    dict(rump=(76, 60), chest=(118, 58), head=(134, 51, -4), hind=(46, 80, 1), fore=(148, 76, 1),
         tail=[(62, 60), (48, 60), (35, 58)], ears=(-4, -2)),                                        # 6 apex: stretched long, brief hang
    dict(rump=(78, 59), chest=(121, 69), head=(136, 65, 8), hind=(52, 86, 1), fore=(142, 98, 1),
         tail=[(64, 58), (50, 57), (37, 54)], ears=(-4, -2)),                                        # 7 falling: nose down, paws reaching for the ground
    dict(rump=(76, 68), chest=(117, 74), head=(133, 70, 8), hind=(60, 98, 1), fore=(FORE1, 103, 0),
         tail=[(62, 64), (49, 62), (37, 58)], ears=(0, 2)),                                          # 8 touch: front paws down together
    dict(rump=(79, 80), chest=(119, 84), head=(134, 80, 10), hind=(68, 100, 1), fore=(FORE1, 103, 0),
         tail=[(65, 76), (52, 74), (40, 70)], ears=(2, 4)),                                          # 9 squash: chest dipped, body ~9% shorter, hind legs swinging under
    dict(rump=(79, 80), chest=(116, 90), head=(132, 89, 18), hind=(80, 103, 0), fore=(FORE1, 103, 0),
         tail=[(65, 78), (52, 79), (40, 74)], ears=(4, 6)),                                          # 10 pin: head down at the paws
    dict(rump=(79, 80), chest=(116, 90), head=(132, 89, 18), hind=(80, 103, 0), fore=(FORE1, 103, 0),
         tail=[(65, 78), (52, 79), (42, 68)], ears=(4, 6)),                                          # 11 pin, tail flick
    dict(rump=(74, 74), chest=(113, 70), head=(128, 60, -8), hind=(HIND0, 103, 0), fore=(130, 90, 1),
         tail=[(58, 74), (45, 74), (33, 76)], ears=(2, 4)),                                          # 12 early push (spare cell 93): hind legs part extended, paw planted at HIND0, body rising, front paws lifting
]
# (frame, seconds, progress of the leap at the end of it): the shader plays this table (POUNCE_SEQ).
# Frame 12 is the early push, stored in the spare cell after nap (animation "pounce_push"). The sprite
# holds still (p = 0) through both push cells, so the planted hind paws keep one screen x from the crouch
# to the last push cell; the forward push is drawn inside the cells.
POUNCE_TIMING = [(0, 0.2, 0.0), (1, 0.2, 0.0), (2, 0.2, 0.0), (3, 0.12, 0.0), (4, 0.12, 0.0), (3, 0.12, 0.0),
                 (4, 0.12, 0.0), (12, 0.06, 0.0), (5, 0.06, 0.0), (6, 0.1, 0.62), (7, 0.13, 0.88), (8, 0.07, 1.0),
                 (9, 0.1, 1.0), (10, 0.18, 1.0), (11, 0.2, 1.0)]


def pounce(svg, i):
    k = P_KEYS[i]
    if i in (6, 7):   # the stretched flight poses are wide: shifted so the first flight body sits where the late push body was
        sh = lambda q: (q[0] - 3,) + tuple(q[1:])
        k = dict(k, rump=sh(k["rump"]), chest=sh(k["chest"]), head=sh(k["head"]), hind=sh(k["hind"]),
                 fore=sh(k["fore"]), tail=[sh(q) for q in k["tail"]])
    svg.dy = 0.0
    rump, chest = k["rump"], k["chest"]
    arch = -2.0 if i in (6, 7) else (1.5 if i in (2, 3, 4) else 0.0)
    mid = ((rump[0] + chest[0]) / 2, (rump[1] + chest[1]) / 2 + 3.0 + arch)
    hip, sho = (rump[0] + 3, rump[1] + 6), (chest[0] - 3, chest[1] + 4)
    hx, hy, hr = k["hind"]
    fx, fy, fr = k["fore"]
    # far legs a little behind the near ones (on landing the front paws are together)
    leg(svg, (hip[0] + 3, hip[1] - 1), (hx + 3, hy), 18.5, 17.5, -1, 7.0, True, reach=bool(hr))
    leg(svg, (sho[0] + 3, sho[1] - 1), (fx + 3, fy), 18.5, 17.5, 1, 7.0, True, reach=bool(fr))
    tail(svg, (rump[0] - 2, rump[1] - 3), k["tail"])
    body(svg, [rump, mid, chest], [27, 25, 26])
    leg(svg, hip, (hx, hy), 18.5, 17.5, -1, 7.8, False, reach=bool(hr))
    leg(svg, sho, (fx, fy), 18.5, 17.5, 1, 7.8, False, reach=bool(fr))
    hx_, hy_, tl = k["head"]
    head(svg, hx_, hy_, tilt=tl, eyes="open", ear_l=k["ears"][0], ear_r=k["ears"][1], mouth=(i in (6, 7)))


# ---------- corner turn: top edge to side edge ----------
# Four cells, one per phase, each with its own corner point CORNER[i] (the cell point where the top edge
# meets the side edge).  The cat is above the top edge and to the right of the side edge, so the rear
# stands on the top edge while the front reaches down the wall.  Drawn in cell points (rig scale 1.2).
CORNER_X = 106.0
CORNER_Y = (74.0, 74.0, 52.0, 26.0)


def leg_free(svg, hip, foot, l1, l2, bend, w, far, pawrot=0.0):
    """A leg to any foot position (the ground clamp of leg() does not apply on a wall)."""
    d = math.hypot(foot[0] - hip[0], foot[1] - hip[1])
    l1, l2 = max(l1, d * 0.56), max(l2, d * 0.56)
    knee = two_bone(hip, foot, l1, l2, bend)
    fur = FUR_FAR if far else svg.grad(LEG_TOP, LEG_BOT)
    hip_, knee_, foot_ = soften([hip, knee, foot])
    leg_path(svg, tube([hip_, knee_, foot_], [w * 1.3, w * 0.95, w * 0.72]), fur, far)
    paw(svg, foot_, w * 0.62, far, 1.0, -pawrot)


def corner(svg, i):
    cx, T = CORNER_X, CORNER_Y[i]
    top = lambda x: (cx + x, T - 3.6)            # a paw on the top edge (sole on the border)
    wall = lambda y: (cx + 2.6, T + y - 1.0)      # a paw on the side edge, y below the corner
    if i == 0:      # arrive: standing on the top edge, front paws at the corner, head up, and forward
        rump, mid, chest, head_ = (cx - 74, T - 36), (cx - 46, T - 37), (cx - 20, T - 36), (cx - 5, T - 48)
        tilt, hind, fore = 6.0, ((-64, 0), (-52, 0)), (("top", -6), ("top", -16))
        tailp = [(cx - 86, T - 37), (cx - 94, T - 32), (cx - 99, T - 33)]
    elif i == 1:    # look down: chest and head dip over the edge, one front paw feels for the wall
        rump, mid, chest, head_ = (cx - 74, T - 35), (cx - 46, T - 33), (cx - 20, T - 30), (cx + 8, T - 28)
        tilt, hind, fore = 42.0, ((-64, 0), (-52, 0)), (("top", -4), ("wall", 8))
        tailp = [(cx - 86, T - 36), (cx - 94, T - 31), (cx - 99, T - 30)]
    elif i == 2:    # front paws over: chest on the wall side, back arched round the corner
        rump, mid, chest, head_ = (cx - 46, T - 34), (cx - 8, T - 22), (cx + 24, T + 5), (cx + 32, T + 28)
        tilt, hind, fore = 76.0, ((-30, 0), (-38, 0)), (("wall", 16), ("wall", 30))
        tailp = [(cx - 62, T - 35), (cx - 78, T - 30), (cx - 92, T - 30)]
    else:           # hind paws at the corner, the rest of the body already down the wall
        rump, mid, chest, head_ = (cx + 6, T - 8), (cx + 26, T + 12), (cx + 28, T + 31), (cx + 33, T + 55)
        tilt, hind, fore = 84.0, ((-6, 0), (-16, 0)), (("wall", 30), ("wall", 44))
        tailp = [(cx - 8, T - 18), (cx - 24, T - 20), (cx - 38, T - 16)]
    hip = (rump[0] + 4, rump[1] + 8)
    sho = (chest[0] - 4, chest[1] + 8) if i < 2 else (chest[0] - 4, chest[1] - 2)
    if i == 3:
        hip = (rump[0] + 2, rump[1] + 6)
        sho = (chest[0] - 6, chest[1] - 2)
    def paws(lst, anchor, kind, far):
        for ((k, v), idx) in zip(lst, range(2)):
            pass
    def fpos(spec):
        k, v = spec
        return top(v) if k == "top" else wall(v), (0.0 if k == "top" else 90.0)
    hp = [(top(hind[0][0]), 0.0), (top(hind[1][0]), 0.0)]
    fp = [fpos(fore[0]), fpos(fore[1])]
    # far legs first: the second hind paw, the second front paw
    leg_free(svg, (hip[0] + 3, hip[1] - 1), hp[1][0], 15.0, 15.0, -1, 7.0, True, hp[1][1])
    leg_free(svg, (sho[0] + 3, sho[1] - 1), fp[1][0], 15.0, 15.0, 1, 7.0, True, fp[1][1])
    tail(svg, (rump[0] - 2, rump[1] - 3), tailp)
    body(svg, [rump, mid, chest], [29, 26, 27])
    leg_free(svg, hip, hp[0][0], 15.0, 15.0, -1, 7.8, False, hp[0][1])
    leg_free(svg, sho, fp[0][0], 15.0, 15.0, 1, 7.8, False, fp[0][1])
    head(svg, head_[0], head_[1], tilt=tilt, eyes="open", ear_l=6.0, ear_r=8.0, scale=1.12)


# ---------- the pointer ride ----------
# The cat notices the pointer, hops up, catches it with its front paws, and dangles; a hard jiggle shakes it
# loose, it rights itself in the air, lands on its feet, and shakes itself off.  Every cell is drawn by
# rig(): one cat in its own body frame (+x forward along the spine, +y toward the belly), placed in the
# cell by an origin and an angle, so the same drawing serves a cat standing, rising, or hanging head-up.
# RIDE_GRIP is the cell point where the front paws hold the pointer (hop, dangle, release cells: the sprite
# swings about it).  RIDE_PIVOT is the cell point the sprite turns about in free fall (twist cells); its
# feet are RIDE_FEET_DY cell points below it when the cat is about to land.
RIDE_GRIP = (85.0, 16.0)
RIDE_PIVOT = (85.0, 66.0)
RIDE_FEET_DY = 38.0
SOLE = GROUND - 3.6          # paw centre while planted


def _limb(svg, hip, foot, bend, w, far, reach=False):
    d = math.hypot(foot[0] - hip[0], foot[1] - hip[1])
    l1 = l2 = max(18.5 * LEGK, d * (0.505 if reach else 0.56))
    l1, l2 = max(l1, d * 0.56), max(l2, d * 0.56)
    if reach:
        l1 = l2 = d * 0.505
    knee = two_bone(hip, foot, l1, l2, bend)
    fur = FUR_FAR if far else svg.grad(LEG_TOP, LEG_BOT)
    hip_, knee_, foot_ = soften([hip, knee, foot])
    leg_path(svg, tube([hip_, knee_, foot_], [w * 1.3, w * 0.95, w * 0.72]), fur, far)
    paw(svg, foot, w * 0.62, far, 1.0, 0.0)


def rig(svg, org, ang=0.0, anchor=None, rump=(-22.0, 0.0), chest=(22.0, 0.0), arch=0.0, widths=(27.0, 25.0, 26.0),
        head_off=(15.0, -9.0), head_tilt=0.0, eyes="open", mouth=False, ears=(6.0, 8.0),
        hind=(-1.0, 17.0), fore=(7.0, 19.0), hind_far=None, fore_far=None, reach=False,
        roll=(0.0, 0.0, 0.0), tail_rel=((-14, -3), (-26, -3), (-37, 0)), planted=None, tailw=6.0, hscale=1.0, k=1.0):
    """Draw one cat.  org/ang place the body frame in the cell (anchor=(local point, cell point) instead fixes
    org so that point lands on the cell point).  hind/fore are the near paw's offset from its hip (cell
    points); roll = (head, front, rear) roll angles in degrees about the spine: 0 belly down, 180 on its back,
    legs and head follow cos(roll), which is how a profile view of a twist reads."""
    mid = ((rump[0] + chest[0]) / 2, (rump[1] + chest[1]) / 2 + 3.0 + arch)
    hip, sho = (rump[0] + 3, rump[1] + 6), (chest[0] - 3, chest[1] + 4)
    a = math.radians(ang)
    ca, sa = math.cos(a), math.sin(a)
    R = lambda p: (p[0] * ca - p[1] * sa, p[0] * sa + p[1] * ca)
    ph, pf, pr = (math.cos(math.radians(r)) for r in roll)
    if planted:   # global x of the planted paws (ang 0 only): offsets that put the soles on the ground
        hind = (planted[0] - (org[0] + hip[0]), SOLE - (org[1] + hip[1]))
        fore = (planted[1] - (org[0] + sho[0]), SOLE - (org[1] + sho[1]))
    hind = (hind[0], hind[1] * pr)
    fore = (fore[0], fore[1] * pf)
    hf = hind_far or (hind[0] + 3, hind[1])
    ff = fore_far or (fore[0] + 3, fore[1])
    hf, ff = (hf[0], hf[1] * (pr if hind_far is None else 1)), (ff[0], ff[1] * (pf if fore_far is None else 1))
    hfp = (hip[0] + 3 + hf[0] - 3, hip[1] - 1 + hf[1])
    if anchor:
        loc = {"fore_foot": (sho[0] + fore[0], sho[1] + fore[1]), "hind_foot": (hip[0] + hind[0], hip[1] + hind[1]),
               "org": (0.0, 0.0), "head": (chest[0] + head_off[0], chest[1] + head_off[1])}[anchor[0]]
        r = R(loc)
        org = (anchor[1][0] - k * r[0], anchor[1][1] - k * r[1])
    n = len(svg.body)
    _limb(svg, (hip[0] + 3, hip[1] - 1), (hip[0] + 3 + hf[0], hip[1] - 1 + hf[1]), -1, 7.0, True, reach)
    _limb(svg, (sho[0] + 3, sho[1] - 1), (sho[0] + 3 + ff[0], sho[1] - 1 + ff[1]), 1, 7.0, True, reach)
    root = (rump[0] - 2.0, rump[1] - 3.0)
    tail(svg, root, [(rump[0] + p[0], rump[1] + p[1]) for p in tail_rel], w=tailw)
    body(svg, [rump, mid, chest], list(widths))
    _limb(svg, hip, (hip[0] + hind[0], hip[1] + hind[1]), -1, 7.8, False, reach)
    _limb(svg, sho, (sho[0] + fore[0], sho[1] + fore[1]), 1, 7.8, False, reach)
    hx, hy = chest[0] + head_off[0], chest[1] + head_off[1] * (1.0 if ph >= 0 else 1.0)
    hy = chest[1] + head_off[1] * (ph if abs(ph) > 0.35 else (0.35 if ph >= 0 else -0.35))
    m = len(svg.body)
    head(svg, hx, hy, tilt=0.0, eyes=eyes, ear_l=ears[0], ear_r=ears[1], mouth=mouth, scale=hscale)
    hd = list.pop(svg.body)
    sy = ph if abs(ph) > 0.35 else (0.35 if ph >= 0 else -0.35)
    svg.body.append(f'<g transform="translate({hx:.2f} {hy:.2f}) rotate({head_tilt:.2f}) scale(1 {sy:.3f}) translate({-hx:.2f} {-hy:.2f})">{hd}</g>')
    items = list(svg.body[n:])
    del svg.body[n:]
    svg.body.append(f'<g transform="translate({org[0]:.2f} {org[1]:.2f}) rotate({ang:.2f}) scale({k:.3f})">' + "".join(items) + "</g>")
    svg.body_at = None
    return org


def _stand(svg, org=(88.0, 77.5), **kw):
    kw.setdefault("planted", (68.0, 114.0))
    return rig(svg, org, **kw)


# 0-1 notice (look up at the pointer, gather).  Feet planted at x 68 / 114 like the pounce.
def ride_notice(svg, i):
    if i == 0:
        _stand(svg, head_off=(14.0, -14.0), head_tilt=-30.0, ears=(2.0, 3.0), tail_rel=((-14, -3), (-27, -6), (-38, -10)))
    else:
        _stand(svg, org=(88.0, 86.0), rump=(-21.0, -6.0), chest=(22.0, 6.0), arch=1.5, head_off=(14.0, -13.0), head_tilt=-34.0,
               ears=(4.0, 5.0), tail_rel=((-14, -3), (-26, 0), (-37, 4)))


# 0-3 hop-up: push-off, rising, reaching at the apex, the catch.  The cat is drawn in the box frame; the box
# is moved on the arc, so these only show the shape of the leap.
def ride_hop(svg, i):
    if i == 0:      # push: stretched along a 38 degree line, hind paws still on the floor, arms reaching
        rig(svg, (0, 0), -38.0, anchor=("hind_foot", (66.0, SOLE)), rump=(-24.0, 0.0), chest=(24.0, 0.0),
            hind=(-16.0, 10.0), fore=(24.0, -1.0), head_off=(15.0, -9.0), head_tilt=-6.0, ears=(-2.0, 0.0), reach=True, k=1.0,
            tail_rel=((-12, -3), (-24, -2), (-35, 3)))
    elif i == 1:    # rising, almost vertical
        rig(svg, (0, 0), -64.0, anchor=("org", (84.0, 58.0)), rump=(-24.0, 0.0), chest=(24.0, 0.0),
            hind=(-15.0, 9.0), fore=(26.0, -3.0), head_off=(15.0, -9.0), head_tilt=-8.0, ears=(-4.0, -2.0), reach=True, k=0.92,
            tail_rel=((-12, 2), (-22, 5), (-30, 9)))
    elif i == 2:    # apex: paws open above the pointer, mouth open
        rig(svg, (0, 0), -82.0, anchor=("fore_foot", (86.0, 12.0)), rump=(-23.0, 0.0), chest=(23.0, 0.0),
            hind=(-13.0, 10.0), fore=(27.0, -2.0), fore_far=(28.0, 5.0), head_off=(9.0, -16.0), head_tilt=-14.0, ears=(-4.0, -2.0), mouth=True, reach=True, k=0.88,
            tail_rel=((-12, 4), (-22, 10), (-30, 18)))
    else:           # catch: paws closed on the pointer, arms still bent from the impact
        rig(svg, (0, 0), -88.0, anchor=("fore_foot", RIDE_GRIP), hind=(-17.0, 4.0), fore=(18.0, -3.0), fore_far=(20.0, -4.0),
            head_off=(7.0, -17.0), head_tilt=-16.0, ears=(0.0, 2.0), eyes="open", k=0.84,
            tail_rel=((-12, 5), (-20, 12), (-26, 19)))


def _dangle(svg, hind=(-27.0, 4.0), hind_far=(-25.0, 1.0), tail_rel=((-9, -1), (-17, 0), (-23, 3)), **kw):
    kw.setdefault("head_off", (6.0, -17.0))
    rig(svg, (0, 0), -90.0, anchor=("fore_foot", RIDE_GRIP), fore=(24.0, -1.0), fore_far=(26.0, -2.0), hind=hind,
        hind_far=hind_far, tail_rel=tail_rel, k=0.84, **kw)


# 0-3 dangle: straight hang, hind legs swung to the belly side, to the back side, and gritting through a hard pull.
# The shader swings the whole sprite about RIDE_GRIP and picks 1 / 2 by the swing's direction (the legs lag).
def ride_dangle(svg, i):
    if i == 0:
        _dangle(svg, head_tilt=-12.0, ears=(4.0, 6.0))
    elif i == 1:
        _dangle(svg, hind=(-17.0, 12.0), hind_far=(-15.0, 9.0), tail_rel=((-9, 1), (-16, 5), (-20, 11)),
                head_tilt=-10.0, ears=(5.0, 7.0))
    elif i == 2:
        _dangle(svg, hind=(-29.0, -5.0), hind_far=(-27.0, -8.0), tail_rel=((-9, -4), (-17, -8), (-24, -9)),
                head_tilt=-14.0, ears=(3.0, 5.0))
    else:
        _dangle(svg, hind=(-30.0, 3.0), hind_far=(-28.0, 0.0), head_tilt=-22.0, ears=(-8.0, -6.0), mouth=True,
                tail_rel=((-9, -2), (-17, -2), (-24, -1)))


# 0 release: the grip slips, paws spread, mouth open, tail puffed
def ride_release(svg, i):
    rig(svg, (0, 0), -90.0, anchor=("fore_foot", (85.0, 18.0)), fore=(24.0, -6.0), fore_far=(25.0, 7.0), hind=(-24.0, 6.0),
        hind_far=(-23.0, -7.0), head_off=(6.0, -17.0), head_tilt=-26.0, ears=(-8.0, -6.0), mouth=True, k=0.84,
        tail_rel=((-8, -6), (-14, -13), (-18, -22)), tailw=8.0)


# 0-5 the righting twist in profile, drawn about RIDE_PIVOT: roll angles (head, front, rear) from on its back
# to feet down.  The head turns first, then the front legs, and chest, then the hind end (the real order).
TWIST = [((180, 180, 180), 0.0, -6.0), ((125, 180, 180), 0.0, -4.0), ((60, 140, 180), 0.0, 0.0), ((15, 80, 160), 0.15, 4.0),
         ((0, 25, 90), 0.4, 6.0), ((0, 0, 0), 1.0, 6.0)]


def ride_twist(svg, i):
    roll, rf, arch = TWIST[i]
    waist = 25.0 - 7.0 * math.sin(math.pi * min(1.0, i / 4.0))
    fore = (7.0 + 3.0 * rf, 19.0 + 11.4 * rf)      # the last cell is the landing brace: soles 104 - 3.6 down
    hind = (-2.0 - 1.0 * rf, 17.0 + 11.4 * rf)
    tails = [((-12, -9), (-20, -17), (-23, -26)), ((-12, -8), (-22, -13), (-31, -17)), ((-13, -5), (-26, -4), (-37, 0)),
             ((-13, 0), (-24, 5), (-31, 12)), ((-13, 2), (-23, 8), (-28, 16)), ((-13, 1), (-24, 5), (-31, 8))][i]
    rig(svg, RIDE_PIVOT, 0.0, arch=arch, widths=(27.0, waist, 26.0), roll=roll, fore=fore, hind=hind, reach=False,
        head_off=(15.0, -9.0), head_tilt=(8.0 if i < 4 else 0.0), ears=(-6.0, -4.0) if i < 5 else (-2.0, 0.0), mouth=(i < 2),
        eyes="open", tail_rel=tails, tailw=7.0 if i < 2 else 6.0)


# 0-2 land: impact squash, recover, stand dazed
def ride_land(svg, i):
    if i == 0:
        _stand(svg, org=(88.0, 85.0), rump=(-21.0, -2.0), chest=(23.0, 3.0), widths=(30.0, 23.0, 29.0), head_off=(15.0, -4.0),
               head_tilt=6.0, eyes="closed", ears=(5.0, 7.0), tail_rel=((-14, -3), (-26, -1), (-37, -3)))
    elif i == 1:
        _stand(svg, org=(88.0, 82.0), rump=(-22.0, -1.0), chest=(22.0, 2.0), head_off=(15.0, -8.0), head_tilt=10.0, eyes="half",
               ears=(3.0, 5.0), tail_rel=((-14, -4), (-26, -6), (-37, -8)))
    else:
        _stand(svg, head_off=(15.0, -9.0), head_tilt=4.0, eyes="half", ears=(2.0, 4.0), tail_rel=((-14, -4), (-26, -8), (-35, -15)))


# 0-5 shake off: the head and body whip one way and the other, fur on end, ears flapping, settling at the end
SHAKE_K = [0.8, -1.0, 1.0, -0.9, 0.55, 0.0]


def ride_shake(svg, i):
    k = SHAKE_K[i]
    _stand(svg, org=(88.0 + 2.0 * k, 77.5), ang=3.0 * k, rump=(-22.0 - 2.5 * k, 0.0), chest=(22.0 + 2.5 * k, 0.0),
           head_off=(15.0 + 4.0 * k, -9.0 + 1.5 * abs(k)), head_tilt=24.0 * k, eyes="closed" if i < 5 else "half",
           ears=(10.0 * k, 14.0 * k), tail_rel=((-14, -5 - 3 * abs(k)), (-26, -9 - 5 * k), (-35, -14 + 4 * k)),
           tailw=7.0 if i < 5 else 6.0, widths=(27.0 + 2 * abs(k), 25.0, 26.0 + 2 * abs(k)))


# ---------- the hole: peer, duck in head first, tail sticking up, head peeking ----------
# For a round hole in a face of the part.  The host hides whatever has gone below the face
# (by depth), so these cells only draw the cat; the ground line (y = 104) is the lowest point
# of the cat in each cell, and the study sinks that line below the face to take the cat in.
PEER_POSES = [
    dict(hip_h=27.0, sh_h=19.0, reach=9.0, head_up=0.45, fore_ang=55.0, tail_up=0.3),               # 0 lean over the edge, head dipping
    dict(hip_h=29.0, sh_h=14.0, reach=15.0, head_up=0.12, fore_ang=70.0, tail_up=0.6, fbend=1),      # 1 peering down, ears forward
    dict(hip_h=29.5, sh_h=13.5, reach=15.0, head_up=0.05, fore_ang=72.0, tail_up=0.9, fbend=1, mouth=True),  # 2 a sniff, tail up
]


def peer(svg, i):
    stretch_cat(svg, **PEER_POSES[i])


# head-first dive: the falling pose of the pounce, turned nose down about the chest; the angle is the turn
DUCK_ANG = [8.0, 26.0, 44.0, 58.0, 66.0]
DUCK_FIT = [(-8.5, 0.0), (-11.8, -4.1), (-16.7, -4.9), (-21.5, -2.4), (-24.8, 0.0)]   # (dx, dy) rig units: x centred, lowest point on the ground line


def duck(svg, i):
    pounce(svg, 7)
    inner = "".join(svg.body)
    dx, dy = DUCK_FIT[i]
    svg.body = [f'<g transform="translate({dx:.2f} {dy:.2f}) rotate({DUCK_ANG[i]:.2f} 121 66)">{inner}</g>']


# the tail alone, rising from the hole: the root sits on the ground line, the tip swishes
TAIL_SWISH = [(-12.0, -4.0), (-4.0, 6.0), (8.0, 10.0), (14.0, 2.0)]


def tail_up(svg, i):
    a, b = TAIL_SWISH[i]
    r = (85.0, 106.0)
    tail(svg, r, [(r[0] + a * 0.10, r[1] - 20.0), (r[0] + a * 0.40, r[1] - 42.0), (r[0] + a * 0.85 + b * 0.4, r[1] - 63.0), (r[0] + a * 1.5 + b, r[1] - 80.0)], w=6.4)


# the head over the rim: two paws on the edge, the neck below the ground line; 0-1 rising, 2-4 a blink
PEEK = [
    dict(eyes="open", ears=(-14.0, -12.0), tilt=-4.0, dy=7.0),
    dict(eyes="open", ears=(4.0, 6.0), tilt=-6.0, dy=2.0),
    dict(eyes="half", ears=(4.0, 6.0), tilt=-6.0, dy=0.0),
    dict(eyes="closed", ears=(2.0, 3.0), tilt=-6.0, dy=0.0),
    dict(eyes="open", ears=(7.0, 2.0), tilt=-9.0, dy=0.0),
]


def peek(svg, i):
    k = PEEK[i]
    cx = 84.0
    body(svg, [(cx - 12, 118), (cx - 6, 104), (cx + 2, 92 + k["dy"])], [30, 26, 22], chest=True, stripes=True)
    head(svg, cx + 6, 72.0 + k["dy"], tilt=k["tilt"], eyes=k["eyes"], ear_l=k["ears"][0], ear_r=k["ears"][1], scale=1.0)
    for px in (cx - 9, cx + 11):
        svg.path(tube([(px - 2, 112), (px, 102)], [9, 8]), svg.grad(LEG_TOP, LEG_BOT), stroke=LEG_LINE, sw=LEG_LW)
        paw(svg, (px + 2.0, 101.0), 5.0)


# ---------- bat, watch, flick: the idle visit to a spinning widget ----------
def haunch_cat(svg, lean=0.0, tail_tip=(22.0, 95.0), tail_mid=0.0, ears=(0.0, 0.0), eyes="open", tilt=-8.0,
               hdx=0.0, hdy=0.0, arm=None, arm_over_head=False, far_paw=0.0, mouth=False):
    """The sit rig, leaning forward by `lean` points; `arm` = (paw point, toe-up degrees) lifts the near forepaw.
    far_paw lifts the far forepaw a little (weight shifts as the cat reaches)."""
    cx = 88
    svg.path(tube([(cx - 8, 99.5), (cx + 2, 100.4), (cx + 11, 100.8)], [9, 7.5, 6.5]), FUR_FAR)
    haunch = ellipse_pts(cx - 7, 87, 18, 15, -0.15, 20)
    svg.path(path_from(haunch), svg.grad(FUR_TOP, FUR_BOT))
    body(svg, [(cx - 7, 88), (cx + 1 + lean * 0.45, 74 - abs(lean) * 0.15), (cx + 7 + lean, 62 - abs(lean) * 0.25)], [28, 25, 24])
    leg(svg, (cx + 11 + lean * 0.5, 70), (cx + 15, 102 - far_paw), 17, 17, 1, 7.2, True)
    sh = (cx + 6 + lean * 0.8, 72)

    def near_arm():
        paw_pt, up = arm
        sh_ = (sh[0], sh[1])
        d = math.hypot(paw_pt[0] - sh_[0], paw_pt[1] - sh_[1])
        l = max(d * 0.56, 11.0)
        knee = two_bone(sh_, paw_pt, l, l, -1)   # elbow behind
        a, k, f = soften([sh_, knee, paw_pt], 0.55)
        leg_path(svg, tube([a, k, f], [9.4, 7.4, 5.6]), svg.grad(LEG_TOP, LEG_BOT), False)
        paw(svg, paw_pt, 4.7, False, 1.0, up)

    if arm is None:
        leg(svg, sh, (cx + 7, 102), 17, 17, 1, 7.8, False)
        paw(svg, (cx + 12, 101.0), 5.4)
    tx, ty = tail_tip
    tail(svg, (cx - 21, 96), [(cx - 22, 100), (cx - 6, 101.4), (cx + 12, 100.6 - tail_mid), (cx + tx, ty)], w=6.2)
    if arm is not None and not arm_over_head:
        near_arm()
    head(svg, cx + 12 + lean + hdx, 46 + hdy + abs(lean) * 0.1, tilt=tilt, eyes=eyes, ear_l=ears[0], ear_r=ears[1], mouth=mouth)
    if arm is not None and arm_over_head:
        near_arm()


def swipe_lines(svg, c, r, a0, a1, n=3):
    """Faint motion arcs around centre c, so a fast swipe reads as one."""
    for k in range(n):
        rr = r + k * 3.2
        p0 = (c[0] + rr * math.cos(math.radians(a0)), c[1] + rr * math.sin(math.radians(a0)))
        p1 = (c[0] + rr * math.cos(math.radians(a1)), c[1] + rr * math.sin(math.radians(a1)))
        svg.body.append(f'<path d="M{p0[0]:.2f},{p0[1]:.2f} A{rr:.2f},{rr:.2f} 0 0 1 {p1[0]:.2f},{p1[1]:.2f}" stroke="#fff6ea" stroke-width="{1.6 - k*0.35:.2f}" fill="none" stroke-linecap="round" opacity="{0.85 - k*0.2:.2f}"/>')


# paw tip (rig units) per bat frame: the shader or a compositor can aim with these
BAT_PAW = [(131.0, 43.0), (137.0, 30.0), (122.0, 62.0), (141.0, 54.0)]


def bat(svg, i):
    """0 up-reach: paw cocked high, 1 up-reach: full stretch and tap, 2 side-swipe: paw wound back,
    3 side-swipe: paw swept forward (motion arcs)."""
    if i == 0:
        haunch_cat(svg, lean=4.0, ears=EARS_FRONT, tilt=-24, hdx=2, hdy=-1, arm=(BAT_PAW[0], 100), far_paw=0.0, arm_over_head=True)
    elif i == 1:
        haunch_cat(svg, lean=8.0, ears=(8.0, 10.0), tilt=-34, hdx=3, hdy=-2, arm=(BAT_PAW[1], 90), far_paw=0.6, arm_over_head=True)
    elif i == 2:
        haunch_cat(svg, lean=5.0, ears=EARS_FRONT, tilt=-14, hdx=1, arm=(BAT_PAW[2], 70), far_paw=0.0, arm_over_head=True)
    else:
        haunch_cat(svg, lean=7.0, ears=(10.0, 12.0), tilt=-8, hdx=3, arm=(BAT_PAW[3], 20), far_paw=0.4, arm_over_head=True)
        swipe_lines(svg, (118.0, 64.0), 17.0, -40, 30)


def watch(svg, i):
    """Sitting up on its haunches watching something spin overhead: the head follows it
    from the upper left, to straight up, to the upper right."""
    tilt, hdx, hdy = [(-30, -2, -1), (-40, 1, -2), (-26, 5, -1)][i]
    haunch_cat(svg, lean=2.0, ears=(8.0, 10.0), tilt=tilt, hdx=hdx, hdy=hdy, tail_tip=(22.0, 95.0 - 1.0 * i))


def flick(svg, i):
    """Satisfied: eyes shut in a smile, the tail whips up, and over."""
    tips = [(25.0, 86.0), (20.0, 70.0), (30.0, 80.0)]
    haunch_cat(svg, lean=0.0, tail_tip=tips[i], tail_mid=[1.5, 3.0, 1.0][i], ears=(0.0, 2.0), eyes="closed", tilt=-6 + 2 * (i == 1), hdy=-0.5 * (i == 1))



# ---------- treat and food bowl: the cat eats, a happy beat, and the look up from the bowl ----------
# eat: standing, head down at something small on the ground in front of the nose, chewing.  NOSE_PT is where
# the nose tip lands in each cell (cell points), so a host can drop the treat or the bowl rim there.
EAT_POSES = [
    dict(hip_h=27.0, sh_h=25.0, reach=8.0, head_up=0.0, fore_ang=40.0, tail_up=0.25, fbend=1, hdy=8.0, hdx=6.5, tilt_add=11.0, eyes="open", ears=(-4.0, -3.0)),            # 0 nose to the food
    dict(hip_h=27.0, sh_h=25.0, reach=8.0, head_up=0.0, fore_ang=40.0, tail_up=0.35, fbend=1, hdy=7.5, hdx=7.0, tilt_add=13.0, eyes="half", mouth=True, ears=(-6.0, -5.0)),  # 1 chew, jaw open
    dict(hip_h=27.0, sh_h=25.0, reach=8.0, head_up=0.0, fore_ang=40.0, tail_up=0.3, fbend=1, hdy=8.5, hdx=6.5, tilt_add=12.0, eyes="closed", ears=(-4.0, -3.0)),             # 2 chew, jaw closed
]


def eat(svg, i):
    stretch_cat(svg, **EAT_POSES[i])


# the head tilts up and ears turn forward: the slow blink of a content cat (sitting, a smile)
def happy(svg, i):
    """0 a half-closed look up at you, 1 eyes shut in a smile with the tail curled round; ears relaxed."""
    if i == 0:
        sit_cat(svg, (21.0, 92.0), ears=(2.0, 3.0), eyes="half", tilt=-12.0, hdy=-0.5)
    else:
        sit_cat(svg, (24.0, 88.0), tail_mid=1.5, ears=(0.0, 1.0), eyes="closed", tilt=-14.0, hdy=-0.8)


# sitting beside the bowl: 0 looking at the bowl (head low), 1 looking up, 2 glancing up toward the pointer
LOOK_POSES = [
    dict(ears=(1.0, 2.0), tilt=12.0, hdx=1.5, hdy=3.5),
    dict(ears=EARS_FRONT, tilt=-6.0, hdx=0.0, hdy=0.0),
    dict(ears=(8.0, 10.0), tilt=-28.0, hdx=-1.0, hdy=-1.5, tail_tip=(23.0, 93.0)),
]


def lookup(svg, i):
    sit_cat(svg, **LOOK_POSES[i])


def look_up(svg, i):
    """Sitting awake, watching Save overhead, with the tail around the paws."""
    sit_cat(svg, eyes="closed" if i == 2 else "open", tilt=-38.0,
            ears=(0.0, 0.0), hdx=-2.0, hdy=-2.0,
            tail_tip=(25.0, 92.0 if i == 3 else 99.0))



# ---------- the treat (a fish-shaped biscuit) and the food bowl ----------
# Both are small objects drawn big in the cell: the treat at 3x (a host draws it at size x 0.4), the bowl at 1x.
BISCUIT_TOP, BISCUIT_BOT, BISCUIT_LINE = "#efc271", "#d19a45", "#6e4119"
TREAT_K = 3.0
BOWL_BODY_TOP, BOWL_BODY_BOT, BOWL_IN = "#8cc3d2", "#5e9bb0", "#3f6f81"
KIBBLE = ["#b9753c", "#a2622e", "#c98547"]


def treat_fish(svg, cx, cy, ang, bite=False, k=TREAT_K, L=18.0):
    """A flat fish-shaped biscuit, nose to the right, length L*k, centred at (cx, cy) and turned by ang degrees.
    bite: the tail half is eaten away, with scalloped tooth marks."""
    u = L * k
    P = lambda x, y: f"{x * u:.2f},{y * u:.2f}"
    if not bite:
        d = (f"M{P(0.5, 0.0)} C{P(0.40, -0.17)} {P(0.18, -0.27)} {P(-0.06, -0.22)} C{P(-0.16, -0.20)} {P(-0.24, -0.12)} {P(-0.28, -0.05)} "
             f"L{P(-0.50, -0.25)} Q{P(-0.43, 0.0)} {P(-0.50, 0.25)} L{P(-0.28, 0.05)} C{P(-0.24, 0.12)} {P(-0.16, 0.20)} {P(-0.06, 0.22)} "
             f"C{P(0.18, 0.27)} {P(0.40, 0.17)} {P(0.5, 0.0)} Z")
    else:
        d = (f"M{P(0.5, 0.0)} C{P(0.40, -0.17)} {P(0.18, -0.27)} {P(0.0, -0.23)} "
             f"Q{P(-0.06, -0.14)} {P(0.0, -0.08)} Q{P(-0.08, -0.03)} {P(0.0, 0.03)} Q{P(-0.07, 0.10)} {P(0.0, 0.15)} Q{P(-0.05, 0.19)} {P(0.01, 0.235)} "
             f"C{P(0.18, 0.27)} {P(0.40, 0.17)} {P(0.5, 0.0)} Z")
    inner = []
    gid = svg.grad(BISCUIT_TOP, BISCUIT_BOT)
    inner.append(f'<path d="{d}" fill="{gid}" stroke="{BISCUIT_LINE}" stroke-width="{LW * 1.3:.2f}" stroke-linejoin="round"/>')
    cid = svg.clip(d)
    det = []
    for gx in ((0.12, -0.05, 0.10) if True else ()):
        pass
    for x in (-0.18, -0.06, 0.06, 0.18):  # baked-on scale ticks
        if bite and x < 0.07:
            continue
        det.append(f'<path d="M{P(x, -0.13)} Q{P(x + 0.03, -0.02)} {P(x, 0.09)}" stroke="{BISCUIT_LINE}" stroke-width="{0.7 * k:.2f}" fill="none" stroke-linecap="round" opacity="0.5"/>')
    det.append(f'<path d="M{P(0.30, -0.16)} Q{P(0.38, -0.07)} {P(0.30, 0.0)}" stroke="{BISCUIT_LINE}" stroke-width="{0.7 * k:.2f}" fill="none" stroke-linecap="round" opacity="0.6"/>')
    det.append(f'<path d="M{P(0.0, -0.21)} Q{P(0.2, -0.24)} {P(0.38, -0.12)}" stroke="#fff3cf" stroke-width="{0.9 * k:.2f}" fill="none" stroke-linecap="round" opacity="0.7"/>')
    inner.append(f'<g clip-path="url(#{cid})">' + "".join(det) + "</g>")
    inner.append(f'<circle cx="{0.37 * u:.2f}" cy="{-0.06 * u:.2f}" r="{0.9 * k:.2f}" fill="{BISCUIT_LINE}"/>')
    svg.body.append(f'<g transform="translate({cx:.2f} {cy:.2f}) rotate({ang:.2f})">' + "".join(inner) + "</g>")


def treat(svg, i):
    """0 falling (tipped, with a few speed ticks above), 1 landed (flat on the ground, a soft shadow), 2 half eaten
    (the tail half bitten away, two crumbs).  The centre of the biscuit is (85, 55) in all three."""
    cx, cy = 85.0, 55.0
    if i == 0:
        for dx in (-9.0, 0.0, 9.0):
            svg.body.append(f'<path d="M{cx + dx - 5:.2f},{cy - 30 - abs(dx) * 0.6:.2f} L{cx + dx - 4:.2f},{cy - 17 - abs(dx) * 0.6:.2f}" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round" opacity="0.8"/>')
        treat_fish(svg, cx, cy, -32.0)
    elif i == 1:
        svg.body.append(f'<ellipse cx="{cx:.2f}" cy="{cy + 12:.2f}" rx="31" ry="4.6" fill="#000000" opacity="0.18"/>')
        treat_fish(svg, cx, cy, 4.0)
    else:
        svg.body.append(f'<ellipse cx="{cx:.2f}" cy="{cy + 12:.2f}" rx="22" ry="4.2" fill="#000000" opacity="0.18"/>')
        treat_fish(svg, cx + 8.0, cy, 3.0, bite=True)
        for x, y, r in ((-22.0, 8.0, 2.6), (-12.0, 11.0, 1.9), (-28.0, 11.5, 1.5)):
            svg.body.append(f'<circle cx="{cx + x:.2f}" cy="{cy + y:.2f}" r="{r}" fill="{BISCUIT_BOT}" stroke="{BISCUIT_LINE}" stroke-width="0.8"/>')


def nugget(svg, x, y, r, k, front=True):
    rot = (k * 47) % 180
    col = KIBBLE[k % 3]
    svg.body.append(f'<g transform="translate({x:.2f} {y:.2f}) rotate({rot})"><path d="M{-r:.2f},{-r * 0.2:.2f} Q{-r * 0.6:.2f},{-r * 0.85:.2f} {r * 0.4:.2f},{-r * 0.7:.2f} Q{r:.2f},{-r * 0.3:.2f} {r * 0.85:.2f},{r * 0.4:.2f} '
                     f'Q{r * 0.3:.2f},{r * 0.85:.2f} {-r * 0.5:.2f},{r * 0.65:.2f} Z" fill="{col}" stroke="{BISCUIT_LINE}" stroke-width="0.7" stroke-linejoin="round"/>'
                     f'<circle cx="{r * 0.1:.2f}" cy="{-r * 0.05:.2f}" r="{r * 0.16:.2f}" fill="{BISCUIT_LINE}" opacity="0.55"/></g>')


BOWL_CX, BOWL_RIM_Y, BOWL_RX, BOWL_RY = 85.0, 78.0, 32.0, 7.0


def bowl(svg, i):
    """0 full (kibble heaped over the rim), 1 half, 2 empty (a few crumbs).  Bottom on the ground line, centred on x 85."""
    cx, ry0, rx, ry = BOWL_CX, BOWL_RIM_Y, BOWL_RX, BOWL_RY
    svg.body.append(f'<ellipse cx="{cx:.2f}" cy="103.5" rx="{rx * 0.95:.2f}" ry="3.2" fill="#000000" opacity="0.16"/>')
    body = (f"M{cx - rx:.2f},{ry0:.2f} C{cx - rx + 1:.2f},{ry0 + 14:.2f} {cx - rx * 0.66:.2f},{ry0 + 24:.2f} {cx - rx * 0.55:.2f},{ry0 + 25.0:.2f} "
            f"L{cx + rx * 0.55:.2f},{ry0 + 25.0:.2f} C{cx + rx * 0.66:.2f},{ry0 + 24:.2f} {cx + rx - 1:.2f},{ry0 + 14:.2f} {cx + rx:.2f},{ry0:.2f} Z")
    svg.path(body, svg.grad(BOWL_BODY_TOP, BOWL_BODY_BOT))
    cid = svg.clip(body)
    svg.body.append(f'<g clip-path="url(#{cid})"><path d="M{cx - rx:.2f},{ry0 + 8:.2f} Q{cx:.2f},{ry0 + 14:.2f} {cx + rx:.2f},{ry0 + 8:.2f} L{cx + rx:.2f},{ry0 + 11:.2f} Q{cx:.2f},{ry0 + 17:.2f} {cx - rx:.2f},{ry0 + 11:.2f} Z" fill="#fff6ea" opacity="0.9"/>'
                    f'<path d="M{cx - rx + 4:.2f},{ry0 + 4:.2f} Q{cx - rx + 6:.2f},{ry0 + 16:.2f} {cx - rx * 0.6:.2f},{ry0 + 22:.2f}" stroke="#ffffff" stroke-width="2" fill="none" opacity="0.35" stroke-linecap="round"/></g>')
    # a small fish on the band
    svg.body.append(f'<path d="M{cx - 5:.2f},{ry0 + 13.2:.2f} q4,-3.2 9,0 q-4,3.2 -9,0 Z M{cx + 4:.2f},{ry0 + 13.2:.2f} l3.4,-2.4 v4.8 Z" fill="{BOWL_BODY_BOT}" opacity="0.9"/>')
    # rim and the dark inside
    svg.body.append(f'<ellipse cx="{cx:.2f}" cy="{ry0:.2f}" rx="{rx:.2f}" ry="{ry:.2f}" fill="{BOWL_BODY_TOP}" stroke="{LINE}" stroke-width="{LW}"/>')
    ic = svg.uid("c")
    svg.defs.append(f'<clipPath id="{ic}"><ellipse cx="{cx:.2f}" cy="{ry0 + 0.4:.2f}" rx="{rx - 3.2:.2f}" ry="{ry - 2.0:.2f}"/></clipPath>')
    svg.body.append(f'<ellipse cx="{cx:.2f}" cy="{ry0 + 0.4:.2f}" rx="{rx - 3.2:.2f}" ry="{ry - 2.0:.2f}" fill="{BOWL_IN}"/>')
    pos = [(-20, 1.0), (-12, 0.0), (-3, 1.4), (6, 0.2), (15, 1.2), (22, 0.0), (-16, 2.6), (-7, 3.0), (3, 3.2), (12, 2.8), (19, 2.2)]
    if i == 0:  # heap
        layers = [[(-22 + 5.0 * n, 2.0 - 0.4 * abs(n - 4)) for n in range(9)],
                  [(-17 + 5.4 * n, -2.6 - 0.5 * abs(n - 3)) for n in range(7)],
                  [(-11 + 5.6 * n, -6.6 - 0.4 * abs(n - 2)) for n in range(5)],
                  [(-5 + 5.4 * n, -10.2 - 0.4 * abs(n - 1)) for n in range(3)],
                  [(-1.0, -13.4), (4.0, -13.0)]]
        k = 0
        for li, row in enumerate(layers):
            for (dx, dy) in row:
                nugget(svg, cx + dx + ((k * 7) % 3 - 1) * 0.6, ry0 + dy + 1.5, 3.2, k)
                k += 1
        # the front lip of the rim over the lowest kibble
        svg.body.append(f'<path d="M{cx - rx:.2f},{ry0:.2f} A{rx:.2f},{ry:.2f} 0 0 0 {cx + rx:.2f},{ry0:.2f}" fill="none" stroke="{LINE}" stroke-width="{LW}"/>')
        svg.body.append(f'<path d="M{cx - rx + 2:.2f},{ry0 + 1.8:.2f} A{rx - 2:.2f},{ry - 1:.2f} 0 0 0 {cx + rx - 2:.2f},{ry0 + 1.8:.2f}" fill="none" stroke="{BOWL_BODY_TOP}" stroke-width="3.2"/>')
    elif i == 1:  # half: kibble settles into the back and sides, front floor still empty
        g = svg.uid("g")
        svg.body.append(f'<g clip-path="url(#{ic})">')
        k = 3
        for (dx, dy) in pos:
            nugget(svg, cx + dx, ry0 + dy - 2.0, 3.0, k)
        for (dx, dy) in ((-9, -1.4), (0, -1.0), (9, -1.6)):
            nugget(svg, cx + dx, ry0 + dy - 2.2, 3.0, k + 5)
            k += 1
        svg.body.append("</g>")
        svg.body[-1:]  # (markup is appended below as a flat group)
    else:  # empty: a few crumbs
        pass
    if i != 0:
        svg.body.append(f'<path d="M{cx - rx:.2f},{ry0:.2f} A{rx:.2f},{ry:.2f} 0 0 0 {cx + rx:.2f},{ry0:.2f}" fill="none" stroke="{LINE}" stroke-width="{LW}"/>')
    if i == 2:
        for k, (dx, dy) in enumerate(((-9, 2.4), (4, 3.0), (13, 1.6))):
            svg.body.append(f'<circle cx="{cx + dx:.2f}" cy="{ry0 + dy:.2f}" r="1.4" fill="{KIBBLE[k % 3]}" stroke="{BISCUIT_LINE}" stroke-width="0.5"/>')


# ---------- the cat tree: nook (head and paws in a doorway), tbat (bat a hanging toy), toy ----------
def nook(svg, i):
    """Curled up inside the condo, seen through its round doorway: the chin on crossed forepaws, ears up.
    0 eyes open, 1 half shut, 2 shut.  The host clips the cell to a circle; the cell centre (85, 70) is the doorway centre."""
    eyes = ["open", "half", "closed"][i]
    cx = 84.0
    rump = ellipse_pts(cx - 4, 112, 38, 22, 0.0, 24)
    svg.path(path_from(rump), svg.grad(FUR_TOP, FUR_BOT))
    c = svg.clip(path_from(rump))
    svg.group([f'<path d="M{x},{80} Q{x+4},{96} {x-2},{112}" stroke="{STRIPE}" stroke-width="3" fill="none" stroke-linecap="round"/>' for x in (cx - 24, cx - 12, cx + 12, cx + 24)], f'clip-path="url(#{c})"')
    svg.path(path_from(rump), "none")
    head(svg, cx + 4.0, 66.0 - (1.0 if i == 1 else 0.0), tilt=-4.0 + 3.0 * (i == 2), eyes=eyes, ear_l=2.0, ear_r=4.0, scale=1.0)
    for px, py, d in ((cx - 4.0, 95.0, 1.0), (cx + 14.0, 97.0, 1.0)):
        svg.path(tube([(px - 9, py + 8), (px, py)], [9, 8]), svg.grad(LEG_TOP, LEG_BOT), stroke=LEG_LINE, sw=LEG_LW)
        paw(svg, (px + 4.0, py - 1.0), 5.2)


# front-down crouch at the rim, the near forepaw swatting at a toy: 0 ready (paw cocked back), 1 swat (paw through,
# motion arcs), 2 follow-through, 3 ready again (tail up).  Paw tips (rig units) in TBAT_PAW.
TBAT = [
    dict(hip_h=29.0, sh_h=16.0, reach=10.0, head_up=0.45, fore_ang=60.0, fbend=1, near_toe=(-3.0, -8.0, 20.0), tail_up=0.5, ears=(6.0, 8.0)),
    dict(hip_h=30.0, sh_h=15.0, reach=14.0, head_up=0.4, fore_ang=70.0, fbend=1, near_toe=(8.0, -4.0, 40.0), tail_up=0.9, ears=(8.0, 10.0)),
    dict(hip_h=30.0, sh_h=14.5, reach=14.0, head_up=0.35, fore_ang=70.0, fbend=1, near_toe=(8.5, 1.5, 55.0), tail_up=1.0, ears=(8.0, 10.0), mouth=True),
    dict(hip_h=29.0, sh_h=17.0, reach=8.0, head_up=0.55, fore_ang=55.0, fbend=1, near_toe=(-1.0, -3.0, 10.0), tail_up=0.3, ears=(6.0, 7.0)),
]


def tbat(svg, i):
    stretch_cat(svg, **TBAT[i])
    if i == 1:
        swipe_lines(svg, (146.0, 95.0), 9.0, -60, 30, n=2)


def toy(svg, i):
    """A felt mouse dangling by its tail from a dark string, head down.  The hook is the cell point (85, 8) and the
    string goes straight down 32 points to the tail; the mouse (about the size of the cat's head across) hangs below.
    0 hanging, 1 swung (the body kicked out to the side).  The shader turns the whole cell about the hook."""
    hx, hy = 85.0, 8.0
    ax, ay = hx, hy + 32.0                         # where the string meets the tail
    svg.body.append(f'<path d="M{hx},{hy} L{ax},{ay}" stroke="#2a1d14" stroke-width="2.4" stroke-linecap="round" fill="none"/>')
    svg.body.append(f'<circle cx="{hx}" cy="{hy}" r="3.2" fill="#8a8f98" stroke="{LINE}" stroke-width="1.0"/>')
    ang = 7.0 if i == 0 else 30.0
    parts = []
    parts.append(f'<path d="M{ax},{ay} Q{ax-7},{ay+9} {ax-2},{ay+16}" stroke="#e08c96" stroke-width="2.6" fill="none" stroke-linecap="round"/>')
    parts.append(f'<circle cx="{ax}" cy="{ay}" r="1.8" fill="#2a1d14"/>')
    # body (an oval hanging nose down), then the ears behind the head, the head, the nose, and eyes
    parts.append(f'<ellipse cx="{ax}" cy="{ay+22}" rx="10.5" ry="15" fill="#b9bcc4" stroke="{LINE}" stroke-width="1.1"/>')
    parts.append(f'<ellipse cx="{ax+1.5}" cy="{ay+24}" rx="6" ry="10" fill="#e4e5ea"/>')
    for ex in (-8.5, 8.5):
        parts.append(f'<circle cx="{ax+ex}" cy="{ay+30}" r="5.6" fill="#b9bcc4" stroke="{LINE}" stroke-width="1.0"/>')
        parts.append(f'<circle cx="{ax+ex}" cy="{ay+30}" r="3.2" fill="#e9a9ae"/>')
    parts.append(f'<ellipse cx="{ax}" cy="{ay+34}" rx="8.2" ry="7.4" fill="#b9bcc4" stroke="{LINE}" stroke-width="1.1"/>')
    parts.append(f'<ellipse cx="{ax}" cy="{ay+39.5}" rx="3.0" ry="2.4" fill="#e07b84" stroke="{LINE}" stroke-width="0.7"/>')
    for ex in (-3.6, 3.6):
        parts.append(f'<circle cx="{ax+ex}" cy="{ay+33}" r="1.5" fill="{PUPIL}"/>')
    for sgn in (-1, 1):
        for dy in (0.0, 2.2):
            parts.append(f'<path d="M{ax+sgn*3.5},{ay+38.5+dy} l{sgn*7},{dy*0.5-0.5}" stroke="{LINE}" stroke-width="0.6" opacity="0.8" stroke-linecap="round"/>')
    svg.body.append(f'<g transform="rotate({ang} {ax} {ay})">' + "".join(parts) + "</g>")


# ---------- frame registry (order and counts come from art/atlas-layout.json) ----------
def gait_draw(name):
    g = GAITS[name]
    return lambda s, i: draw_gait(s, g, i / g.N)


# ---------- side walk: the walk cycle on a vertical edge ----------
# The same computed gait as the walk, drawn on a wall: the rig is turned a quarter turn clockwise so the
# sole line is the vertical edge at SIDE_EDGE_X, the back faces right (away from the edge), the head is down.
# Mirror uv.x for an edge on the cat's other side and uv.y for head-up.  Each planted paw is on the
# edge line and its toes are drawn over it, so the paws grip the border; the tail trails up and out.
SIDE_EDGE_X, SIDE_CY = 50.0, 29.0


def side_walk(svg, i):
    g = GAITS["walk"]
    svg.place = (SIDE_EDGE_X, SIDE_CY, 90.0)
    draw_gait(svg, g, i / g.N, kind="side")


def yarn(svg, i):
    radius = 13 - (i // 4)*2
    angle = (i % 4)*90
    svg.body.append(f'<g transform="rotate({angle} 85 55)">')
    svg.body.append(f'<circle cx="85" cy="55" r="{radius}" fill="#b060bc" stroke="#543653" stroke-width="1.5"/>')
    for offset in (-6, 0, 6):
        svg.path(f'M {85-radius+2} {55+offset} Q 85 {43+offset} {85+radius-2} {55+offset}', 'none', '#ecd0ed', 1.4)
    svg.body.append('</g>')

def thread(svg, i):
    svg.path('M 65 55 Q 75 49 85 55 T 105 55', 'none', '#b060bc', 1.5)


DRAW = {
    "yarn": yarn, "thread": thread,
    "walk": gait_draw("walk"), "run": gait_draw("run"), "stalk": gait_draw("stalk"),
    "side": side_walk, "corner": corner, "pounce": pounce, "pounce_push": lambda svg, i: pounce(svg, 12),
    "ride_notice": ride_notice, "ride_hop": ride_hop, "ride_dangle": ride_dangle, "ride_release": ride_release, "ride_twist": ride_twist,
    "ride_land": ride_land, "ride_shake": ride_shake, "peer": peer, "duck": duck, "tail_up": tail_up, "peek": peek, "bat": bat, "watch": watch, "flick": flick, "eat": eat, "happy": happy, "lookup": lookup, "treat": treat, "bowl": bowl, "sit": sit, "loaf": loaf, "groom": groom, "stretch": stretch, "nap": nap,
    "look_up": look_up, "nook": nook, "tbat": tbat, "toy": toy, "persian_head": persian_head,
}
# scale and the rig x that is centred in the cell, per animation
SIZE = {"yarn": (1.0, 85.0), "thread": (1.0, 85.0),"corner": (1.0, 85.0), "side": (GAITS["walk"].scale, GAITS["walk"].pivot), "walk": (GAITS["walk"].scale, GAITS["walk"].pivot), "run": (GAITS["run"].scale, GAITS["run"].pivot),
        "stalk": (GAITS["stalk"].scale, GAITS["stalk"].pivot),
        "pounce": (1.12, 82.0), "pounce_push": (1.12, 82.0),
        **{k: (1.0, 85.0) for k in ("ride_notice", "ride_hop", "ride_dangle", "ride_release", "ride_twist", "ride_land", "ride_shake")}, "sit": (1.2, 88.0), "loaf": (1.2, 90.0), "groom": (1.2, 90.0),
        "stretch": (1.15, 92.0), "nap": (1.25, 90.0),
        "peer": (1.15, 92.0), "duck": (0.82, 85.0), "tail_up": (1.2, 85.0), "peek": (1.2, 85.0),
        "bat": (1.2, 88.0), "watch": (1.2, 88.0), "flick": (1.2, 88.0),
        "eat": (1.15, 92.0), "happy": (1.2, 88.0), "lookup": (1.2, 88.0), "treat": (1.0, 85.0), "bowl": (1.0, 85.0),
        "look_up": (1.2, 88.0), "nook": (1.0, 85.0), "tbat": (1.15, 92.0), "toy": (1.0, 85.0), "persian_head": (PERSIAN_K, 85.0)}


def frame_list():
    out = []
    for a in LAYOUT["animations"]:
        assert a["first"] == len(out), (a["name"], a["first"], len(out))
        for i in range(a["frames"]):
            out.append((a["name"], i))
    return out


# ---------- where the heads are ----------
def head_anchors(fold=False):
    """Per cell (cell px x, cell px y, degrees clockwise, scale relative to the drawn rig, eye state) of the
    head, or None: composed from the transforms of the drawing itself, so it follows every pose."""
    import re
    import xml.etree.ElementTree as ET

    def mul(m, n):
        a, b, c, d, e, f = m
        g, h, i, j, k, l = n
        return (a*g + c*h, b*g + d*h, a*i + c*j, b*i + d*j, a*k + c*l + e, b*k + d*l + f)

    def parse(text):
        m = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)
        for kind, args in re.findall(r"(\w+)\(([^)]*)\)", text):
            v = [float(x) for x in args.replace(",", " ").split()]
            if kind == "translate":
                m = mul(m, (1, 0, 0, 1, v[0], v[1] if len(v) > 1 else 0))
            elif kind == "scale":
                m = mul(m, (v[0], 0, 0, v[1] if len(v) > 1 else v[0], 0, 0))
            elif kind == "rotate":
                c, s_ = math.cos(math.radians(v[0])), math.sin(math.radians(v[0]))
                t = (c, s_, -s_, c, 0, 0)
                if len(v) == 3:
                    t = mul(mul((1, 0, 0, 1, v[1], v[2]), t), (1, 0, 0, 1, -v[1], -v[2]))
                m = mul(m, t)
            else:
                raise ValueError(kind)
        return m

    def find(el, m):
        m = mul(m, parse(el.get("transform", "")))
        if el.get("data-head"):
            return m, [float(x) for x in el.get("data-head").split()]
        for child in el:
            got = find(child, m)
            if got:
                return got

    out = []
    for name, i in frame_list():
        if name == "persian_head":
            out.append(None)
            continue
        svg = Svg()
        DRAW[name](svg, i)
        got = find(ET.fromstring(svg.text(*SIZE[name])), (S, 0, 0, S, 0, 0))
        if not got:
            out.append(None)
            continue
        m, (cx, cy, k, eyes) = got
        if fold:
            x = m[0] * cx + m[2] * cy + m[4]
            y = m[1] * cx + m[3] * cy + m[5]
            ang = math.degrees(math.atan2(m[1], m[0]))
            if m[0] * m[3] - m[1] * m[2] < 0:
                ang += 180
            out.append((x, y, ang, math.hypot(m[0], m[1]) * k, int(eyes)))
            continue
        # the skull centre sits a little forward of the house head's
        x = m[0] * (cx + 1.5 * k) + m[2] * (cy + 0.5 * k) + m[4]
        y = m[1] * (cx + 1.5 * k) + m[3] * (cy + 0.5 * k) + m[5]
        ang = math.degrees(math.atan2(m[1], m[0]))
        if m[0] * m[3] - m[1] * m[2] < 0:   # rolled onto its back
            ang += 180
        size = math.hypot(m[0], m[1]) * k / (S * PERSIAN_K)
        y = min(y, GROUND * S - 42 * size)   # a curled or lowered head keeps its ruff above the floor
        out.append((x, y, ang, size, int(eyes)))
    return out


# ---------- checks ----------
def check_gait(name, report=True):
    """Planted-paw drift (world space) and the other numbers the review asks for."""
    g = GAITS[name]
    lay = ANIM[name]
    assert abs(g.stride - g.speed * g.N / (g.fps * g.scale)) < 1e-9
    world_speed = g.speed * 0.66           # pt/s at the default size
    cell_stride = g.stride * g.scale       # cell points travelled per cycle (size 1)
    worst = 0.0
    rows = []
    names = ["near_hind", "near_fore", "far_hind", "far_fore"]
    for key in names:
        stance = {}
        for i in range(g.N):
            t = i / g.N
            lg = gait_pose(g, t)["legs"][key]
            if lg["planted"]:
                u = (t - g.offs[names.index(key)]) % 1.0      # cycle fraction since this stance began
                wx = lg["toe"][0] + g.stride * u                # the body has moved stride * u in the world
                stance.setdefault(round((t - u) % 1.0, 6), []).append((i, wx))
        for st, lst in stance.items():
            xs = [w for _, w in lst]
            drift = (max(xs) - min(xs)) * g.scale * 0.66        # world points at the default size
            worst = max(worst, drift)
            rows.append((key, [i for i, _ in lst], drift))
    down = [sum(1 for k in ("near_hind", "near_fore", "far_hind", "far_fore") if gait_pose(g, i / g.N)["legs"][k]["planted"]) for i in range(g.N)]
    peak = 0.0
    for i in range(g.N * 8):
        P = gait_pose(g, i / (g.N * 8))
        for lg in P["legs"].values():
            peak = max(peak, FOOT_Y - lg["toe"][1])
    if report:
        print(f"[{name}] frames {g.N} at {g.fps} fps, cycle {g.T:.4f} s, stride {g.stride:.2f} rig units = {cell_stride:.2f} cell pt "
              f"({cell_stride * 0.66:.2f} world pt at size 0.66)")
        print(f"[{name}] ground speed {cell_stride / g.T * 0.66:.3f} pt/s at size 0.66 (cell {cell_stride / g.T:.3f} pt/s at size 1); "
              f"shader walk speed target {world_speed:.3f}")
        print(f"[{name}] feet down per frame {down}; peak paw lift {peak:.2f} rig units; max planted-paw drift {worst:.4f} world pt")
    return dict(worst=worst, down=down, peak=peak, rows=rows)


def checks():
    for n in ("walk", "run", "stalk"):
        r = check_gait(n)
        g = GAITS[n]
        assert r["worst"] < 0.05, (n, r["worst"])
        if n == "walk":
            assert min(r["down"]) >= 2, r["down"]
            assert abs(g.speed * 0.66 - 42.0) < 0.05, "walk must match the shader's 42 pt/s at the default size"
    # Appending look_up needs 25 rows (4125 px); keep the existing cells in place.
    # The atlas now uses the 8192 px texture tier.
    # layout bookkeeping
    assert LAYOUT["columns"] * LAYOUT["cell_px"][0] <= 8192 and (len(frame_list()) + LAYOUT["columns"] - 1) // LAYOUT["columns"] * LAYOUT["cell_px"][1] <= 8192


def render_frame(fd, n, name, i):
    """Draw one cell to FD/NN-name-II.svg and .png (with the light halo); returns the png path."""
    cw, ch = LAYOUT["cell_px"]
    sp = os.path.join(fd, f"{n:02d}-{name}-{i:02d}.svg")
    s = Svg()
    DRAW[name](s, i)
    scale, pivot = SIZE[name]
    open(sp, "w").write(s.text(scale, pivot))
    pp = sp[:-4] + ".png"
    subprocess.run(["magick", "-background", "none", sp, pp], check=True)
    subprocess.run(["magick", pp, "(", "+clone", "-alpha", "extract", "-morphology", "Dilate", "Disk:1.3", "-blur", "0x0.5",
                    "-background", "#fff3e2", "-alpha", "shape", "-channel", "A", "-evaluate", "multiply", "0.55", "+channel", ")",
                    "+swap", "-compose", "over", "-composite", pp], check=True)
    bb = subprocess.run(["magick", pp, "-alpha", "extract", "-threshold", "2%", "-trim", "-format", "%w %h %X %Y", "info:"],
                        capture_output=True, text=True, check=True).stdout.split()
    bw, bh, bx, by = int(bb[0]), int(bb[1]), int(bb[2].lstrip("+")), int(bb[3].lstrip("+"))
    if bx < 1 or by < 1 or bx + bw > cw - 1 or by + bh > ch - 1:
        print(f"WARNING: frame {n} {name}-{i} touches the cell edge (bbox {bw}x{bh}+{bx}+{by})")
    return pp


def append(out, atlas, first_new):
    """Keep ATLAS (the shipped atlas) untouched and add the cells from FIRST_NEW on: draws only those cells, extends the
    sheet to the layout's height and pastes them in, so every existing cell stays pixel-identical.  Writes OUT/cat-atlas.png."""
    checks()
    fd = os.path.join(out, "frames")
    os.makedirs(fd, exist_ok=True)
    cw, ch = LAYOUT["cell_px"]
    cols = LAYOUT["columns"]
    frames = frame_list()
    rows = (len(frames) + cols - 1) // cols
    args = ["magick", atlas, "-background", "none", "-gravity", "NorthWest", "-extent", f"{cw * cols}x{ch * rows}"]
    for n, (name, i) in enumerate(frames):
        if n >= first_new:
            args += [render_frame(fd, n, name, i), "-geometry", f"+{(n % cols) * cw}+{(n // cols) * ch}", "-composite"]
    args += ["-depth", "8", "-define", "png:color-type=6", "-define", "png:compression-level=9", os.path.join(out, "cat-atlas.png")]
    subprocess.run(args, check=True)
    print(len(frames), "cells,", rows, "rows,", cw * cols, "x", ch * rows, "px; cells from", first_new, "drawn")


def main(out, only=None):
    """only: a set of animation names to redraw; the other frames are reused from OUTDIR/frames if present."""
    checks()
    fd = os.path.join(out, "frames")
    os.makedirs(fd, exist_ok=True)
    cw, ch = LAYOUT["cell_px"]
    cols = LAYOUT["columns"]
    S_ = LAYOUT["scale"]
    assert int(W * S_) == cw and int(H * S_) == ch
    frames = frame_list()
    pngs = []
    for n, (name, i) in enumerate(frames):
        sp = os.path.join(fd, f"{n:02d}-{name}-{i:02d}.svg")
        if only and name not in only and os.path.exists(sp[:-4] + ".png"):
            pngs.append(sp[:-4] + ".png")
            continue
        s = Svg()
        DRAW[name](s, i)
        scale, pivot = SIZE[name]
        open(sp, "w").write(s.text(scale, pivot))
        pp = sp[:-4] + ".png"
        subprocess.run(["magick", "-background", "none", sp, pp], check=True)
        if name != "z":
            subprocess.run(["magick", pp, "(", "+clone", "-alpha", "extract", "-morphology", "Dilate", "Disk:1.3", "-blur", "0x0.5",
                            "-background", "#fff3e2", "-alpha", "shape", "-channel", "A", "-evaluate", "multiply", "0.55", "+channel", ")",
                            "+swap", "-compose", "over", "-composite", pp], check=True)
        # nothing may touch the cell edge
        bb = subprocess.run(["magick", pp, "-alpha", "extract", "-threshold", "2%", "-trim", "-format", "%w %h %X %Y", "info:"],
                            capture_output=True, text=True, check=True).stdout.split()
        bw, bh, bx, by = int(bw_ := bb[0]), int(bb[1]), int(bb[2].lstrip("+")), int(bb[3].lstrip("+"))
        if bx < 1 or by < 1 or bx + bw > cw - 1 or by + bh > ch - 1:
            print(f"WARNING: frame {n} {name}-{i} touches the cell edge (bbox {bw}x{bh}+{bx}+{by})")
        pngs.append(pp)
    rows = (len(pngs) + cols - 1) // cols
    args = ["magick", "-size", f"{cw * cols}x{ch * rows}", "xc:none"]
    for n, pp in enumerate(pngs):
        args += [pp, "-geometry", f"+{(n % cols) * cw}+{(n // cols) * ch}", "-composite"]
    args += ["-depth", "8", "-define", "png:color-type=6", "-define", "png:compression-level=9", os.path.join(out, "cat-atlas.png")]
    subprocess.run(args, check=True)
    print(len(pngs), "frames,", rows, "rows,", cw * cols, "x", ch * rows, "px")


if __name__ == "__main__":
    if len(sys.argv) > 4 and sys.argv[2] == "--append":
        append(sys.argv[1], sys.argv[3], int(sys.argv[4]))
        from coat_mask import render
        render(sys.modules[__name__], sys.argv[1])
        sys.exit(0)
    if len(sys.argv) > 2 and sys.argv[2] == "--mask-only":
        from coat_mask import render
        render(sys.modules[__name__], sys.argv[1])
        sys.exit(0)
    main(sys.argv[1] if len(sys.argv) > 1 else "out", set(sys.argv[2].split(",")) if len(sys.argv) > 2 else None)

    from coat_mask import render
    render(sys.modules[__name__], sys.argv[1] if len(sys.argv) > 1 else "out")
