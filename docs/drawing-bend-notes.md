# Bend notes on flat pattern views

`drawing.view.flat` can label each bend from the model's flat-pattern bend table:

```json
{"sheet":"Sheet 1","body":"Plate","bend_notes":{"template":"{direction} {angle}° R{radius}","up_mm":3,"down_mm":4,"other_mm":5}}
```

The template fields are `direction` (UP or DOWN), `angle` (bend angle in degrees)
and `radius` (inner radius in millimetres). Paper text heights select a style for
up and down right-angle bends, and for other angles. Heights range from 0.5 to
100 mm. The setting is optional; existing views keep their appearance.

Each leader ends at the midpoint of its bend line, following the view's rotation,
scale and placement. If a cut-out splits a bend into stretches, one label points
to the first surviving stretch. Notes regenerate from the bend table with the
view, so changes to bend direction, angle, radius and line placement follow the
model. Text sits 12 mm right and 8 mm above the arrow, with left alignment.
Automatic placement does not avoid neighbouring notes or sheet boundaries.
