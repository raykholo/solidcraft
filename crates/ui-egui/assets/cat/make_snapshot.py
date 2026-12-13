#!/usr/bin/env python3
"""Hand-build a view_gizmo `snapshot()` JSON (crates/ui-egui/src/view_gizmo.rs:297) from export-snapshot output.
Edges (e/en/ef) are crease lines worked out from the snapshot's own triangles: a mesh edge between two triangles of
different B-rep faces whose normals differ by more than 20 degrees, chained into polylines per face pair (snapshot()
skips seam and smooth edges the same way). Quantisation, key names, and u16/i16 ranges match view_gizmo.rs snapshot()."""
import math, collections
import json
d = json.load(open("meshes/exchange.json")); b = d["bodies"][0]
P = b["positions"]
lo = [min(p[i] for p in P) for i in range(3)]; hi = [max(p[i] for p in P) for i in range(3)]
centre = [(l + h) / 2 for l, h in zip(lo, hi)]; half = max(h - l for l, h in zip(lo, hi)) / 2
U = 10000.0
q = lambda p: [int(max(-U, min(U, round((p[i] - centre[i]) / half * U)))) for i in range(3)]
idx, v, t, f = {}, [], [], []
for fc in b["faces"]:
    for tri in fc["triangles"]:
        for vi in tri:
            k = tuple(q(P[vi]))
            if k not in idx: idx[k] = len(idx); v += k
            t.append(idx[k])
        f.append(fc["index"])
letters = {"F13", "F15", "F17", "F19", "F21", "F23"}
cols = []
for fc in b["faces"]:
    pre = fc["name"].split(":")[0]
    if pre in letters: cols.append([fc["index"], 179, 38, 30])
    elif pre == "F11": cols.append([fc["index"], 75, 58, 48])
    elif pre == "F4": cols.append([fc["index"], 185, 138, 78])

def pt(i): return [x / U for x in v[3*i:3*i+3]]
def nrm(a, b, c):
    u = [b[i]-a[i] for i in range(3)]; w = [c[i]-a[i] for i in range(3)]
    n = [u[1]*w[2]-u[2]*w[1], u[2]*w[0]-u[0]*w[2], u[0]*w[1]-u[1]*w[0]]
    l = math.sqrt(sum(x*x for x in n)); return [x/l for x in n] if l > 0 else None
letter_faces = {fc['index'] for fc in b['faces'] if fc['name'].split(':')[0] in letters}
adj = collections.defaultdict(list)
for k in range(len(f)):
    a, b, c = t[3*k:3*k+3]
    for x, y in ((a, b), (b, c), (c, a)): adj[(min(x, y), max(x, y))].append(k)
pairs = collections.defaultdict(list)
for (x, y), ks in adj.items():
    if len(ks) != 2 or f[ks[0]] == f[ks[1]]: continue
    n1 = nrm(*[pt(i) for i in t[3*ks[0]:3*ks[0]+3]]); n2 = nrm(*[pt(i) for i in t[3*ks[1]:3*ks[1]+3]])
    if not n1 or not n2 or sum(p*q for p, q in zip(n1, n2)) > math.cos(math.radians(20)): continue
    # Engraved letters get no outline: at navigator size the lines would bury the red letters.
    if f[ks[0]] in letter_faces or f[ks[1]] in letter_faces: continue
    pairs[tuple(sorted((f[ks[0]], f[ks[1]])))].append((x, y))
e, en, ef = [], [], []
for pair, segs in sorted(pairs.items()):
    left = list(segs)
    while left:
        a, b = left.pop(); chain = [a, b]
        grew = True
        while grew:
            grew = False
            for j, (x, y) in enumerate(left):
                if x == chain[-1]: chain.append(y)
                elif y == chain[-1]: chain.append(x)
                elif y == chain[0]: chain.insert(0, x)
                elif x == chain[0]: chain.insert(0, y)
                else: continue
                left.pop(j); grew = True; break
        for i in chain: e += v[3*i:3*i+3]
        en.append(len(chain)); ef += [pair[0], pair[1]]
assert len(en) <= 10000 and len(e)//3 <= 50000 and len(idx) <= 65535 and len(f) <= 10000 and max(f) < 65535
snap = {"name": "CatTree", "v": v, "t": t, "f": f, "e": e, "en": en, "ef": ef, "c": [230, 213, 176], "fc": cols}
json.dump(snap, open("navigator_snapshot.json", "w"), separators=(",", ":"))
json.dump({"view_gizmo": snap, "navigator_style": "custom", "navigator_texture": "modeled"}, open("navigator_prefs_fragment.json", "w"), separators=(",", ":"))
print(len(t)//3, "triangles", len(v)//3, "points", len(cols), "coloured faces", "centre", centre, "half", half)
