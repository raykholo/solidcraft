# Lane report: solidcraft#43241

Nothing was built, run, or linted. Everything below was found by reading.

## Failure 1: turned wall, 21 control points against 12

- Most likely cause: the cut edge's trim on a turned wall is a curve fitted to the edge. The box of its control points reaches past the edge by more than the body's tolerance, so no edge runs along that side of the box and `grown_side` says "a side of the box that is not a side of the face". The level wall's trim is exact. How far the fit reaches was not measured; the probe prints it.
- Fix: a side of the trims' box that no edge runs along is put through the nearest point of the edges (`Surface::side_through` in the kernel, called by `trimmed_rectangle` in ops). `grown_side` still decides, at the same tolerance.
- The brief says main gives 12 for both walls. By reading, 21 is what main's way gives (4 on the bottom edge and 17 stations on the top), so main should give 21 for both. Then our commits improved the level wall and left the turned one, and took nothing away. Worth one run on main.

## Failure 2: the cylinder is not unrolled

- Cause: the failing case is the cylinder kept as a B-spline. The sheet its trim grows on is that spline carried on past its sides, with a joint at each. `Unrolled::read` asked for the standard net (`r.support.is_some()`), which has two rows along the rulings, so it answered None.
- Fix: it now also asks `ConeForm::read`, the existing reader for such surfaces, and takes the answer where every row round the axis lies at one height.
- Second fix in the same place: where the box's middle is a rounding off a knot, the first angle step is rounding of either sign and could refuse the surface.

## Tests to run

1. `kernel-solidcore`: `surface_extend::tests` (holds `a_turned_wall_cut_square_grows_with_as_few_points_as_a_level_one`) and `surface_trim::tests`.
2. `solidcore-kernel`: `trim_extend::curved` (holds `slanted_cuts_of_a_cylinder_and_a_cone_grow_by_the_unrolled_strip`), `curve::geodesic_offset`, and `surface::extend`.
3. `solidcore-ops`: `extend::tests`.
4. The branch's tests in `crates/engine/src/cmd/surface.rs`, and the `solidcraft-doc` tests of `eval_surface`.
5. `cargo xtask ci`, for clippy, rustfmt, layers, and panic sites.

New here: `a_side_is_put_through_the_point_beside_it`, `a_cut_wall_s_side_is_its_edge_and_not_its_fitted_trim_s_box`, `a_cylinder_carried_on_as_a_spline_is_still_unrolled`, and `a_box_whose_middle_is_a_rounding_off_a_knot_is_unrolled`.

## Not proven

- That the fitted trim is the whole of failure 1. If the turned wall still gives 21, the probe shows which later step says no.
- That a spline cylinder carried on round its axis passes `lies_on`'s rounding bound. If it doesn't, `carried` in the probe says false.
- The integration itself still starts badly on a knot of a circle (about 2e-4 off). It is no longer reached for cylinders and cones the closed form covers, and was not changed.

## Probe

The top commit, `probe: ...`, only adds `eprintln!("PROBE ...")` lines. Drop it before the pull request. Run each failing test alone with `--nocapture`.
