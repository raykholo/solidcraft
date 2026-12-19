# Drawings: an overall width or height of a turned or tilted part reads its outline extremes

Fixes #34092

An overall dimension of a body such as a turned barrel, whose widest part is the middle of a curved face, was refused: no flat face is square to the view and no whole round bounds it. We now find the two faces whose outline reaches farthest each way along the view direction, from the exact trimmed surfaces and their trim curves, never the display mesh.

- solidcore: `outline_support` finds the point of a trimmed face that reaches farthest along a direction, and `Body::face_outline_support` places it through the body's affine frame. A flattening frame is refused.
- The saved dimension is a new `outline` kind: for each end, the named face, the direction in the design frame, and the maximum or minimum side. The face name is kept as it is, so a lost or ambiguous face is reported as for other face dimensions rather than replaced. Older dimensions keep their meaning, and a pending drawing-format entry records the growth.
- Overall dimensions fall back to this kind only after the flat-face, round, and corner routes. A tilted rod, which was refused before, now reads its projected height. Its direction is kept when editing, so changing it asks for a new overall dimension.

Changes a default: no
Results change: yes, an overall size that was refused now reads a value.
