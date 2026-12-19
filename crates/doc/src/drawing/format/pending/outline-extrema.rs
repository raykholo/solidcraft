//! Saves drawing outline extrema as a named face, a design-frame direction, and a maximum
//! or minimum side for each end. Older drawings keep their existing dimension meanings.
//! The last release warns about the newer drawing format, opens what it can read, and
//! preserves the dimensions it cannot read when saving (see `crate::newer_file`).
