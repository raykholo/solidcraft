## What you notice

Chamfer or fillet the end edge of a pocket whose sides round off smoothly into the top face. The two round sides used to come out as spline faces. They now stay cylinders, so you can still measure their radius, pick their axis, and export them as cylinders. Drafted sides stay cones in the same way, and the pocket's end wall may be flat or rounded. The shape and the number of faces are meant to be the same as before.

## The cause

Where the blended edge ends on a round wall, the blend makes the wall longer and puts its end on the longer part, and the whole wall then takes that longer surface. It was made longer on all four sides, also round its axis. Part of a cylinder turned on round its axis this way still lies on the cylinder, but its parameters are no longer a cylinder's, so it was kept as a spline.

Where the top face runs smoothly into the wall, nothing of the blend lies further round than the wall already reaches. The wall is now made longer only along its straight lines, on its own axis and radius. This is decided from the exact geometry before the blend is made: the blend has to end within the part of the turn the wall already covers.

When two blends end on the same wall and one of them still needs the wall turned on further, the wall is made longer for both.

## What is still so

- A blend so large that it ends past the round wall's own sweep still gives a spline face.
- So does a curved edge, unless it is an arc between a flat face and a cylinder or cone square to it (a pocket's rounded end wall), which keeps the walls too.
- So does an edge between two faces of other shapes, a blend whose size changes along the edge, and a curvature-continuous fillet.
- Walls that meet the top at an angle are left on the path they had.
- A wall that comes in as a spline is not turned into a cylinder.

## Saved designs

A face's kind changes in the result, so there is a note for the `blend` family, and one for `offset`, which puts fillets and chamfers back with the same code after a face is moved.

Fixes #44916

## Checks

Nothing was compiled or run for this change. The tests are written with their expected values worked out by hand, and still have to be run.
