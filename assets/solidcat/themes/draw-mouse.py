"""Original 32 px mouse pointer; regenerate the PNG and portable theme image."""
import base64
import json
from pathlib import Path
import struct
import zlib

ROOT = Path(__file__).resolve().parent
SIZE = 32
SAMPLES = 4


def colour(x, y):
    # A curled tail, oval body, pointed muzzle, round ears, eye, and pink nose.
    c = (0, 0, 0, 0)
    if 21 < x < 31 and abs(y - (24 + 3 * ((x - 26) / 5) ** 2)) < 0.8:
        c = (193, 119, 113, 255)
    for cx, cy, rx, ry, fill in [
        (17, 18, 9, 7, (89, 72, 59, 255)),
        (17, 18, 7.8, 5.8, (173, 159, 140, 255)),
        (9, 10, 4, 4, (89, 72, 59, 255)),
        (9, 10, 2.8, 2.8, (227, 165, 158, 255)),
        (12, 15, 6, 4, (173, 159, 140, 255)),
        (10, 14, 1, 1, (41, 31, 25, 255)),
        (3, 15, 1.5, 1.5, (194, 104, 99, 255)),
    ]:
        if ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1:
            c = fill
    if 3 < x < 8 and abs(y - 15) < (x - 3) * 0.6:
        c = (173, 159, 140, 255)
    return c


pixels = bytearray()
for y in range(SIZE):
    pixels.append(0)
    for x in range(SIZE):
        samples = [colour(x + (sx + 0.5) / SAMPLES, y + (sy + 0.5) / SAMPLES)
                   for sy in range(SAMPLES) for sx in range(SAMPLES)]
        alpha = sum(c[3] for c in samples)
        pixels.extend([round(sum(c[i] * c[3] for c in samples) / alpha) if alpha else 0 for i in range(3)])
        pixels.append(round(alpha / len(samples)))


def chunk(kind, data):
    return struct.pack('!I', len(data)) + kind + data + struct.pack('!I', zlib.crc32(kind + data))


png = (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('!2I5B', SIZE, SIZE, 8, 6, 0, 0, 0))
       + chunk(b'IDAT', zlib.compress(pixels, 9)) + chunk(b'IEND', b''))
(ROOT / 'mouse-32.png').write_bytes(png)
theme_path = ROOT / 'cat-chases-mouse.json'
theme = json.loads(theme_path.read_text())
theme['pointer']['image'] = 'data:image/png;base64,' + base64.b64encode(png).decode()
theme_path.write_text(json.dumps(theme, indent=2) + '\n')
