Resolved the surface_extend.rs conflict on today's main. Main still excludes the closing gap in up_to and does not already solve the issue. Its landing-sheet cap and search remain intact. The added direct construction is restricted to one natural cylindrical side, an axis-parallel plane, no landing sheet, and a first crossing in the last 0.1% of the open turn. Earlier crossings keep main's construction. No failed construction is retried using the new path.

Retained the solidcore analytic crossing calculation, solidcore-ops adapter, tests in the existing area files, and the single offset-family result note. The test chord has normal at the midpoint of its two crossing angles and offset 20*cos(half their separation). Area is radius*height*angle = 800*359.865*pi/180 = 5024.66329015 square millimeters; the extension travels 359.865-90 degrees. The neighboring crossing travels 269.46/270 = 99.8% of the open turn and stays on main's path; the issue travels 269.865/270 = 99.95%. Mirror and UV exchange do not change these magnitudes.

Static review: inspected the touched functions and today's continued, up_to, whole_box_side, step_rows, circle intersector, and room-to-a-turn signatures. No conflict markers remain in the conflicted file. git diff --check passed. No probes or trace output were added.

Unproven: compilation, formatting, clippy, and all runtime assertions. No builds or tests were run, as required. The diagnostic CLI script is .lane/reproduce.sh (invoke with sh); it requests only the targeted application regression through buildq. Solidcore unit regressions and broader compatibility remain for CI.

LANE-PR-BODY.md contains the pull request text. Changes remain unstaged for the lane publisher; committing and pushing are reserved to that publisher by the standing instructions.

Fetched URLs: none. The issue's linked pull request was not fetched.
