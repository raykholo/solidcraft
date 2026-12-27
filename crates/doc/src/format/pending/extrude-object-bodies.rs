//! Extrude's extent may save `to_body` and `from_body`: the part whose face the corresponding
//! To or From Object point names. An older design has neither and keeps its existing face
//! choice. The last release opens a design carrying this change with a newer-format warning
//! and preserves the fields it cannot read (`crate::newer_file`). No upgrade is needed.
