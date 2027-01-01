# Merge resolution

Resolved the four marked files against main (second parent of the supplied merge).
Main's construction choices and attempt order remain first. The branch still prevents a retry
from keeping work on a body another call changed. No geometry, UI text, dependencies or settings
were added. Line numbers below identify the original conflict blocks, before resolution.

## Conflicts in blend.rs

| Original line | Resolution |
| --- | --- |
| 1793 | Keep main's end-rim and joint-side retries and joint bookkeeping. Add the body parameter and hold the entire sequence to one body. An untrimmed retry also stops on ChangedMeanwhile. |
| 5583 | Keep main's past-flat and mitre-fill planning and body/order substitution. Capture the edit count after that substitution, for the body actually blended. |
| 5789 | Keep main's sized-cut attempt before the half-space cut, including the new mitred argument. Hold both fallback operations to the captured count. |
| 7401 | Keep main's wall-refusal wrapper and extracted tight_then_looser, adding a body argument and an enclosing unchanged-body expectation. |
| 7434 | Keep main's First(ShortPiece::None), saved state, and ends_the_work condition. The enclosing expectation supplies the branch's guard. |
| 7450 | Keep main's Finer, AsItIs, Looser order and their exact eligibility conditions and refusal bookkeeping. All run under the expectation; do not restore the branch's older looser-only implementation. |
| 7541 | Keep main's every_way closure and parameters. Wrap its blend_routes call in on_one_body and use the guarded seam-joining helper. |
| 7578 | Keep main's every_way early return. |
| 7586 | Keep main's pole-repositioning retry and SecondRun mechanism; insert the branch's guarded seam helper separately. |
| 7647 | Keep main's pole retry and picked-end validation. The branch's seam helper has its own unchanged-body guard. |
| 7695 | Keep main's builds_at, SecondRun, and picked_ends definitions. Adapt or_split_at_crossings to take a body and return a generic Result, retaining its existing branch guard. |
| 10383 | Keep main's snapshot, touching groups, and both-orders decision. This reads a private snapshot, not the live body's edge lists. |
| 10498 | Keep main's comparison of both turn orders, volume check, speck comparison, and fuel handling. Main installs the selected result through its existing checked path. |
| 10940 | Keep main's copy_seen versus seen validation. |
| 11578 | Keep main's immutable read_body for native_places; it already avoids counting this question as an edit. |
| 11648 | Keep main's off_seams_for_turns path instead of restoring native-place setup. Propagate ChangedMeanwhile alongside cancellation and fuel exhaustion. |
| 11694 | Keep main's in_turns_noting on the prepared body and installation against off.seen. |
| 11718 | Keep main's note_turns_ended refusal bookkeeping and all three stop errors. |
| 11896 | Keep main's side-size off_seams_for_turns preparation. Propagate ChangedMeanwhile as a stop. |
| 11914 | Keep main's turned_over_second preparation instead of restoring the branch's first-face lookup. |
| 11985 | Keep main's in_turns_noting and checked installation against off.seen. |
| 12005 | Keep main's note_turns_ended bookkeeping and all stop errors. |
| 12945 | Keep main's kept-at-joint tracking, whole_blend closure, riding mode, and joint-side settings. Propagate ChangedMeanwhile immediately from the whole-edge retry. |
| 13045 | Keep main's joint-side-aware untrimmed attempt and larger-fit comparison. A ChangedMeanwhile error cannot trigger the untrimmed retry. |
| 18264 | Keep main's outer trace-end closing retry and inner conic construction. Pass body to the guarded ConcaveTrim helper. |
| 18544 | Keep main's executives, wall-refusal wrapper, sized-cut path, and band-feature handling. Capture edits before these attempts. |
| 18605 | Keep main's new mitred argument in the final cut and guard that cut with the captured count. |
| 18745 | Keep main's Trial parameter and trial/proof sequence; wrap chamfer_sides_once in on_one_body. |
| 19299 | Keep main's stationwise open-chain handling and trial state. Pass body to ConcaveTrim. |
| 19866 | Keep main's multiple chains, run-on/proof controls, curved-side detection, point_rides field, smooth-law checks, and rim-reach wrapper. Pass body to ConcaveTrim. |
| 20841 | Keep main's run-on and rim-reach wrappers and current variable-round implementation. Pass body to ConcaveTrim. |

The condition choices preserve main's successes: main alone decides when a finer tolerance,
other turn order, sized cut, joint side, or run-on is attempted. ChangedMeanwhile is terminal,
like cancellation and exhausted fuel; choosing another construction cannot repair stale picks.
The unchanged-body guards surround main's sequences rather than replacing or reordering them.

## Other marked files

- `blend/round_into_wall.rs:872`: keep main's initial immutable read of joined runs and its
  subsequent processing, instead of restoring the older mutable-question implementation.
- `blend/tests.rs:665`: concatenate both test groups. Every named test from each parent remains,
  with no duplicate test names.
- `session.rs:2568`: keep main's generic answer capture and erased with_body dispatcher.
  Implement ask_body using main's read_held rather than restoring the old generic run_on path.
- `session.rs:2627`: keep main's run_with_erased transaction, ends-elsewhere refusal, rollback,
  log restoration, and checked commit unchanged. Questions use the separate guarded read helper.

## Compatibility checks beyond markers

Reviewed the five branch files identified by `git diff HEAD^2 HEAD --stat`, the branch's original
ancestor diff, and their resulting differences from main.

- Main already supplies the non-mutating read facility in `session::read_body` / `read_held`.
  `native_places` and `separate_square_runs` use it directly. The branch's ask_body now takes an
  immutable B-rep and delegates to read_held, checking the standing expectation under the same
  guard. Its full-round reader's `full_round_shorts_on` signature takes `&Brep`; the branch's
  nested-retry test retains its stale-question assertion. No second mutable transaction engine
  is needed.
- Main added `round_into_wall::blend_into_walls` use of `Body::take_from`. The branch had removed
  that method without a marker. Retain main's method verbatim for that existing private-copy
  workflow; all branch checked-installation paths retain take_from_unchanged.
- Main added the chord-as-ball tolerance call in `chords_as_balls`: supply `&copy`, the body that
  call actually blends, to the changed tolerance-helper signature.
- Main's variable fillet implementations now run through `fillet_variable_chains_once` and
  `fillet_variable_once`. Both call the body-aware ConcaveTrim helper in their current wrappers;
  no old function, Pass initializer, or parameter list was restored.
- Main's chamfer_sides_once now receives a Trial, and cut_where_refused receives mitred. Both
  signatures and arguments are retained in the guarded calls.
- Reviewed every expecting_unchanged call in solidcore-ops against its branch Result-returning
  signature, including main's pole, trial, one-offset, and variable-run-on retries. They return
  Results. The existing boolean installation test already wraps its answer in Ok.
- Main already guards the changed-body installations for crossing turns, rim-before-foot turns,
  off-seam turns, and pole retries; retain those implementations instead of restoring the older
  branch implementations.
- No new user-facing text is introduced, so no catalog or tr! conversion is required.

## Verification and limits

- `git diff --check`: passed.
- Source inspection: no conflict markers remain in the four affected Rust files. A repository
  marker search found ordinary separator lines in license text; those were left untouched.
- Compared test declarations in blend/tests.rs and body.rs against both parents: none missing,
  none duplicated. No tests were executed.
- Read the relevant immutable-read, transaction, installation, tolerance, turn, chamfer, and
  variable-round signatures. No new floating-point geometry or unchecked failure calls added.
- Compilation, rustfmt, pedantic clippy, tests, and runtime concurrency/geometry behavior were
  not checked: the brief prohibits running them. CI still needs to perform those checks.
- No network requests made; URLs fetched: none.
- Changes remain unstaged for the lane publisher. No commit, push, or additional merge performed,
  as required by the lane instructions; COMMIT_MSG.txt supplies the single commit's message.
