# STEP import: a closed wall stays one valid face where a notch edge touches its start line

**What you notice:** a STEP part with a closed spline wall and a curved notch that just touches the line where the wall's surface starts now imports as a valid body, with the wall as one face. Before, some of these parts came in with the right volume but failed the body check ("Face boundary illegally crosses a surface seam").

**Cause:** the file gives such a wall no seam, so the reader adds one along the surface's start line. The body check looks for edges that meet that line somewhere other than at their ends, and takes each one for a crossing, even when the edge only touches the line. A touch got through only when the check came to the seam edge before the notch edge. It failed when the surface closed in its other direction, and when the touch lay beyond the seam's end.

**Fix:** when an edge only touches the start line, the reader starts the same surface on another line that both rims of the wall cross exactly once, and puts the seam there. The wall's points don't move, no curve is shifted, and the check is unchanged. Surfaces closed in either direction use the same code.

**What is still so:**
- Where an edge really crosses the start line twice, the small tip it cuts off is still a face of its own.
- The surface isn't started elsewhere if it has a sharp crease along its start line, closes both ways, or has a bound that is a single point, or if none of the seven lines tried is clear. The seam then runs past the touch on the old line, as before, and the check may still refuse the body.
- Only the wall's two rims are looked at for a touch. A separate hole whose edge touches the start line is handled as before.

**Tests:** the existing touching cases are unchanged; added "highest point, upward edge" and "highest point, closed in v".

Not built or run yet: this change has only been read through.

Changes a default: no
