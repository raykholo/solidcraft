# solidcraft#38726, third round: what reading shows

`.lane/WHY.md` and `.lane/PROBE.diff` were not in this copy. Everything here is from the code
and hand arithmetic. Nothing was built or run.

## The message is the first try's
`settling_by` (solidcore-ops/src/session.rs:969) puts the first failure back when neither try
stands. So "no radial sector of an edge takes a new face's edge use" says nothing of the new try.
`cut_by_normals` (solidcore-ops/src/boolean.rs) also gives one reason for all its own refusals.

## The new try is reached for this row
- `askew_walls_overlap_by_a_hair` asks 0 < overlap <= 4e-5 and a sine over 1e-9. The row has
  1.5e-5 and 0.29186, and both are read from the two surfaces only.
- The mirrored and the turned row have the same two numbers.

## The numbers (h = overlap, c = 1/r + 1/q, a = angle between the walls round the loop)
The order is proved while a^2 > 8 c e, e = how far the edge's point lies off the two walls.

| row | loop, mm | a at tips | a at sides | most e at tips | most e at sides |
|---|---|---|---|---|---|
| the issue's (also mirrored, turned) | 0.0281 x 0.0039 | 0.00214 | 0.01546 | 7.0e-8 | 3.7e-6 |
| 0.8e-5 | 0.0228 x 0.0030 | 0.00140 | 0.01066 | 3.4e-8 | 2.0e-6 |
| 1.2e-5 | 0.0280 x 0.0037 | 0.00172 | 0.01305 | 5.1e-8 | 3.0e-6 |
| 1.9e-5 | 0.0352 x 0.0046 | 0.00216 | 0.01643 | 8.1e-8 | 4.7e-6 |
| 2.1e-5 | 0.0370 x 0.0049 | 0.00227 | 0.01727 | 8.9e-8 | 5.2e-6 |
| 3.9e-5 | 0.0504 x 0.0066 | 0.00309 | 0.02353 | 1.7e-7 | 9.6e-6 |
| wider angle | 0.0123 x 0.0040 | 0.00489 | 0.01504 | 3.6e-7 | 3.4e-6 |
| square | 0.0060 x 0.0049 | 0.01000 | 0.01225 | 1.5e-6 | 2.3e-6 |
| narrower angle | 0.0351 x 0.0039 | 0.00171 | 0.01540 | 4.6e-8 | 3.7e-6 |
| larger | 0.1227 x 0.0160 | 0.00049 | 0.00375 | 6.3e-8 | 3.7e-6 |

At the sides the most e nears h/4 as the angle gets small. Of the rows that are said to pass, four
have less room than the issue's at the tips (0.8e-5, 1.2e-5, narrower, larger) and four at the
sides (0.8e-5, 1.2e-5, wider, square). So no bound on overlap or
angle in the new try separates this row, and its mirror image, which passes, has every one of
these numbers the same. What differs is where the crossing curve starts, how it is cut, its
direction and its rounding. Edge tolerances are not known without a run.

## Where the first try stops
`topology/brep/p6.rs:1215`: the sector is asked for again only for an edge the new face has
already used (`verify_radial_sectors` is off in `make_faceuse`). So a new face names one edge of
the rod's body twice, or two of its edges are mated with one. A lens with a clean loop never
does. This points at the crossing's edges, not at the side read at them:
- a crossing imprinted in part, a slit in the hole's wall with that wall on both its sides;
- the crossing traced twice, or two edges of it mated with one.

The second fails in the new try too: the face then leaves the edge the same way as one already
there, the angle is 0, and `order_is_proved` says no, rightly. That is an inference, not a finding.

## The probe
    git apply .lane/PROBE2.diff
    SC38726="the issue's" cargo test -p solidcore-ops --test boolean a_slanted_hole_clipping -- --nocapture
    SC38726="the issue's, mirrored" (the same, for comparison)

Read, in each try:
1. `TRACE` / `CURVES`: one closed curve of the size above, or an open one, or two.
2. `COMMON`: how many edges, the tolerance of each, how far each lies off the walls.
3. `MAKE FACE` / `SECOND USE`: which edge is named twice, and by which face.
4. `NORMALS` / `STEPPED`: angle, e, 8 c e, directions, and the sector chosen at each point.
5. `BY NORMALS`: the new try's own refusal, or the check that turned its body down.

One closed curve and one loop of edges in both rows sends the search to 4 and 5; else the repair is
in the trace (`intersect/adv_surface_intersector.rs`, `find_interior_curves`) or in the mating.
