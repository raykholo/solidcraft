# What raykholo/solidcraft3000 has to change

Read at commit `e9d54b3`. All line numbers are in `.github/workflows/pages.yml`, unless a file is named.

1. **Lines 106 to 122: how the edition is applied.** `git cherry-pick "$base..$branch_tip"` stops at the first merge commit,
   and this branch has two. Even before that, it would replay every old commit onto the new release. Replace lines 106 to 122
   with this (the rest of that `if` stays):

   ```bash
   # The SolidCraft release the branch stands on. It can be built as it is on that release.
   on=$(git describe --tags --abbrev=0 --match 'v[0-9]*' --exclude '*-*' "$branch_tip")
   apply() {
     if [ "$on" = "$TAG" ]; then git checkout -q --detach "$branch_tip"; return; fi
     # Any other release gets the edition's whole change as one patch.
     git diff --binary "$on" "$branch_tip" > "$RUNNER_TEMP/edition.patch" && git apply --3way "$RUNNER_TEMP/edition.patch"
   }
   if ! apply; then
     git reset -q --hard
     failed=true
     if [ "$BRANCH" = sc3000 ] && git checkout -q --detach "$branch_tip"; then
       built_tag=$on
       fallback=true
       failed=false
       echo "::warning::SolidCraft 3000 does not apply to $TAG; building on $on, the release it stands on"
     fi
   ```

2. **Lines 4 and 5, 126, 133, and 145: the comments and messages.** They say "cherry-pick", "falls back to the live tag",
   "building on `${LIVE}`", and "rebase". It's now one patch, the fallback is the release the branch stands on
   (`$built_tag`), and the branch needs a merge, not a rebase. `LIVE` in line 98 is then unused.
3. **Lines 46 to 48: the held releases.** v0.62.0 and v0.63.0 are older than the branch, so `HELD_RELEASES` can be `""`.
   If only v0.70.0 is wanted, hold v0.71.0 there and use commit `efa05f60099` of this branch.
4. **After line 225: a new step, for offline use.** Trunk lists each file's checksum during the build. The note, the preview tags,
   `og.png`, and `sc3000-release.txt` change the folder after that, so the browser refuses the page and keeps nothing:

   ```yaml
      - name: List the finished files, so the app also starts offline
        if: steps.release.outputs.skip != 'true'
        run: cargo xtask web-offline dist/web
   ```
5. **Line 101: the branch.** `sc3000` stays the default. To try this branch first, start the workflow with
   `branch: wip/sc3000-on-0700` and `deploy: false`. With any other branch name, a failed apply stops the run.

`README.md` lines 14 to 18 stay true. `site/preview.py` and the browser checks in `site/tests` name no version.
