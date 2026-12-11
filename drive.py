#!/usr/bin/env python3
"""Drive a running SolidCraft over its control channel from a JSON-lines script.
Each line: {"method":..., "params":{...}} or {"sleep": seconds}. "@SHOTS@" and "@FILES@" in any
string are replaced by the shots and files folders. Replies are printed (cut to 600 chars)."""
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
for line in open(script):
    line = line.strip()
    if not line or line.startswith("#"): continue
    req = sub(json.loads(line))
    if "sleep" in req: time.sleep(float(req["sleep"])); continue
    n += 1; req["id"] = n
    if n == 1: req["token"] = token
    f.write((json.dumps(req) + "\n").encode()); f.flush()
    reply = f.readline().decode()
    ok = '"error"' not in reply[:200] or '"ok":true' in reply
    bad += 0 if ok else 1
    print(f"=== SHOT {req.get('method')} {json.dumps(req.get('params', {}))[:200]} -> {reply.strip()[:600]}")
print(f"=== SHOT done: {n} requests, {bad} with an error")
