# Sheet metal: a cut across a bend keeps its walls' names through a refold, so projected edges stay found (#33498)

A cut made while a sheet is unfolded that crosses a bend is kept as a cut of the flat. Its walls had no record of the sketch curves they lie on, so they were named from geometry. After a refold and a change of the cut's width, the names moved and a sketch projected from one of those walls reported "projected edge ... is lost".

Now, when the cut is read back onto the sheet, the sketch curves its walls lie on are recorded, as they are for a hole's walls. The walls are named after those curves, unfolded and refolded alike.

Only an unfolded sheet with a panel parallel to the sketch is affected; any other cut keeps its names.

Test: `a_refolded_notch_keeps_its_projected_edge_when_its_width_changes` (it fails without the change).

Changes a default: no.
