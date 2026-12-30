# Coil: cut a groove round a rod whose corners lie a hair outside it

## Change

A Coil cut whose sketch stands square to the helix was refused on some rods. The corners of such a groove lie a hair outside the rod (0.0000159 mm at a radius of 16.438 mm), so its sides cross the edge of the end face just before they reach the corner.

All of that last piece, half a micrometre long, is within the tolerance of the edge. The crossing was therefore moved to the corner, the curve had no usable point on the edge, and the end face was not cut.

When a cut has been refused and is tried a last time, a corner that is proved clear of the rod no longer counts as a point of the edge. The side meets the edge where it crosses it.

- Only the last try of a refused cut changes. A cut that builds today is made as before.
- No tolerance is wider, and there is no new option.
- The groove follows the rod when its radius is changed.

Part of #39486. Follows #42846.

Changes a default: no

## Validation

Nothing has been built or run for this change yet. These tests are written and still have to pass:

- `a_curve_that_stops_clear_of_a_rim_meets_it_where_it_crosses`: the crossing stays where it is in the last try, and goes to the curve's end in the others.
- `a_normal_plane_coil_grooves_a_rod_whose_rim_its_flanks_run_past`: rods of radius 16.438 and 32 mm, in both hands, against volumes worked out by hand (5005.0503 and 24962.2524 mm³).
- `coil_grooves_a_rod_whose_rim_its_flanks_run_past_and_follows_its_radius`: the first rod as the app cuts it, saved and opened again, then with its radius changed to 16.5 mm (5023.7369 mm³).
- `coil_grooves_other_bores_and_rods_with_corners_a_hair_off_them`: two more bores and two more rods.

## Limits

On rods over about 350 mm in radius the side crosses the edge at less than half a degree. The change covers that by the same rule, but no test does yet.

The last try handles round rods and bores. A groove whose corners lie a hair off a cone or another curved wall is read as before.
