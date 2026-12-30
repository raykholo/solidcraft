# Round walls beside a chamfer or fillet (#44916), second round

Written, not built. Nothing here has been compiled or run.

## What changed

- `nx1_end/along_rulings.rs`: a wall that a blended **plane** meets at an angle along one of the wall's straight lines is continued along those lines only, as the tangent wall already was. `nx1_end.rs` asks for it when the end is not tangent and the end face is no chamfer's face.
- It is taken only if all of this is proved; else the wall is continued past every side as on main:
  1. The side edge of the blended edge's convexity lies between that plane and the wall, and the wall's straight line at the corner holds both of its vertices and lies on the plane.
  2. If that line is a side of the wall's own range, the wall rises from the plane, by more than the tangency angle, to the side the band lies on.
  3. The band does not meet the line on the wall's far side.
  4. Both rails end on the continued wall, and the cap's edge along the plane is found on it.
  5. The continued wall passes the proof of its own cylinder or cone.
- An error in any of these means "as before". Only a cancelled run is passed on.

## Ends whose result can differ from main

For every one of them the solver is a constant chamfer or fillet, at a corner of three edges and mixed convexity, on an end face that is part of a turn of a cylinder or cone.

1. **The blended face runs tangent into the wall** (first round of this branch).
2. **The blended face is a plane that meets the wall at an angle along a straight line** (this round). The blended edge may be straight between two planes, or an arc between a plane and a cylinder or cone square to it. It may be convex or concave.
3. **A wall two corners end on**: one of them of kind 1 or 2, the other of any kind. The wall is continued for both.
4. **Shell, offset, and moved faces that put a blend back**, where they rebuild an end of kind 1 or 2.

Why the shape stays the same: the old and the new continuation lie on the same cylinder or cone. They differ only in how far round the axis they reach. The end rib is where the band meets that surface, and the cap lies between the rib, the straight line, and the wall's edge. The rib starts on the straight line, stays on the band's side of the plane, and can't pass the far side of the wall. So all of the cap lies where both continuations are the same surface. What differs is the face's kind, its parameters, and rounding.

On main a cone wall at an angle was continued by a tangent extension. Round the axis that leaves the cone. The cap never lay on that part, so the shape is the same there too.

## A bug of its own: a cone the kernel holds can be written as a spline

Not fixed here. It is why `face_kinds` counted cones as "anything else".

- Where: `solidcore-kernel/src/surface/face_surface.rs`, `record_face`. For a cone, cylinder, sphere, or torus it proves the label again on the face's own net (`AnalyticSupport::build`). If that fails, the label is dropped with no message and the face is written as its `RationalSpline`.
- Cause: the proof works at rounding level (the net lies on the form, and evaluates as it). One of two mirror-image cones can pass and the other not. Which of the two halves fails needs a run. My suspicion, unproven: the cone's bound in `Rounding::at` has no term for the size of the coordinates, while the heights are read back from points up to 40 out.
- What a user sees: SolidCraft names a face's kind from that record (`crates/kernel-solidcore/src/surface_kind.rs`), so such a cone shows as a spline. The brief expected `model.faces` to say "cone"; from the code it would not.
- The test: no public call that SolidCraft uses names the kind the kernel holds. `face_kinds` therefore counts by the record, and counts a cone or a radius-4 cylinder the kernel holds as that also where the record wrote a net.

## Not done

- **A body test of a rail that ends past the wall's range.** There the rail lands on the next wall, and I can't say by hand what main builds. Unit tests cover the decision.
- **A groove with a fully round bottom** stays a spline. Its wall starts and ends on the top, so the band's rail lies level with the wall's far line, and the guard the brief asked to keep says "may meet". It looks provable: the band never comes back to the plane. A test checks its volume and validity.

## Check first

1. `a_pocket_s_round_sides_stay_cylinders_beside_a_blend_of_its_end_edge` at 8.5 and 9. If the sides are still splines, guard 4 is the likely one: the seam is now the very edge of the continued wall, so an intersection there can be missed.
2. `a_blend_of_a_round_groove_s_end_edge_ends_on_the_groove`: if it fails, run it on main too. I don't know that main builds it.
3. The unit tests in `along_rulings.rs`.
4. The cone tests: with cones they never got past the first count, so the blend itself has never run there.

One slip against the lane's rules: I ran `rustfmt --check` once on `along_rulings.rs`. It read the file and built nothing. Its three layout changes were made by hand; everything written after that has not been checked for layout.

`COMMIT_MSG.txt`, `LANE-PR-BODY.md`, and `final.md` are in the worktree's root for the hand-over and don't belong in the pull request.
