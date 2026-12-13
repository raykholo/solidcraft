#!/usr/bin/env python3
"""Emit the editable bowl command script. Run from the workshop directory."""
import argparse
import json
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument('--diameter', type=float, default=140)
args = parser.parse_args()
if not 100 <= args.diameter <= 180:
    parser.error('diameter must be between 100 and 180 mm')
cmds = []
def add(command, **params):
    cmds.append(dict(command=command, params=params))

def sketch(name, plane):
    add('sketch.create', name=name, plane=plane)

def extrude(name, distance, operation='join'):
    add('sketch.finish')
    add('solid.extrude', name=name, distance=distance, operation=operation, targets=['Bowl'])

D, H = 'bowl_diameter', 'bowl_height'
add('parameters.add', name=D, expression=f'{args.diameter:g} mm')
add('parameters.add', name=H, expression='50 mm')
sketch('Bowl profile', dict(origin=[0, 0, 0], x_dir=[1, 0, 0], y_dir=[0, 0, 1]))
add('sketch.line', points=[[0, 0], [f'{D}*0.42', 0], [f'{D}/2', H], [0, H]], closed=True)
add('sketch.finish')
add('solid.revolve', axis='Z', angle='360 deg', name='Bowl', body_name='Bowl')
add('solid.shell', body='Bowl', faces=[[0, 0, 50]], thickness=f'{H}*0.08', direction='inside', name='Hollow')
# Picks are resolved to persistent topology at construction; parameter edits follow it.
r = args.diameter / 2
add('solid.fillet', body='Bowl', edges=[[r, 0, 50], [r-4*(1+(args.diameter*.08/50)**2)**.5, 0, 50], [args.diameter*.42, 0, 0]], radius=f'{H}*0.024', name='Rim rounds')
# Two radial ear planes at +/-20 degrees to the front. Rounded apex is an arc.
import math
for index, degrees in enumerate((-157, -113)):   # ears at the back, facing the iso view
    angle = math.radians(degrees)
    radial = [math.sin(angle), -math.cos(angle), 0]
    tangent = [math.cos(angle), math.sin(angle), 0]
    origin = [f'{D}*{radial[0]*.464}', f'{D}*{radial[1]*.464}', f'{H}*.8']
    sketch('Ears' if index == 0 else 'Second ear', dict(origin=origin, x_dir=tangent, y_dir=[0, 0, 1]))
    left, right = [f'-{D}*.1', 0], [f'{D}*.1', 0]
    a, b = [f'-{D}*.03', f'{H}*.58'], [f'{D}*.03', f'{H}*.58']
    add('sketch.line', points=[a, left, right, b])
    add('sketch.arc.three_point', start=b, end=a, through=[0, f'{H}*.68'])
    extrude('Ears' if index == 0 else 'Second ear', '6 mm')
# One connected pad and four distinct beans, all joined to the underside.
sketch('Paw print', dict(origin=[0, 0, .1], x_dir=[1, 0, 0], y_dir=[0, -1, 0]))
beans = [(0, -0.025, .065), (-.09, .07, .028), (-.033, .105, .028), (.033, .105, .028), (.09, .07, .028)]
for x, y, radius in beans:
    add('sketch.circle.center', center=[f'{D}*{x}', f'{D}*{y}'], radius=f'{D}*{radius}')
extrude('Paw print', '1.1 mm')
sketch('Meow', dict(origin=[f'({D}*.46 - 2.54 mm)*0.70711', f'-({D}*.46 - 2.54 mm)*0.70711', f'{H}*.5'], x_dir=[0.70711, 0.70711, 0], y_dir=[0, 0, 1]))  # opposite the ears
add('sketch.text', text='MEOW', at=[0, 0], height=f'{H}*.14', align='center', vertical_align='middle')
extrude('Meow', '5 mm', 'cut')
add('appearance.assign', bodies=['Bowl'], color='#df8c42', name='Warm orange')
add('appearance.assign', body='Bowl', faces=[[args.diameter*x, -args.diameter*y, -1] for x, y, _ in beans], color='#382719', name='Dark paw print')
Path('scripts').mkdir(exist_ok=True)
Path('scripts/catbowl.json').write_text(json.dumps(cmds, indent=2) + '\n')
