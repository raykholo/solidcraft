# Press-in hardware tool designs

The command scripts in `examples/tools/press-in/` build four reusable Amalgamate tools:

| Script | Configuration rows |
|---|---|
| `nut.json` | M2, M2.5, M3, M4, M5, M6, M8 |
| `flush-nut.json` | M2.5, M3, M4, M5, M6 |
| `stud.json` | M3, M4, M5, M6, M8 |
| `blind-standoff.json` | M3, M4, M5 |

Open **Amalgamate** and choose **Press-in nut**, **Press-in flush nut**, **Press-in stud**
or **Press-in blind standoff** under **Tool**. **From a file** still reads a saved tool design.
The built-in choices fill the path and Amalgam Tag. Select the thread's configuration row
and set `SheetThickness` to match the plate. When every Remove target is a sheet of the
same known thickness, the dialog fills this value until you type your own value. Studs and blind standoffs also have an `OverallLength` parameter:
this is the **overall length from the sheet's far face**, so a length L in a sheet of thickness t
projects L − t beyond the picked face. Length must exceed thickness. A blind standoff
must also be at least 6 mm long.

The tool's seat represents the picked face's centre. Its local Z points out of the sheet,
and the sheet lies below the seat, between Z = −t and Z = 0. Place tools at sketch points,
circle centres or joint origins. A click at an arbitrary point on a face is not a place.

Each tool's Amalgam Tag labels the mounting-hole cylinder **Remove** and the purchased
part **New**. Remove uses the catalogue's hole diameter and extends just beyond both sheet
faces (0.01 mm on each side). It cuts no pocket for a buried head. The part has the same
simple exact cylinders and bores described in the hardware catalogue: nuts have a through bore, and the blind standoff's bore
opens at its free end. Nuts and flush nuts use the longest shank code permitted by the
thickness. A thickness with no permitted code cannot produce a part.

Threads are cosmetic and change no volume. Teeth and fillets are not drawn. The stud's
buried head and the standoff's buried hex head are omitted because they occupy displaced
sheet material; drawing them as separate material would create an overlap with the plate.
The tools represent the material in the mounting hole and outside the sheet.

Amalgamate places both roles: name the sheet or solid plate in `remove_from` and
select the tool's thread row in `configuration`. Commands accept
`path: "builtin:press-in/nut"`, `"builtin:press-in/flush-nut"`, `"builtin:press-in/stud"`
or `"builtin:press-in/blind-standoff"`; `amalgam.inspect` accepts the same paths.
For example, two M3 placements of `builtin:press-in/nut` with
`parameters: {"SheetThickness": "2 mm"}` cut two mounting holes and place two nuts.
The nuts share one linked component named `nut (M3)` and one parts-list row with count 2.
`new: false` cuts the holes without placing the parts. In a sheet metal
body the hole is in the flat pattern too; the part itself is a component of its own, so
it is not in the sheet's volume, mass or flat pattern.

Changes to a saved tool or to a built-in tool in a newer app leave existing placements
alone until **Update Links** runs. Built-in tools require no file or folder permission;
their source is the app. A saved design retains its snapshot even in an app without that tool.
Update Links refreshes Remove and New together for every use of the same source, tag, row and
parameters. If a tool cannot be read or placed, its whole snapshot stays as it was and
the reply names the reason; other links still update. Select its New component, or use
`component.update_links {amalgams: [feature]}` to update just that tool. With no selection,
Update Links also refreshes tools placed without New bodies.

`amalgam.inspect {feature?}` lists the stored tool selection, targets, seeds, component
and occurrences, and whether its file has changed. A missing tool file is reported
without preventing inspection or rebuilding of the stored placements. For built-in tools,
`outdated` compares the compiled script text with the saved digest. A SheetThickness
that differs from a target sheet by more than the model tolerance warns on the feature;
it does not reject the placement. Catalogue checks also warn about thin sheet and
insufficient mounting-hole clearance from an edge, cut-out or bend.
