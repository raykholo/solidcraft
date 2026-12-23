#!/usr/bin/env python3
"""drive.py PORT TOKEN CASE.json SHOTS FILES: one before/after case over the control channel."""
import json, os, socket, struct, sys, time, zlib
port, token, case, shots, files = int(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]
name = case.rsplit("/", 1)[1][2:].rsplit(".", 1)[0]
saved, n = {}, 0

def sub(v):
    if isinstance(v, str):
        if v.startswith("$"): return saved.get(v[1:], v)
        return v.replace("@SHOTS@", shots).replace("@FILES@", files).replace("@SRC@", os.environ.get("SRC", ""))
    if isinstance(v, list): return [sub(x) for x in v]
    if isinstance(v, dict): return {k: sub(x) for k, x in v.items()}
    return v

for _ in range(120):
    try:
        s = socket.create_connection(("127.0.0.1", port), timeout=5); break
    except OSError: time.sleep(1)
else:
    print("=== SHOT app never opened its control port"); sys.exit(1)
s.settimeout(120); f = s.makefile("rwb")

def call(method, params, quiet=False):
    global n
    n += 1
    req = {"method": method, "params": params, "id": n}
    if n == 1: req["token"] = token
    f.write((json.dumps(req) + "\n").encode()); f.flush()
    line = f.readline().decode()
    if not quiet: print(f"=== SHOT {name} {method} {json.dumps(params)[:160]} -> {line.strip()[:300]}", flush=True)
    try: return json.loads(line)
    except ValueError: return {}

def shot(label):
    time.sleep(1.5)
    call("ui.screenshot", {"path": f"{shots}/{name}-{label}.png"})

def handles(match):
    r = call("ui.handles", {"prefix": ""}, quiet=True).get("result")
    r = r.get("handles", r) if isinstance(r, dict) else r
    return [h for h in (r or []) if isinstance(h, dict) and match in str(h.get("name"))]

def click(match, nth=0):
    hit = handles(match)
    if len(hit) <= nth:
        print(f"=== SHOT {name} no handle {match}; have {[h.get('name') for h in handles('')][:150]}"); return
    print(f"=== SHOT {name} click {hit[nth]['name']}")
    call("ui.click", {"x": hit[nth]["x"], "y": hit[nth]["y"]}); time.sleep(0.8)

def messages():
    r = call("ui.messages", {}).get("result") or {}
    return r.get("messages", [])

def paper(path):
    """The drawing sheet: the rows and columns of the longest near-white runs in an 8-bit PNG."""
    data = open(path, "rb").read(); i = 8; idat = b""
    while i < len(data):
        size, kind = struct.unpack(">I4s", data[i:i + 8])
        body = data[i + 8:i + 8 + size]
        if kind == b"IHDR": w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
        if kind == b"IDAT": idat += body
        i += 12 + size
    bpp = 4 if ctype == 6 else 3
    raw = zlib.decompress(idat); stride = w * bpp; prev = bytearray(stride); runs = []; p = 0
    for y in range(h):
        kind = raw[p]; line = bytearray(raw[p + 1:p + 1 + stride]); p += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0; b = prev[x]; c = prev[x - bpp] if x >= bpp else 0
            if kind == 1: line[x] = (line[x] + a) & 255
            elif kind == 2: line[x] = (line[x] + b) & 255
            elif kind == 3: line[x] = (line[x] + (a + b) // 2) & 255
            elif kind == 4:
                q = a + b - c; pa, pb, pc = abs(q - a), abs(q - b), abs(q - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        best = (0, 0); start = None
        for x in range(w + 1):
            white = x < w and min(line[x * bpp:x * bpp + 3]) >= 235
            if white and start is None: start = x
            if not white and start is not None:
                if x - start > best[1] - best[0]: best = (start, x)
                start = None
        runs.append(best)
    wide = [(y, r) for y, r in enumerate(runs) if r[1] - r[0] >= 350]
    ends = {}
    for _, r in wide: ends[r] = ends.get(r, 0) + 1
    left, right = max(ends, key=ends.get)
    ys = [y for y, r in wide if abs(r[0] - left) <= 2 or abs(r[1] - right) <= 2]
    print(f"=== SHOT {name} paper {left}..{right} x {min(ys)}..{max(ys)}")
    return left, min(ys), right, max(ys) + 1

def make_step(how, path):
    """The case's STEP file, edited from what the app has just exported from commands."""
    import math, re
    text = open(path).read()
    ents = dict(re.findall(r"^(#\d+)=(.*);$", text, re.M))
    def at(v):
        pt = re.search(r"#\d+", ents[v]).group()
        return tuple(round(float(x), 3) for x in re.search(r"\(([-\d.E+, ]+)\)", ents[pt]).group(1).split(","))
    if how == "curves":
        add = ("#101001=CARTESIAN_POINT('',(15.,0.,0.));\n#101002=DIRECTION('',(0.,0.,1.));\n#101003=VECTOR('',#101002,1.);\n"
               "#101004=LINE('',#101001,#101003);\n#101005=TRIMMED_CURVE('',#101004,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(10.)),.T.,.PARAMETER.);\n"
               "#101006=LINE('Spine',#101001,#101003);\n#101007=GEOMETRIC_CURVE_SET('Guides',(#101001,#101005,#101006));\n"
               "#101008=GEOMETRIC_SET('',(#101006));\n#101009=SHAPE_REPRESENTATION('',(#101007,#101008),$);\n")
        i = text.rindex("ENDSEC;"); text = text[:i] + add + text[i:]
    elif how == "noangle":
        text, k = re.subn(r"\(NAMED_UNIT\(\*\)PLANE_ANGLE_UNIT\(\)SI_UNIT\(\$,\.RADIAN\.\)\)", "(NAMED_UNIT(*)SOLID_ANGLE_UNIT()SI_UNIT($,.STERADIAN.))", text)
        print(f"=== SHOT {name} angle units replaced: {k}")
    elif how == "gap":
        ends = {(18.0, 10.0, 3.0), (20.0, 8.0, 3.0)}
        arc = [k for k, v in ents.items() if v.startswith("EDGE_CURVE") and {at(r) for r in re.findall(r"#\d+", v)[:2]} == ends]
        print(f"=== SHOT {name} arc edges {arc}")
        a, b, c = re.findall(r"#\d+", ents[arc[0]])[:3]
        t = 0.1; h = (math.pi / 2 - t) / 2
        P = lambda u, k=1.0: (18 + 2 * math.sin(u) * k, 8 + 2 * math.cos(u) * k)
        pts = [P(t), P(t + h, 1 / math.cos(h)), P(math.pi / 2)]
        add = "".join(f"#{101001 + i}=CARTESIAN_POINT('',({x!r},{y!r},3.0));\n" for i, (x, y) in enumerate(pts))
        add += ("#101004=(BOUNDED_CURVE()B_SPLINE_CURVE(2,(#101001,#101002,#101003),.UNSPECIFIED.,.F.,.U.)B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.0,1.0),.UNSPECIFIED.)"
                f"CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.0,{math.cos(h)!r},1.0))REPRESENTATION_ITEM(''));\n")
        text = re.sub(r"LENGTH_MEASURE\([^)]*\)(?=,#\d+,'distance_accuracy_value')", "LENGTH_MEASURE(0.01)", text)
        old = f"{arc[0]}={ents[arc[0]]};"
        text = text.replace(old, add + f"{arc[0]}=EDGE_CURVE('',{a},{b},#101004,.T.);")
    open(path, "w").write(text)

def write_png(path):
    """A 64 x 64 red and white checker board, the picture the Decal cases place."""
    rows = b"".join(b"\0" + b"".join(bytes((200, 40, 40) if (x // 16 + y // 16) % 2 else (250, 250, 250)) for x in range(64)) for y in range(64))
    chunk = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 64, 64, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))

sheet = None
call("ping", {})
time.sleep(6)
call("ui.resize", {"width": 1280, "height": 720})
call("ui.home", {"open": False})
time.sleep(1)
click("usage_stats:close")
for op in json.load(open(case)):
    kind, *a = op
    try:
        if kind == "c": last = call("engine.execute", {"command": a[0], "params": sub(a[1])}); time.sleep(0.3)
        elif kind == "u": call(a[0], sub(a[1])); time.sleep(0.5)
        elif kind == "sleep": time.sleep(a[0])
        elif kind == "shot": shot(a[0])
        elif kind == "cam": call("ui.camera", a[0]); time.sleep(0.5)
        elif kind == "save": saved[a[0]] = last.get("result", {}).get(a[1]); print(f"=== SHOT {name} saved {a[0]}={saved[a[0]]}")
        elif kind == "typed":
            call("ui.messages", {"clear": True})
            call("ui.palette", {"text": a[0] + " " + json.dumps(sub(a[1]))}); time.sleep(1)
            call("ui.key", {"key": "Enter"}); time.sleep(6)
            shot("typed")
            if any(m.get("error") for m in messages()):
                call("ui.messages", {"open": True}); shot("message")
        elif kind == "combo":
            option, x, ys = a
            for y in ys:
                if handles(option): break
                call("ui.move", {"x": x, "y": y}); time.sleep(0.4); call("ui.click", {"x": x, "y": y}); time.sleep(1)
            shot("choices"); click(option)
        elif kind == "patch_point":
            import zipfile
            held, moved = f"{shots}/{name}-held.sc", f"{shots}/{name}-moved.sc"
            call("engine.execute", {"command": "file.save", "params": {"path": held}}); time.sleep(2)
            with zipfile.ZipFile(held) as z, zipfile.ZipFile(moved, "w", zipfile.ZIP_DEFLATED) as o:
                for entry in z.namelist():
                    data = z.read(entry)
                    if entry == "document.json":
                        doc = json.loads(data)
                        for feature in doc["features"]:
                            for point in feature.get("sketch", {}).get("points", []):
                                if point["id"] == a[0]: point["pos"] = a[1]
                        data = json.dumps(doc).encode()
                    o.writestr(entry, data)
            call("engine.execute", {"command": "doc.open", "params": {"path": moved}}); time.sleep(3)
            call("engine.execute", {"command": "sketch.edit", "params": {"sketch": "Sketch1"}}); time.sleep(2)
        elif kind == "fixed_button":
            print(f"=== SHOT {name} fixed handles {[h['name'] for h in handles('fixed')]}", flush=True)
            hit = [h for h in handles("fixed_plane") if "hint" not in h["name"]]
            x, y = (hit[0]["x"], hit[0]["y"]) if hit else (1083, 438)
            call("ui.move", {"x": x, "y": y}); time.sleep(0.8); call("ui.click", {"x": x, "y": y}); time.sleep(2)
        elif kind == "png": write_png(sub(a[0]))
        elif kind == "click_world":
            r = call("ui.worldToScreen", {"points": [a[0]]}).get("result")
            r = r.get("points", r) if isinstance(r, dict) else r
            p = r[0]; x, y = (p["x"], p["y"]) if isinstance(p, dict) else (p[0], p[1])
            call("ui.move", {"x": x, "y": y}); time.sleep(0.8); call("ui.click", {"x": x, "y": y})
        elif kind == "step": make_step(a[0], sub(a[1]))
        elif kind == "close": call("ui.messages", {"open": False}); call("ui.key", {"key": "Escape"}); time.sleep(0.5)
        elif kind == "hide_refs": call("ui.set", {"showSketches": False})
        elif kind == "click_handle": click(a[0])
        elif kind == "click_match": click(a[0])
        elif kind == "move_below":
            hit = handles(a[0])
            if hit:
                h = hit[len(hit) // 3]; call("ui.move", {"x": h["x"], "y": h["y"] + a[1]})
            else: print(f"=== SHOT {name} no handle {a[0]}")
        elif kind == "menu_component": call("ui.menu", {"x": a[1], "y": a[2], "target": {"type": "component", "id": saved[a[0]]}})
        elif kind == "hover_down":
            x, y, step, count, label = a
            for i in range(count):
                call("ui.move", {"x": x, "y": y + i * step}, quiet=True); shot(f"{label}{i:02d}")
        elif kind == "click_sheet":
            sheet = (392, 182, 983, 601)  # the sheet at 37% in a 1280 x 720 window
            l, t, r, b = sheet
            x, y = l + (r - l) * a[0] / 420.0, b - (b - t) * a[1] / 297.0
            call("ui.move", {"x": x, "y": y}); time.sleep(0.8); call("ui.click", {"x": x, "y": y})
    except Exception as e:
        print(f"=== SHOT {name} {kind} failed: {e!r}", flush=True)
