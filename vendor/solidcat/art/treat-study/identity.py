#!/usr/bin/env python3
"""usage: identity.py NEW_ATLAS OLD_ATLAS [N]. The first N cells (default 167: cells 0-166) of the new atlas must be
byte-identical (RGBA) to the same cells of the old one."""
import subprocess, sys
import numpy as np

CW, CH, COLS = 255, 165, 8


def rd(p):
    b = subprocess.run(["magick", p, "-depth", "8", "rgba:-"], capture_output=True, check=True).stdout
    w, h = map(int, subprocess.run(["magick", "identify", "-format", "%w %h", p], capture_output=True, text=True, check=True).stdout.split())
    return np.frombuffer(b, np.uint8).reshape(h, w, 4)


new, old = rd(sys.argv[1]), rd(sys.argv[2])
n = int(sys.argv[3]) if len(sys.argv) > 3 else 167
bad = []
for k in range(n):
    x, y = (k % COLS) * CW, (k // COLS) * CH
    if not np.array_equal(new[y:y + CH, x:x + CW], old[y:y + CH, x:x + CW]):
        bad.append(k)
print(f"cells 0-{n - 1}: {n - len(bad)} of {n} pixel-identical (RGBA, all four channels); differing: {bad or 'none'}")
sys.exit(1 if bad else 0)
