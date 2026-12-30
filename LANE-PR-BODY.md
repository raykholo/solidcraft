## Change

Extending a surface that was already trimmed (a wall drawn as a curve, extruded, then cut at a floor or by another wall) could take a very long time or be refused, in Surface Extend and in Surface Trim where Trim extends the surfaces to meet each other. This change is for anyone who builds with surfaces and trims them more than once.

What a user notices:

- A drawn wall that was cut square, along its height or across it, extends quickly at any distance, whichever way its sketch is turned.
- When the target can never be reached because the wall has already run past it for good, Extend says so quickly instead of trying longer and longer lengths.
- Cylinders and cones with slanted cuts extend with far less work, also when they are kept as spline surfaces.
- A mutual trim makes the extra extensions of a sheet only when a part needs them.

The cause: a cut keeps the parameter box of the uncut wall on both pieces. The quick way to extend a wall was only taken when the face filled that box, so a cut wall took the general way, which integrates many curves across the surface, more of them the longer the extension is. The rectangle the face fills is now read from its trims and checked against its edges. On a wall turned out of the axes the trim of the cut edge is a fitted curve whose box can reach slightly past the edge, so that side is taken from the edge itself.

On planes, cylinders, and cones those curves are now found in closed form, by unrolling the surface flat. A cylinder kept as a spline and extended once has extra joints and was not recognised; it is now.

What is still slow or refused:

- A free-form wall with a slanted or curved cut, or with a hole, still takes the general way. So does any surface that is not a plane, a cylinder, a cone, or a drawn wall extruded square to its sketch.
- A target that is not met is refused early only for a one-face surface extended naturally past one edge, and only where it is proved that the wall never comes back. Otherwise the search runs to its limit as before.
- A geodesic that would pass through a cone's apex, or leave the surface, is still refused as before.

Part of #43241.

Changes a default: no

## Validation

Nothing has been built or run yet for this text. Fill in the results here before opening.

Values worked out by hand that the new tests check:

- A wall 300 high cut at 150 and extended by 30 fills heights 0 to 180.
- A wall 26 high extended sideways by `d` gains `26 d` of area, at `d` = 50 and `d` = 3000, with no curve integrated.
- On a cylinder of radius 10 kept as a spline and extended by 4, the curve leaving at 30 degrees is the exact helix, with no curve integrated.

## Screenshots of the behavior (when observable)

To add: a drawn wall cut at the floor and extended to a second wall, before and after.
