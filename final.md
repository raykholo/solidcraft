# Finished meshes: open a design without reading its exact bodies

## What changed
1. The several mesh workers are gone; the browser uses one, as on main. The stored meshes are handed out before it starts (`apps/solidcraft-web/src/mesh_stored.rs`).
2. Each stored part (`cache/reference/<hash>.bin`, now `SCREF002`) also holds a summary of the exact body: topology, boxes, tolerance, how it moves, blend faces, size, colours, and history. Bodies only an earlier timeline step has get a part with the summary alone.
3. The kernel has a new body state, stored and not read (`crates/kernel-solidcore/src/stored.rs`). It decodes itself once, on the first question the summary can't answer. `Body::stored_decodes` counts it.
4. The part is bound to the SHA-256 of the exact body bytes and to the mesher's version; the summary has its own digest. Any mismatch: that body is decoded at opening, as today.
5. `docs/design-container.md`, "Opening without the exact bodies", has the table of who asks for a body before the design is shown.

## Unproven
- **Nothing was compiled, linted, or tested.** The queue on this machine refuses SolidCraft checks, lints, and tests; only `rustfmt` ran. Expect small compile fixes in CI, first in `stored.rs`.
- No time or memory was measured, on a phone or anywhere else.
- The drawing path was traced by reading. A pointer resting over the model can ask the kernel for a face, and that decodes the body under it.

## Still decodes
- A display quality other than Normal, the finer mesh of a part zoomed in on, a mirrored placement, and a part placed very far from the origin.
- A save of the design reads every body.
- A model another version saved is rebuilt behind the view, which decodes, as today.
- The unpacked body bytes stay in memory until every body read from them is decoded or dropped.
- Saving with finished meshes decodes each body once more, to make its summary.

## CLI script that shows it
Not run here.
```
solidcraft-cli exec --save box.sc --reference-meshes solid.box '{"length": 2, "width": 3, "height": 4}'
echo '[{"command": "doc.open", "params": {"path": "box.sc"}}]' > open.json
echo '[{"command": "doc.open", "params": {"path": "box.sc"}}, {"command": "inspect.measure", "params": {}}]' > measure.json
solidcraft-cli run open.json --results --profile
solidcraft-cli run measure.json --results --profile
```
`--profile` prints a table to stderr. The row `decode_native_body` should be missing in the first run and have a count of 1 in the second, where the volume is 24 and the area 52. If the first run shows the row, check that the design's own saved model was taken and not one the app kept from an earlier open.
