# Merge resolution for #38046

Resolved all 13 conflict regions in the four named files. Main's ordinary blend and its
feature-preserving retries run before the branch's carried-face fallback. No unrelated
refactoring or feature changes were made.

## Each conflict

### crates/kernel-solidcore/src/blend.rs

1. Kept the branch's `stands_on` implementation beside main's `thicken_both_sides`.
   Thickening retains main's `Traced` argument/result, history handling, and refusal of
   sheets whose pieces meet only at a vertex. The old `Body` signature was not restored.

### solidcore/crates/solidcore-blend/src/blend/band_islands.rs

1. Fields: kept main's `around`, `bores`, `brim`, and `fills`, plus the branch's private
   support normal `up` for `over()`. The branch's separate `ring` flag is unnecessary:
   main's `around()` already excludes far faces with holes.
2. Probe helpers: kept main's `AROUND_STEP`, `MOST_AROUND`, and `around()` unchanged,
   including its boundary/stepped-in probe pairs, and retained `bored()` and `beside_wall()`.
   The branch's older duplicate `around()` was removed.
3. Probe construction: kept main's highest-face selection, bore/brim calculation,
   cancellation handling, and `around()` call. Did not restore `ring` calculation.
4. Initializer: retained all main fields, the branch's rim samples, and `up`.

### solidcore/crates/solidcore-ops/src/blend/band_features.rs

1. Imports: combined `Cell` and `RefCell`; retained main's expanded imports without the
   branch's duplicate imports.
2. Helpers: retained both independent scopes, `with_bores_unread` and `with_lost_bosses`,
   and main's shared watcher, bore checks, chamfer support, and repair helpers.
3. Documentation: retained main's descriptions of boss repair, bored-boss retries, chamfers,
   and change detection; added the carried-face loss-reporting exception.
4. Watch condition: kept main's `all_concave || chamfer_fill` and added `|| told()`.
   Outside the branch's explicit retry scope the condition is exactly main's. Inside that
   scope, lost pieces must be reported even when the ordinary operation could not repair
   them. Main's shared `watch()` remains responsible for classifying every probe.
5. Copy/round sequence: kept main's `seen != searched` guard before building the round;
   discarded the branch's older inline classification loop.
6. Loss resolution/install sequence: kept main's `resolve_lost()` call and atomic install.
   The branch's loss reporting is fitted into that shared resolver, only while its scope is
   active. Outside the scope main's refusal, retry, union repair, volume checks, and result
   contract remain unchanged. Scoped retries report whole/piece losses and covered bosses;
   holes still refuse, except bores explicitly left to main's finished-body check.

### solidcore/crates/solidcore-ops/src/blend/carry_on.rs

1. Helper insertion: retained the branch's `blend_carried` and all main helpers, including
   region bounds, plane spans, `Joined`, and `either_way`. `blend_carried` first calls the
   ordinary blend without a loss scope. This preserves main's successful feature repairs;
   only a refusal reaches the branch's reporting retry and then its conditional let-go retry.
   Whole bosses may be let go only with level rims over openings; piece losses require level
   rims; covered bosses retain the branch's `over_bosses` check.
2. Fallback restructuring: kept main's `cut_aside`, `within`, `with_past_edge`, and prism-only
   retry. Moved the branch's `lacking` guard into the `with_past_edge` fallback immediately
   before `blended_within`. A rounded body missing a boss cannot be used directly to build
   the result, but main's alternative route that joins only the kept fill remains available.
   Main's path and order are unchanged when `lacking` is false.

## Compatibility beyond markers

- Main's `Watched`/`Watch` and `Part::{Whole, Piece, Bore}` replace the branch's old tuples.
  The watcher now retains its islands and records their indices so the scoped caller can
  recover exact rim samples without duplicating main's classification logic. Brim pairs
  are copied while borrowing those islands. Lookups use checked access.
- `Part::Bore` also represents a round left open over a bored boss, where the watched kind
  can still be `Boss`. The scoped resolver explicitly excludes that variant from boss
  let-go handling. It is ignored only under main's `with_bores_unread`, otherwise refused.
- Main's `around()` now interleaves boundary points and stepped-in probes. The branch's
  `BandIsland::over()` reflects only the stepped-in members, keeping its original meaning
  and leaving main's boundary probes unchanged. Main already supplies the broader rim
  watching and tube exclusion that overlap the branch's additions; no duplicate is kept.
- Main already restores lost solid-boss pieces in `band_features::resolve_lost()` through
  `give_back()`, and retries bored bosses through `with_features_kept_in_fills`. These
  supersede the branch's special handling wherever main succeeds and are attempted first.
- Main moved `Body::point_on_face` and `point_within_face_outline` to `with_body_rays` and
  the `BrepEdit` query entry points. Ported the branch's `Body::any_on_faces` to
  `with_body_rays` and `point_on_face_edit`, reborrowing the edit for each point. This
  follows main's lazy-edit/rollback and ray-cache handling rather than the ancestor's path.
- Main has two additional `CarryOnOps` test implementations: `RimRecipeOps` in
  `solidcore-ops/tests/blend.rs` and `Steps` in `tests/tangent_rollover.rs`. Both now implement
  the branch's required `stands_on` method with the same argument refusal used for their
  unsupported operations. Without these implementations their test targets would not compile.
- Checked the branch's `in_plane`, `any_on_faces`, adapter calls, carried-loop inputs,
  `Session::settle_recheck`, saved-model callback, and test helpers against present source.
  Main's `CarriedFace` variants/fields, bore/leaning-hole handling, feature checks, and
  history paths remain in place. No further signature adaptation was needed.
- The engine regression tests, saved design fixture, result-version entry, `in_plane`, and
  measurement regression test are retained. No new display text or message-catalog entry
  was added; existing main diagnostics remain unchanged.

## Checks and limits

- `git diff --check`: passed.
- Worktree scan for conflict-marker lines: no matches. The pre-existing literal marker
  string in a CLI test is test data, not an unresolved conflict.
- Static test-declaration comparison: all main tests and all tests added by this branch
  since ancestor `74a97b54eaba` remain in the affected source/test files. Ten older ancestor
  test names were already absent from main/the supplied merge; this resolution does not
  reintroduce tests that main removed or renamed. No tests were removed by this change.
- Compilation, tests, rustfmt, and clippy were not run, as required by the brief. Runtime
  geometry, saved-model rebuild results, formatting, and pedantic lint acceptance remain
  unverified. No claim of a successful build is made.
- The referenced `.agents/skills` files are missing in this worktree; supplied instructions
  and the available repository contribution rules were used.
- No network requests or URL fetches. URLs fetched: none.
- Changes are left unstaged for the lane's commit/publish process. No git metadata was
  written, and no commit, push, or further merge was performed here.
