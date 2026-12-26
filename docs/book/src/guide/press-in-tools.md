# Press-in hardware tool designs

The command scripts in `examples/tools/press-in/` build four reusable Amalgamate tools:

| Script | Configuration rows |
|---|---|
| `nut.json` | M2, M2.5, M3, M4, M5, M6, M8 |
| `flush-nut.json` | M2.5, M3, M4, M5, M6 |
| `stud.json` | M3, M4, M5, M6, M8 |
| `blind-standoff.json` | M3, M4, M5 |

Run a script as an ordinary [command script](cli-reference.md), then save the resulting
design as a `.sc` file. Select the thread's configuration row and set `SheetThickness`
to match the plate. Studs and blind standoffs also have an `OverallLength` parameter:
this is the **overall length from the sheet's far face**, so a length L in a sheet of thickness t
projects L − t beyond the picked face. Length must exceed thickness. A blind standoff
must also be at least 6 mm long.

The tool's seat represents the picked face's centre. Its local Z points out of the sheet,
and the sheet lies below the seat, between Z = −t and Z = 0. Place tools at sketch points,
circle centres or joint origins. A click at an arbitrary point on a face is not a place.

Each tool's Amalgam Tag labels the mounting-hole cylinder **Remove** and the purchased
part **New**. Remove uses the catalogue's hole diameter and extends just beyond both sheet
faces (0.01 mm on each side). It cuts no pocket for a buried head. The part has the same
simple exact cylinders and bores as Press-in Hardware: nuts have a through bore, and the blind standoff's bore
opens at its free end. Nuts and flush nuts use the longest shank code permitted by the
thickness. A thickness with no permitted code cannot produce a part.

Threads are cosmetic and change no volume. Teeth and fillets are not drawn. The stud's
buried head and the standoff's buried hex head are omitted because they occupy displaced
sheet material; drawing them as separate material would create an overlap with the plate.
The tools represent the material in the mounting hole and outside the sheet.

Amalgamate currently refuses tools with New bodies. To cut holes with this version,
use a tag containing only Remove and name the plate in `remove_from`. Changes to a saved
tool do not change existing placements until **Update Links** runs.
