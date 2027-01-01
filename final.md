# Merge resolution for #30440

Resolved all eight conflict blocks in the seven listed files. The comparison main is
`HEAD^2` (`00b39ba447aa`); the common ancestor recorded in the conflicts is
`7071492abe6d`. Changes remain unstaged for the lane's single follow-up commit.

## Conflicts

- `crates/engine/src/cmd/component_relink_tests.rs`: retained the branch's three ZIP
  link-lifetime, external-link and confinement tests and main's test for links whose
  bodies a later feature removes. Neither test set replaces the other.
- `crates/engine/src/cmd/file.rs`: retained main's `import::file_stem_name`,
  `RunsOn::for_new_designs().run`, `Session::new_design`, mutable import reply,
  import-check warnings, unlocked-component handling and design-unit application.
  Fitted the branch's KiCad `keep_link` argument into that implementation. Its value
  is `archive_source != Some(true)`: an ordinary board still keeps its link exactly
  as main does; a board extracted from an archive does not acquire a persistent
  source link to its temporary file. Main's KiCad, STEP, then mesh/exact-USD order
  remains unchanged. The obsolete branch construction and duplicate USD branch
  were discarded.
- `crates/engine/src/lib.rs`: retained main's complete row-check preservation,
  refused-command rebuild retry, cancellation and error-restoration sequence.
  Added the archive scope inside main's `run` closure instead of retaining the
  branch's early return. Every attempt, including a retry, therefore reads retained
  archive resources without skipping main's bookkeeping. Ordinary sessions take
  the same command path as main, and browser builds retain the existing cfg split.
- `crates/engine/tests/unit/schema/file_tests.rs`: kept both `design_units` from
  main and `entry` from the branch, in sorted key order.
- `crates/io/src/lib.rs`: kept main's `NativeHistory`, `NativeSketches` and dialog
  helper re-exports, followed by the branch's `open_zip` module declaration.
- `crates/ui-egui/src/file_load.rs`, helper conflict: retained `stage_zip_request`
  alongside main's `unlock_option` and `opens_unlocked`; they serve different steps.
- `crates/ui-egui/src/file_load.rs`, browser open conflict: main's
  `linked_name.take()` choice between `open_linked_path_with` and `open_path_with`
  runs first. After either succeeds, the branch retains archive staging and clears
  its temporary save path. Main's edit-in-place attachment and unlocked-assembly
  notification remain after the open. A failed open retains neither new staging
  nor a replacement path.
- `crates/ui-egui/src/mesh_units.rs`: retained main's grouped `Picked`/`answered`
  handling and its `None if !closed` versus cancellation match. Added ZIP-option
  cleanup to main's cancellation arm. The old extra Cancel/closed/wildcard arms
  would be unreachable and would lose main's notification that a grouped question
  was cancelled; they were not restored.

## Review beyond conflict markers

Reviewed all 15 branch files listed by `git diff HEAD^2 HEAD --stat`, including
already joined code, against the current source and main's changes since the
ancestor. Two further compatibility adjustments were necessary, both in
`crates/ui-egui/src/file_load.rs`:

1. Main added `new_design_units` for the preferred units of newly imported designs
   (#43384), with `becomes_a_new_design` and importer-plugin checks. A desktop ZIP
   request still names its outer archive until the engine opens its selected
   entry. These checks now inspect the selected `entry` name for a ZIP, including
   the path supplied to `runs_plugin_importer`. Otherwise a supported foreign file
   inside a ZIP would miss main's new unit preference. Explicit options, program
   callers, split output and ordinary paths retain main's rules.
2. Main added `unlock_option` and `opens_unlocked` for opening assemblies unlocked
   (#25335). Its file-kind predicate likewise now uses the selected entry name for
   a ZIP, so an archived assembly follows the same preference as a directly opened
   assembly. Main's exclusions for boards, inserts and program callers are kept.

Other reviewed integration points needed no further edits:

- All explicit `Session` initializers carry `archive_staging`; scratch copies and
  the lightweight link-inspection copy retain its ownership. `Request`'s explicit
  constructors initialize it while preserving main's newer request fields and
  `Kind` variants. ZIP option handoff keeps the original request object.
- The existing ZIP exclusion fits main's restructured `OpenSteps::read_on`; it
  does not replace the new kernel-settlement machinery or its signatures.
- Main's format registry now delegates extension interpretation through
  `cad_extension`, covering versioned Creo and GZip STEP names. The archive's
  existing `formats::import_for_path` call uses that implementation already;
  no older extension table or detection order was restored.
- Main's newer schema fields, including `design_units`, `unlocked`, `body_index`
  and `svg_placement`, remain intact. The archive engine route forwards the
  selected file's parameters to main's open implementation.
- The picker uses the current `Window`/`list_picker` signatures. Its checked
  `tr!` calls and `assets/locales/pending/open-zip.json` already match main's
  message-catalog form; the pending IDs are not duplicates in the English catalog.
- Main has gained an encrypted-entry refusal in `crates/io/src/safe_zip.rs`
  (`Error::Encrypted` and `read`), and exposes `Names` for checked path collisions.
  Those overlap parts of archive validation, but do not implement supported-file
  selection, nested archive handling or the open picker. They remain unchanged;
  no validator refactoring was included in this merge resolution.

## Checks and limits

- Whole-worktree source/text scan: no conflict markers remain (excluding git
  metadata and ignored lane files).
- `git diff --check`: passed.
- Static function-name comparison: every main function name in the affected test
  areas remains, and every branch ZIP test name remains. Test bodies on both
  sides of the test-only conflict were kept.
- Read the current local command, session-copy, registry, import-dialog, staging,
  VFS, schema and UI-kit interfaces used by the integration. No dependency source
  was fetched or inspected outside this worktree.
- Compilation, tests, rustfmt and clippy were not run, as the brief forbids them.
  Native/browser compilation, runtime archive opening and cancellation, and
  pedantic lint acceptance still require CI validation. Third-party ZIP API use
  was not compiler-verified.
- The referenced `.agents/skills/` files are absent from this worktree. Used the
  supplied AGENTS.md instructions and local CONTRIBUTING.md instead.
- No network requests, commits, pushes or further merges were performed. The
  lane runner will create the requested commit from the unstaged edits and
  `COMMIT_MSG.txt`.
- URLs fetched: none.
