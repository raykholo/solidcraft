# RESULT: #21890 item 11

PR (draft): https://github.com/tangency-labs/solidcraft/pull/28430

## What changed
- `TopologyFailure::RayHitsAtStart` (shell classification) was an exact duplicate of
  `HitAtRayStart` (B-rep classification): same test, same tolerance, class `failed`, `SM_ERR`.
- `topology/shell.rs` now returns `HitAtRayStart { distance, tolerance }`; `RayHitsAtStart` is
  removed from the enum, the doc table, both match arms, Display and the two test tables.

## What is proved
- No other reference to `RayHitsAtStart` or its message text anywhere in the repo (git grep).
- Not built locally: buildq refuses this worktree path (not under ~/Documents/GitHub) and cargo is
  blocked on this host. CI on the PR is the build and test run.

## What is left
- Items 5, 13, 17-20, 29, 32 (class changes) wait for #21883 per the issue.
- All other checklist items remain open; none is claimed by an open PR.
