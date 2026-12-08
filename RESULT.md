# #18919 result

PR (draft): https://github.com/tangency-labs/solidcraft/pull/28433
"solidcore: knife edges always round, while a sheet's edge or a closed face's seam stays a degenerate corner"
Branch: raykholo:solidcore-retire-knife-edge-rounds, on main c135bd7709.

## What it is
Takeover of j4py's lapsed draft #20876 (https://github.com/tangency-labs/solidcraft/pull/20876; claim lapsed,
last push 2026-11-22). Their 3 commits cherry-picked with authorship kept (AI trailer stripped per lane
rules), conflicts resolved by hand against today's main:
- blend code moved to `solidcore-blend`, `topology/edge.rs` to `solidcore-kernel`;
- `edgeuse_orientations` on main now builds typed `TraceFailure::EdgeFacesTangent` errors: deleted as the PR intended;
- `phrase_sites.rs` pin list is gone (pins are files, none exist for these files): no pin change needed;
- `plan/upstream-issues/` left the tree (#25258): the WR-570 addendum doc is dropped;
- 4 test flag lists: only the `fillet_knife_edge_rounds` line removed from main's (shorter) lists.

## What is proved
- The issue's question is answered (in #20876, measured): the flag alone moves 42 golden rows; all 42 are the two
  face uses of one face (33 sheet edges, 9 closed-face seams), neither a cusp. The `one_face` correction keeps
  them degenerate, so goldens stay byte-identical, and the flag can retire.
- On this port: nothing built or run locally. cargo is blocked on this host and buildq refuses this worktree
  path (`not a worktree under ~/Documents/GitHub`). Import paths and APIs the tests use were checked by hand
  against current main.

## What's left
- CI on #28433: the `CI` workflow skips draft PRs (`.github/workflows/ci.yml:157`), so it ran as `skipped`;
  only Triage (passed), Claim and PR checks ran. The real run needs the PR marked ready (not allowed in
  this lane) or a buildq run from a worktree under ~/Documents/GitHub. It must show: build + clippy,
  goldens `blend.fillet_corner_p1`/`p3` unchanged, the kernel_cases rig, and the solidcore tests.
- A note on #20876 linking the new PR (takeover skill step); lane rules forbid public comments, so not posted.
- COMMIT_MSG.txt / LANE-PR-BODY.md in the worktree (untracked).
