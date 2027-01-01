# Status: blocked before product changes

The mandatory repository skills are missing from this worktree:
`.agents/skills/solidcraft-contributing/SKILL.md`,
`.agents/skills/solidcraft-layers/SKILL.md`,
`.agents/skills/solidcraft-crash-safety/SKILL.md`, and
`.agents/skills/solidcraft-tests/SKILL.md`.
A worktree-only search, including hidden files, found no SKILL.md replacements.
The session's skill instructions require stopping when a necessary skill cannot
be found. No source or test changes were made. Restore the repository guidance
in this worktree to unblock implementation.

## Partial reader inventory

These are source locations inspected, not a completed saved-model-open call-path
audit. In particular, window, validation, and body-count consumers remain to be
traced before choosing a representation.

| Reader | Location | Required follow-up |
| --- | --- | --- |
| STEP hydration and UTF-8 checking | crates/io/src/design.rs:2380 | Validate at open, retain checked source and text digest rather than Arc<str>. |
| Records hydration, aggregate body limit, newer-file checking | crates/io/src/design.rs:2442; crates/io/src/design.rs:2454 | Parse one unique part at a time; retain body count and canonical digests, then release parsed records. |
| Newer records round trip | crates/io/src/design.rs:2341; crates/io/src/design.rs:2492 | Preserve existing unknown-field handling and error messages; do not defer validation. |
| Import fingerprint digests | crates/doc/src/eval.rs:7267; crates/doc/src/eval.rs:7368 | Compute existing hashes during checking and retain them. STEP hashes and records hashes are distinct contracts. |
| Canonical records digest | crates/kernel-solidcore/src/step_in/records.rs:29 | Keep hash, canonical byte length, and SHA-256 computed during validation; raw JSON SHA-256 is not a substitute. |
| Linked-source digest | crates/engine/src/cmd/component_link.rs:2237; crates/engine/src/cmd/component_link.rs:2268 | Composite digest includes STEP bytes as well as the records hash and length; establish its open-time reachability and preserve its exact hashing contract. |
| Linked face numbering digest | crates/doc/src/linked_face_numbers.rs:50 | Expose retained canonical records SHA-256 or STEP payload digest. |
| Route source digest | crates/doc/src/routes.rs:280 | Expose retained canonical records SHA-256 without dereferencing records. |
| Save | crates/io/src/design.rs:616 | Currently reads STEP bytes and serializes records. Unread saving must preserve canonical serialization and existing part names, including edited documents. |
| Shared records dereference | crates/kernel-api/src/import_records.rs:170 | Infallible Deref cannot expose a later allocation/decode error. A fallible access API and caller audit are needed; do not put a fallible decoder behind Deref. |

This inventory does not establish a format blocker. It also does not establish
that every open-time consumer can avoid decoding. No size threshold has been
selected or measured. No result-version changes are proposed.

## Verification

Only source and file-list reads were performed. No compilation, tests, CLI
scripts, generators, network requests, or memory measurements were run, as the
brief forbids execution. No CLI script demonstrating the requested improvement
was added: there is no implementation to demonstrate.

All product requirements and regression tests remain unimplemented, including
zero post-validation reads on open, shared once-only decoding, clone sharing,
unread byte-identical saves, all existing refusals, sequential validation peak,
and browser behavior without thread waits. These require implementation and CI
validation after the missing instructions are restored.

URLs fetched: none.
