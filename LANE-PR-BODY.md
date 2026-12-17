# Sheet metal: refuse unsuppressing an extrude that a later cut would lose

A sheet metal body rebuilds itself from its sheet metal features, so a joined extrude suppressed while a cut is added to the sheet is lost by that cut when the extrude comes back. Unsuppressing used to succeed, leave the extrude listed as active, and report only a warning on the cut.

Unsuppressing now checks, as adding a feature already does (#18292), whether a later feature would drop what the returning feature changed. If so, the command is refused, names both features, and leaves the design as it was.

The regression test is in `sheet_tests.rs` and follows the report's steps: flanged sheet, joined extrude, suppress, circle cut, unsuppress.

Changes a default: no
