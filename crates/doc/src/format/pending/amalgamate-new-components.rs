//! Amalgamate tools keep `new` (boolean, missing means true). New bodies are embedded in a
//! normal linked Import component. `amalgam_new`, keyed by component id, keeps the tool snapshot
//! and owner-feature/seed-name/occurrence-id maps so placements survive edits, undo and reopening
//! without the tool file; deleting an owner can still remove its occurrences. Missing means no
//! managed New definitions: older designs rebuild unchanged. These partial links always retain
//! their bodies even when saving without linked bodies. The last release warns about this newer
//! format and preserves the fields it cannot read.
