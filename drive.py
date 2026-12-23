#!/usr/bin/env python3
"""Drive a running SolidCraft over its control channel from a JSON-lines script.
Each line: {"method":..., "params":{...}} or {"sleep": seconds}. "@SHOTS@" and "@FILES@" in any
string are replaced by the shots and files folders. Replies are printed (cut to 600 chars).
{"click_handle": "<name>"} clicks the centre of a handle the app published last frame (ui.handles, then ui.click).
{"click_first": [names]} clicks the first of those handles that exists; {"click_match": "text"} the first handle whose
name contains text; {"dump": method, "params": {...}, "to": path} writes that call's whole reply to path.
{"mkdir": dir} and {"write": path, "text": ...} make files between requests; {"click_world": [x, y, z]} moves to and clicks where that model point is drawn (ui.worldToScreen, then ui.click)."""
import json, socket, sys, time, os
port, token, script, shots, files = int(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]
def sub(v):
    if isinstance(v, str): return v.replace("@SHOTS@", shots).replace("@FILES@", files)
    if isinstance(v, list): return [sub(x) for x in v]
    if isinstance(v, dict): return {k: sub(x) for k, x in v.items()}
    return v
for _ in range(240):
    try:
        s = socket.create_connection(("127.0.0.1", port), timeout=5); break
    except OSError: time.sleep(1)
else:
    print("=== SHOT app never opened its control port"); sys.exit(1)
s.settimeout(300); f = s.makefile("rwb"); n = 0; bad = 0
def call(method, params):
    global n
    n += 1; req = {"method": method, "params": params, "id": n}
    if n == 1: req["token"] = token
    f.write((json.dumps(req) + "\n").encode()); f.flush()
    return f.readline().decode()
# The app drops a connection that has not shown its token within 5 s (crates/control server.rs TOKEN_WAIT), so
# authenticate at once: scripts often start with a sleep.
print(f"=== SHOT hello -> {call('ping', {}).strip()[:200]}")
for line in open(script):
    line = line.strip()
    if not line or line.startswith("#"): continue
    req = sub(json.loads(line))
    if "sleep" in req: time.sleep(float(req["sleep"])); continue
    if "write" in req:
        open(req["write"], "w").write(req["text"]); print(f"=== SHOT wrote {req['write']}"); continue
    if "mkdir" in req:
        os.makedirs(req["mkdir"], exist_ok=True); continue
    if "dump" in req:
        reply = call(req["dump"], req.get("params", {}))
        open(req["to"], "w").write(reply); print(f"=== SHOT dump {req['dump']} -> {req['to']} ({len(reply)} bytes)"); continue
    if "click_first" in req or "click_match" in req:
        hs = json.loads(call("ui.handles", {"prefix": ""})).get("result")
        hs = [h for h in ((hs.get("handles", hs) if isinstance(hs, dict) else hs) or []) if isinstance(h, dict)]
        if "click_first" in req:
            names = {h.get("name"): h for h in hs}; hit = [names[x] for x in req["click_first"] if x in names]
        else:
            hit = [h for h in hs if req["click_match"] in str(h.get("name"))]
        if not hit: bad += 1; print(f"=== SHOT click {req.get('click_first', req.get('click_match'))} -> no such handle"); continue
        reply = call("ui.click", {"x": hit[0]["x"], "y": hit[0]["y"]})
        print(f"=== SHOT click {hit[0].get('name')} -> {reply.strip()[:300]}"); continue
    if "click_world" in req:
        at = (json.loads(call("ui.worldToScreen", {"points": [req["click_world"]]})).get("result") or [None])[0]
        if not at: bad += 1; print(f"=== SHOT click_world {req['click_world']} -> not on screen"); continue
        call("ui.move", {"x": at[0], "y": at[1]}); time.sleep(0.5)
        reply = call("ui.click", {"x": at[0], "y": at[1]})
        print(f"=== SHOT click_world {req['click_world']} at {at} -> {reply.strip()[:300]}"); continue
    if "click_handle" in req:
        name = req["click_handle"]; hs = json.loads(call("ui.handles", {"prefix": name})).get("result")
        hs = hs.get("handles", hs) if isinstance(hs, dict) else hs
        hit = [h for h in (hs or []) if isinstance(h, dict) and h.get("name") == name]
        if not hit: bad += 1; print(f"=== SHOT click_handle {name} -> no such handle"); continue
        reply = call("ui.click", {"x": hit[0]["x"], "y": hit[0]["y"]})
        print(f"=== SHOT click_handle {name} -> {reply.strip()[:300]}"); continue
    n += 1; req["id"] = n
    if n == 1: req["token"] = token
    f.write((json.dumps(req) + "\n").encode()); f.flush()
    reply = f.readline().decode()
    ok = '"error"' not in reply[:200] or '"ok":true' in reply
    bad += 0 if ok else 1
    print(f"=== SHOT {req.get('method')} {json.dumps(req.get('params', {}))[:200]} -> {reply.strip()[:600]}")
print(f"=== SHOT done: {n} requests, {bad} with an error")
