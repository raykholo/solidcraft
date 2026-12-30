//! Lines that say what the last way of cutting beside a cylinder again does (#39486). For looking
//! into a refused cut only: this module and its calls are one commit, to be dropped.
//!
//! Upstream: none.
//!
//! | Rust | Upstream |
//! |------|----------|
//! | `on`, `line` | none |
//!
//! Deviations: no upstream counterpart. No recursion.

use crate::kernel::Kernel;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most lines a process prints.
const MOST_LINES: usize = 140;

static PRINTED: AtomicUsize = AtomicUsize::new(0);

/// Whether a line would be printed: in the third way only, and until there were enough.
pub(crate) fn on(k: &Kernel) -> bool {
    k.contact_readings()
        .cylinder_boundaries()
        .are_apart_from_rims()
        && PRINTED.load(Ordering::Relaxed) < MOST_LINES
}

/// Prints one line.
#[allow(clippy::print_stderr)]
pub(crate) fn line(text: std::fmt::Arguments<'_>) {
    if PRINTED.fetch_add(1, Ordering::Relaxed) < MOST_LINES {
        eprintln!("PROBE {text}");
    }
}
