# Merge resolution for #30604

Resolved the four conflicts against main (`00b39ba447aa`), retaining the branch's
associative elliptical arcs. Only those four source files and the unmarked mirror
integration described below were changed during this resolution. No tests or
fixtures were edited during the resolution.

## Conflicts

- `crates/engine/src/cmd/sketch.rs`, `equal_kind`: retain main's line/arc length
  special case and its size classification, including the guarded lead-in-round
  radius case. Extend only the ellipse half-axis case to `EllipticalArc`. Equal
  must compare both half-axes for a bounded ellipse, rather than treating it as a
  circular round. These kinds are disjoint, so main's existing classifications
  and their order are unchanged.
- `crates/sketch/src/model.rs`, constraint validation: use main's `is_some_and`
  form and retain its lead-in Radius/Diameter acceptance before `need_round`.
  Add `EllipticalArc` only to the existing ellipse Radius exception: that
  dimension holds the minor half-axis. This does not broaden Diameter acceptance
  to ellipses or bounded ellipses. Every kind main already accepts follows the
  same validation path and order.
- `crates/sketch/src/redundancy.rs`, `block_constraint`: retain main's
  `Block::LeadIn` and add `Block::EllipticalArc` to the intrinsic blocks returning
  `None`. Neither is a user constraint. Main's extracted second-order and
  redundancy machinery stays intact.
- `crates/sketch/src/solver.rs`, `block_refs`: retain main's lead-in point
  references and add the elliptical-arc arm after it. An elliptical arc reads
  its supporting curve (including the minor-radius variable) and both endpoints;
  a lead-in reads its corner and side points. Keeping both supplies the variable
  dependencies of their distinct intrinsic equations without changing main's
  cases or their order.

## Unmarked integration and interface review

Main added `drawn_image`, `copy_onto` and the `join` path in `sketch.mirror` after
the common ancestor (`694e418236fc`). The automatic merge had already put the
branch's elliptical-arc copying into `copy_onto`, but the new existing-image path
knew only main's curve kinds. In `crates/engine/src/cmd/sketch_modify.rs`:

- Add an elliptical-arc pair to `drawn_image`. Reuse main's endpoint-order helper
  and tolerances: reflection reverses the counter-clockwise endpoints. The
  centres and minor radii must match, and the major-axis endpoint must either
  match or lie opposite through the centre, as in main's full-ellipse case. In
  the opposite-axis case the axis points are not tied to one another. Main's
  source-first search and all its existing match arms remain unchanged.
- Include elliptical arcs in the existing-image Equal condition. Main already
  adds Equal for separate circle/ellipse images because a radius is not a point;
  the bounded ellipse's minor radius needs that same tie. Keep main's
  `image != source` guard and `add_if_free` path.

Reviewed the branch file list from `git diff HEAD^2 HEAD` against changes on main
since the ancestor, including model/inspection enums, stored radii, projection,
dimensions, copying, drawing, solver blocks and kernel recognition adapters.
These already-merged interface changes needed no further edits:

- `second_order_locks` now returns `cad_geom::isolated::Isolated`, without the old
  final rank argument; callers use `rank`, `blocks` and `free`. The merged solver
  and redundancy callers use those signatures and fields already.
- `edit_solved_reading` now expects a fallible reading callback. Its merged
  callers already return `Result`; the ellipse additions do not introduce an
  old-style callback.
- `fillet_corner` now takes `lead_in`, and `fillet_3d` takes the curvature flag.
  Main's curvature refusal precedes the constant-round free-form handling; the
  branch's elliptical-arc sides stay in that existing constant-round path.
- `Geometry::new` excludes lead-in polynomial stand-ins before choosing exact
  spans and falls through to their rational record. That ordering survives; the
  new elliptical arcs use their exact conic spans.
- `keep_ties_through` now returns `bool`; main's spline-rebuild refusal checks it.
  Existing removal callers retain their existing best-effort handling.
- The bounded-ellipse projection call matches the current `project_control`
  signature, including metadata, collapse and coordinate-bound arguments.
  Inspection's `CurveShape::EllipticalArc` fields match its construction.
- Main's angle-label preservation in solution adoption and its lead-in dimension
  frames remain alongside the branch's stored-radius and half-axis handling.
  The branch's recognition re-export and its sweep consumers remain consistent.

No complete duplicate of the branch's associative ellipse trimming was found on
main. Its `sketch_freeform::modify` still converted ellipse intervals to conics
or rational control splines; that preserves the curve shape but does not provide
this branch's editable elliptical-arc size and attachments. Main's existing
mirror helpers were reused for the additional integration above.

No new user-facing text was added by this resolution. Existing engine errors and
UI text retain their current forms; no message catalog changes were needed.
Both parents' tests are retained, including main's lead-in/mirror tests and the
branch's ellipse tests and fixtures.

## Checks and limits

- `git diff --check`: passed.
- Conflict-marker scan across the worktree (excluding git metadata and lane
  scratch files): no markers found.
- Static named-test comparison for the branch Rust files against both merge
  parents: no test function names missing. This checks retention, not execution.
- Source and signature review only. No compilation, tests, formatter, clippy,
  generators, application execution or network requests were run, as required
  by the brief. CI still needs to verify compilation, formatting, pedantic
  clippy and both sets of tests, including elliptical-arc mirror joining.
- The referenced `.agents/skills/` files are absent in this worktree; the loaded
  instructions and local contribution guide were used.
- URLs fetched: none.

Changes are left unstaged for the lane publisher's single commit. No git metadata
was written, and no commit, push or further merge was attempted.
