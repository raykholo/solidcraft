#!/usr/bin/env python3
"""Original placeholder art; standard library only. --wgsl emits layout constants."""
import json
import math
from pathlib import Path
import struct
import sys
import zlib

ROOT = Path(__file__).resolve().parent.parent
layout = json.loads((ROOT / 'art/atlas-layout.json').read_text())
if '--wgsl' in sys.argv:
    print('// Generated from art/atlas-layout.json by build.sh; do not edit.')
    print(f'const CELL = vec2<f32>({layout["cell_px"][0]}.0, {layout["cell_px"][1]}.0);')
    print(f'const GROUND = {float(layout["ground_y_pt"]):.1f};')
    print(f'const COLS = {layout["columns"]}u;')
    for a in layout['animations']:
        print(f'const {a["name"].upper()} = vec3<f32>({a["first"]}.0, {a["frames"]}.0, {a["fps"]}.0);')
        if 'speed' in a:  # distance-locked gaits: cell points per second, and cell points per cycle, at size 1
            print(f'const {a["name"].upper()}_SPEED = {a["speed"]};')
            print(f'const {a["name"].upper()}_STRIDE = {a["speed"] * a["frames"] / a["fps"]:.4f};')
    sys.exit()
w, h = layout['size_px']
cw, ch = layout['cell_px']
s = layout['scale']
pixels = bytearray(w * h * 4)
orange, dark, cream = (218, 128, 53, 255), (99, 52, 38, 255), (255, 225, 176, 255)

def ellipse(cx, cy, rx, ry, color):
    for y in range(max(oy, int(cy-ry)), min(oy+ch, int(cy+ry)+1)):
        for x in range(max(ox, int(cx-rx)), min(ox+cw, int(cx+rx)+1)):
            if ((x-cx)/max(rx, 1))**2 + ((y-cy)/max(ry, 1))**2 <= 1:
                i = (y*w+x)*4
                pixels[i:i+4] = bytes(color)

def oval(x, y, rx, ry, color=orange):
    ellipse(ox+x*s, oy+y*s, rx*s, ry*s, color)

def stroke(x, y, xx, yy, radius, color=dark):
    steps = max(1, int(math.hypot(xx-x, yy-y)*s))
    for i in range(steps+1):
        t = i/steps
        oval(x+(xx-x)*t, y+(yy-y)*t, radius, radius, color)

def ear(x, y):
    for j in range(18):
        stroke(x-j*.38, y+j, x+j*.38, y+j, .8, orange)
    stroke(x, y+6, x, y+13, 1.5, (238, 173, 154, 255))

for anim in layout['animations']:
    for f in range(anim['frames']):
        n = anim['first']+f
        ox, oy = n % layout['columns']*cw, n // layout['columns']*ch
        name = anim['name']
        ground = layout['ground_y_pt']
        phase = 2*math.pi*f/anim['frames']
        if name == 'z':
            x, y = 102+f*5, 45-f*8
            stroke(x,y,x+8,y,1)
            stroke(x+8,y,x,y+9,1)
            stroke(x,y+9,x+8,y+9,1)
            continue
        nap = name == 'nap'
        sitting = name in ('sit','getup')
        lift = math.sin(phase)*2 if name in ('walk','run') else 0
        if name == 'pounce':
            lift = -math.sin(math.pi*f/3)*15
        if nap:
            oval(81,ground-18,37,18+math.sin(phase)*.6)
            oval(105,ground-15,17,13)
            ear(96,ground-39+(f == 5)*2)
            ear(111,ground-37)
            oval(110,ground-10,12,6,cream)
            stroke(104,ground-19,111,ground-18,1)
            stroke(49,ground-9,78,ground-4,6)
        else:
            by = ground-29+lift
            if sitting:
                oval(80,ground-29,22,30)
                stroke(77,ground-4,48,ground-6+math.sin(phase)*4,5)
            else:
                stroke(55,by,35,by-20+math.sin(phase)*4,5)
                oval(79,by,34,19)
            for x, offset in ((60,0),(72,math.pi),(96,math.pi),(108,0)):
                stride = math.sin(phase+offset)*8 if name in ('walk','run') else 0
                stroke(x,by+9,x+stride,ground-3,4,orange)
                oval(x+stride+2,ground-3,7,3,cream)
            hx, hy = 108, by-18
            if name == 'stretch':
                hy += 15
            oval(hx,hy,19,18)
            ear(hx-12,hy-30)
            ear(hx+8,hy-29)
            oval(hx+10,hy+8,12,7,cream)
            oval(hx+20,hy+5,2,2,dark)
            if name == 'sit' and f >= 4:
                stroke(hx+5,hy-2,hx+11,hy-1,1)
            else:
                oval(hx+8,hy-3,3,4,(65,78,47,255))
                oval(hx+9,hy-3,1,3,dark)
            for x in (67,79,91):
                stroke(x,by-15,x-3,by-6,2,dark)
            for dy in (5,9):
                stroke(hx+12,hy+dy,hx+27,hy+dy-2,.6,dark)

def chunk(tag, data):
    return struct.pack('!I',len(data))+tag+data+struct.pack('!I',zlib.crc32(tag+data)&0xffffffff)
raw = b''.join(b'\0'+pixels[y*w*4:(y+1)*w*4] for y in range(h))
png = b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('!2I5B',w,h,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(raw,9))+chunk(b'IEND',b'')
(ROOT/'.lane/placeholder-atlas.png').write_bytes(png)
print(f'Wrote {w}x{h} RGBA placeholder ({len(png)} bytes)')
