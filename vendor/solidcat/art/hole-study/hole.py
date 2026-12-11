"""Find a hole in a read-only depth texture, and use that depth for occlusion.  numpy only.

Input is ONLY the depth texture: 8 bit, 0 = no model, else view distance normalised to the model's
nearest..farthest range (no absolute scale), 1 texel = `tex` points (4).  Nothing about the hole is given.

find_hole(D, tex):
  1. fit the dominant plane (the top face) to all model texels: RANSAC, then least squares on the inliers;
     the inlier tolerance comes from the residual spread of the inliers, so coarser quantisation widens it.
  2. a hole is a connected group of model texels that are DEEPER than that plane (residual > tol) and are
     enclosed by plane inliers on every side (side faces touch the background, so they are not enclosed).
  3. the vertical rate cv (levels per point of screen height on a vertical surface, which is the cat's own
     billboard rate) is the median over the hole's columns of the slope of depth against screen y inside the hole:
     the hole's wall is vertical.  Without any absolute scale, this is what lets the cat convert 'a few points
     below the surface' into depth levels.
"""
import numpy as np, subprocess, math


def load(path):
    w, h = map(int, subprocess.run(["magick", "identify", "-format", "%w %h", path], capture_output=True, text=True).stdout.split())
    raw = subprocess.run(["magick", path, "-depth", "8", "gray:-"], capture_output=True).stdout
    return np.frombuffer(raw, np.uint8).reshape(h, w).astype(float)


def fit_plane(D, seed=1):
    v, u = np.nonzero(D > 0)
    z = D[v, u]
    P = np.c_[u, v, np.ones(len(u))].astype(float)
    rng = np.random.default_rng(seed)
    best, bn = None, 0
    for _ in range(400):
        i = rng.choice(len(u), 3, replace=False)
        try:
            co = np.linalg.solve(P[i], z[i])
        except np.linalg.LinAlgError:
            continue
        n = int((np.abs(P @ co - z) < 3.0).sum())
        if n > bn:
            best, bn = co, n
    m = np.abs(P @ best - z) < 3.0
    for _ in range(3):
        co = np.linalg.lstsq(P[m], z[m], rcond=None)[0]
        r = P @ co - z
        mad = np.median(np.abs(r[m] - np.median(r[m])))
        tol = max(1.5, 3.5 * 1.4826 * mad)
        m = np.abs(r) < tol
    return co, tol


def label(mask):
    H, W = mask.shape
    lab = np.zeros((H, W), int); n = 0
    for v0, u0 in zip(*np.nonzero(mask)):
        if lab[v0, u0]:
            continue
        n += 1; lab[v0, u0] = n; st = [(v0, u0)]
        while st:
            v, u = st.pop()
            for dv, du in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                a, b = v + dv, u + du
                if 0 <= a < H and 0 <= b < W and mask[a, b] and not lab[a, b]:
                    lab[a, b] = n; st.append((a, b))
    return lab, n


def find_hole(D, tex=4.0, min_texels=6):
    H, W = D.shape
    co, tol = fit_plane(D)
    vv, uu = np.mgrid[0:H, 0:W]
    plane = co[0] * uu + co[1] * vv + co[2]
    res = D - plane
    model = D > 0
    inl = model & (np.abs(res) <= tol)
    deep = model & (res > tol)
    lab, n = label(deep)
    best = None
    for k in range(1, n + 1):
        comp = lab == k
        if comp.sum() < min_texels:
            continue
        ring = np.zeros_like(comp)
        ring[1:, :] |= comp[:-1, :]; ring[:-1, :] |= comp[1:, :]; ring[:, 1:] |= comp[:, :-1]; ring[:, :-1] |= comp[:, 1:]
        ring &= ~comp
        edge = comp[0].any() or comp[-1].any() or comp[:, 0].any() or comp[:, -1].any()
        if edge or ring.sum() == 0:
            continue
        if (D[ring] == 0).any() or inl[ring].mean() < 0.9:
            continue                         # touches the background or a different surface: not a hole in this face
        if best is None or comp.sum() > best.sum():
            best = comp
    if best is None:
        return None
    comp = best
    vs, us = np.nonzero(comp)
    # vertical rate from the hole's wall
    slopes = []
    for u in np.unique(us):
        col = vs[us == u]
        if len(col) >= 5:
            slopes.append(np.polyfit(col, D[col, u], 1)[0])
    cv = float(np.median(slopes)) / tex if slopes else None
    # outline: the texel edges of the component that face a non-component texel
    segs = []
    for v, u in zip(vs, us):
        for dv, du, p in ((-1, 0, (u, v, u + 1, v)), (1, 0, (u, v + 1, u + 1, v + 1)), (0, -1, (u, v, u, v + 1)), (0, 1, (u + 1, v, u + 1, v + 1))):
            a, b = v + dv, u + du
            if not (0 <= a < H and 0 <= b < W) or not comp[a, b]:
                segs.append(tuple(x * tex for x in p))
    # ellipse fit (algebraic) to the outline's texel corners, for display, and a sanity check
    pts = np.array([(s[0], s[1]) for s in segs] + [(s[2], s[3]) for s in segs])
    x, y = pts[:, 0], pts[:, 1]
    A = np.c_[x * x, x * y, y * y, x, y]
    p = np.linalg.lstsq(A, np.ones(len(x)), rcond=None)[0]
    a, b, c, d, e = p
    cx, cy = np.linalg.solve([[2 * a, b], [b, 2 * c]], [-d, -e])
    g = 1 - (a * cx * cx + b * cx * cy + c * cy * cy + d * cx + e * cy)
    w_, v_ = np.linalg.eigh(np.array([[a, b / 2], [b / 2, c]]) / g)
    axes = 1 / np.sqrt(w_)
    ang = math.degrees(math.atan2(v_[1, 0], v_[0, 0])) % 180
    return dict(tex=tex, comp=comp, plane=tuple(co), tol=tol, inl=inl, cv=cv, segs=segs,
                bbox=(us.min() * tex, vs.min() * tex, (us.max() + 1) * tex, (vs.max() + 1) * tex),
                centroid=((us.mean() + 0.5) * tex, (vs.mean() + 0.5) * tex), texels=int(comp.sum()),
                ellipse=(float(cx), float(cy), float(max(axes)), float(min(axes)), ang))


# ---- queries on the found hole (all in points) ----
def near_rim_y(h, x):
    t = h["tex"]; u = int(x // t)
    vs = np.nonzero(h["comp"][:, u])[0]
    return (vs.max() + 1) * t


def left_rim_x(h, y):
    t = h["tex"]; v = int(y // t)
    us = np.nonzero(h["comp"][v])[0]
    return us.min() * t


def row_clear(h, y, x0, x1):
    """True if every texel along the row from x0 to x1 is on the top plane (walkable)."""
    t = h["tex"]; v = int(y // t)
    return bool(h["inl"][v, int(x0 // t):int(x1 // t) + 1].all())


# ---- occlusion: scene depth at any point, from the texture alone ----
class Scene:
    def __init__(self, D, h):
        self.D, self.h, self.t = D, h, h["tex"]
        co = h["plane"]
        self.co = co
        self.gy = co[1] / self.t                 # plane depth levels per point of screen y (negative: lower is nearer)
        self.cv = h["cv"]
        self.valid = (D > 0).astype(float)
        self.inl = h["inl"].astype(float)
        self.comp = h["comp"].astype(float)
        self.Dc = D * self.comp

    def _bil(self, A, x, y):
        t = self.t; H, W = A.shape
        u = np.clip(x / t - 0.5, 0, W - 1.001); v = np.clip(y / t - 0.5, 0, H - 1.001)
        u0 = u.astype(int); v0 = v.astype(int); fu = u - u0; fv = v - v0
        return (A[v0, u0] * (1 - fu) * (1 - fv) + A[v0, u0 + 1] * fu * (1 - fv) + A[v0 + 1, u0] * (1 - fu) * fv + A[v0 + 1, u0 + 1] * fu * fv)

    def plane_at(self, x, y):
        t = self.t
        return self.co[0] * (x / t - 0.5) + self.co[1] * (y / t - 0.5) + self.co[2]

    def depth(self, x, y):
        """Scene depth in levels (inf where there is no model)."""
        V = self._bil(self.valid, x, y)
        Hm = self._bil(self.comp, x, y)
        Ih = self._bil(self.inl, x, y)
        wall = self._bil(self.Dc, x, y) / np.maximum(Hm, 1e-6)
        raw = self._bil(self.D, x, y)
        out = np.where(Ih > 0.5, self.plane_at(x, y), raw)
        out = np.where(Hm > 0.5, wall, out)
        return np.where(V < 0.5, np.inf, out)

    def visible(self, x, y, px, py, bias_pts=4.0, soft_pts=1.0):
        """x, y: screen points of cat pixels; (px, py): the point on the top plane the cat is standing/falling
        through. The cat is a vertical billboard: its depth is the plane's depth at (px, py) plus cv per point
        of screen y (below py = under the surface)."""
        dcat = self.plane_at(px, py) + self.cv * (y - py)
        rate = self.cv - self.gy                  # levels per point of vertical offset between cat and surface
        diff = (self.depth(x, y) - dcat) / rate + bias_pts
        return np.clip(diff / soft_pts + 0.5, 0, 1), dcat
