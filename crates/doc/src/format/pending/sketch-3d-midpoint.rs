//! Saves midpoint constraints between a 3D line and a point. Older designs have no such
//! constraints and need no migration. The last release opens these designs with a warning
//! and preserves data it cannot read through `newer_file`.
