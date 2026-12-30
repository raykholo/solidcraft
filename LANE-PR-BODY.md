Title: Chamfer and Fillet: round walls next to the new face stay cylinders or cones

## Change

Chamfer or fillet the top edge at the end of a pocket whose long sides are rounded, and the two round sides used to turn into free-form (spline) faces. The shape was right, but SolidCraft no longer knew the sides were cylinders, so a later step that needs a cylinder's axis or radius could not use them, and an exported file held a free-form surface.

Now the sides stay the cylinders or cones they were, a little longer. This holds when the round side runs smoothly into the top face, and when it meets the flat top at an angle. The second case is not in the issue, but it went wrong in the same way.

The kernel continues the wall to fill the gap at the end of the new face. It used to continue it round its axis as well, which no cylinder or cone can be labelled with. It now continues it only along its straight lines, where it can prove that the new face ends within the wall. Where it can't prove that, nothing changes.

A groove with a fully round bottom is not covered yet: its wall still comes out as before.

Fixes #44916

Changes a default: no

## Validation

New tests, volumes worked out by hand:

- A pocket with side arcs of radius 4 centred at heights 8, 8.5, and 9 under a top at 12; chamfer and fillet of 1; as made, mirrored, and turned. Expected: both sides stay cylinders. The chamfer takes 12.53264 (height 8) and 11.03495 (height 9).
- A pocket closed at both ends with two different chamfers, a pocket with a rounded end wall, and a drafted pocket whose sides are cones.
- A groove with a round bottom: the volume is right and the body is valid.
- Walls that must not take the new way: the band runs past the wall, may meet its far side, or the flat face doesn't hold the wall's straight line.

TODO before opening: results of the runs. Nothing has been built or run for the angled case yet.

## Screenshots of the behavior

TODO before opening: before and after of the pocket, with a round side selected so its kind shows.

## Integration status

TODO before opening: the main commit this was merged with, and the checks after that.
