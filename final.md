Resolved the conflict in offset_geometry_creation.rs. Main still used UV intersection parameters here, so the parameter mismatch was not already addressed by that path. Kept main’s crossing-edge exclusion. Nonanalytic mates keep main’s UV construction; analytic mates use the offset-surface trace intersected with the spatial mate. Each path constructs once, with no failure retry.

Retained the three tests in crates/engine/tests/shell_regressions.rs and the offset family note in crates/kernel/src/result_versions/pending/offset-tangent-trim-in-space.txt (both already in the supplied commit, sparse in this checkout). Reviewed the corner derivation: subtracting the side/chamfer equations gives N z = d+w(M-N); scaling the circular section by L gives the elliptical corner loss and its integrated volume bounds. Reflection permutes the six corners. The 2 mm cutoff exceeds the chamfer rise for both tested walls; 0.281 mm is below either wall. The reported 5678.337 mm³ is not used as an exact oracle.

Unproven: compilation, formatting, clippy, the three regression outcomes, the reported volume, and preservation of all other supported analytic-mate cases. No builds or tests were run, as required. Signature review and git diff --check were performed; the latter passed.

CLI reproduction: solidcraft-cli run .lane/rounded-chamfer-shell.json. This lane-local JSON script retains every command and decimal pick from .lane/ISSUE.md; it has not been executed. The issue also contains the complete script.

No URLs fetched. Changes are left unstaged for the lane publisher; no commit or push was attempted, per the standing lane instructions.
