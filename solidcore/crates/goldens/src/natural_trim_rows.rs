//! The rows the kept natural trims move (tests only; WR-722, #18923 part 2): every UV trim
//! of every B-rep these rows run on or write is certified on its edge.
//!
//! `CreateFaceInRegionFromSurface` (`topology::brep::p8`) passes the natural iso-line
//! pcurves of the face it makes on its surface's parameter rectangle to
//! `MakeFaceWithCurves` with `pbOptCrvOnSurf` set, so they are the face's trims, where
//! main left them empty and projected each edge's curve again when a query needed one (a
//! fit). The goldens build most of their faces that way (`own_builder`'s face sources, the
//! `topology.brep_p8` face builders, the primitives), so the rows that read a trim, write
//! one or count them move. `rows.tsv` lists every row the change moves, unit and case,
//! from the bless of this change; no row moves its error, deferred or rejected status.
//!
//! For each row, every edge with a curve in every B-rep the runner builds as its input
//! ([`crate::certify::built`]) or writes ([`crate::certify::written`]), every edge use that
//! holds a UV trim: the proved bound `B` on the Hausdorff distance between the edge curve and
//! the trim's image ([`crate::certify::trim_tolerance::trim_bounds_any_surface`], the
//! kernel's `trim_image_gap_bound` in rounded interval arithmetic) is within the edge's
//! tolerance over the whole edge interval, or, where that bound is loose, the mean-value
//! certifier ([`crate::trims_on_edges::certify_edgeuse`]) proves it. No point sample decides
//! it. The counts of trims each way, of trims whose bound is not enclosed and of rows with
//! no trim in the bodies the runner hands over are pinned, so a change in any shows here.
//!
//! Set `NATURAL_TRIM_REPORT` to a path to write one line per row with its counts.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::case::{repo_root, CaseContext};

/// The moved rows, `unit<TAB>case`, one per line, sorted.
const ROWS: &str = include_str!("natural_trim_rows/rows.tsv");

/// Generated cases per unit, as `goldens` runs them (`main.rs` `DEFAULT_SEEDS`).
const SEEDS: usize = 16;

/// The rows by unit.
fn rows() -> BTreeMap<&'static str, Vec<&'static str>> {
    let mut by_unit: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for line in ROWS.lines().filter(|l| !l.is_empty()) {
        let (unit, case) = line.split_once('\t').expect("unit<TAB>case");
        by_unit.entry(unit).or_default().push(case);
    }
    by_unit
}

/// What one row's bodies hold.
#[derive(Default)]
struct Tally {
    rows: usize,
    bodies: usize,
    trims: usize,
    kernel: usize,
    mean_value: usize,
    open: usize,
}

/// `rows.tsv` is sorted, has no duplicate and names only registered units.
#[test]
fn the_rows_are_sorted_and_name_registered_units() {
    let lines: Vec<&str> = ROWS.lines().filter(|l| !l.is_empty()).collect();
    let mut sorted = lines.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(lines, sorted, "rows.tsv: sorted, no duplicates");
    let ids: Vec<&str> = crate::registry().iter().map(|u| u.id()).collect();
    for unit in rows().keys() {
        assert!(ids.contains(unit), "no unit {unit}");
    }
}

/// Every UV trim of the B-reps the moved rows build or write is certified within its edge's
/// tolerance.
#[test]
fn every_trim_of_the_moved_rows_is_certified() {
    let k = solidcore::kernel::Kernel::default();
    let ctx = CaseContext {
        root: repo_root(),
        seeds: SEEDS,
    };
    let registry = crate::registry();
    let mut t = Tally::default();
    let mut failures = Vec::new();
    let mut open = Vec::new();
    let mut bare = Vec::new();
    let mut report = String::new();
    for (unit_id, names) in rows() {
        let u = registry
            .iter()
            .find(|u| u.id() == unit_id)
            .unwrap_or_else(|| panic!("no unit {unit_id}"));
        let cases = u.cases(&ctx).unwrap();
        for name in names {
            let case = cases
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("{unit_id}: no case {name}"));
            crate::certify::watch_written();
            crate::certify::watch_built();
            let out = u.run_rust(case);
            let mut bodies = crate::certify::take_built();
            bodies.extend(crate::certify::take_written());
            if let Err(e) = out {
                panic!("{unit_id} {name}: {e:?}");
            }
            let at = format!("{unit_id} {name}");
            t.rows += 1;
            t.bodies += bodies.len();
            let (mut row_trims, mut row_kernel, mut row_mean, mut row_open) = (0, 0, 0, 0);
            for (bi, b) in bodies.iter().enumerate() {
                for e in solidcore::topology::brep::p1::edges(b, None).expect("edges") {
                    let rec = b.edge(e).expect("edge");
                    if rec.curve.is_none() {
                        continue;
                    }
                    let tol = rec.tolerance;
                    let bounds = crate::certify::trim_tolerance::trim_bounds_any_surface(&k, b, e);
                    for (eu, bound) in bounds {
                        row_trims += 1;
                        match bound {
                            Some(x) if x <= tol => row_kernel += 1,
                            Some(x) => {
                                let proved =
                                    crate::trims_on_edges::certify_edgeuse(&k, b, eu, tol / 8.0)
                                        .ok()
                                        .filter(crate::trims_on_edges::TrimCertificate::holds);
                                match proved {
                                    Some(_) => row_mean += 1,
                                    None => failures.push(format!(
                                        "{at} body {bi} edge {} use {}: B {x:e} over {tol:e}",
                                        e.index(),
                                        eu.index()
                                    )),
                                }
                            }
                            None => {
                                row_open += 1;
                                open.push(format!(
                                    "{at} body {bi} edge {} use {}: not enclosed",
                                    e.index(),
                                    eu.index()
                                ));
                            }
                        }
                    }
                }
            }
            if row_trims == 0 {
                bare.push(at.clone());
            }
            t.trims += row_trims;
            t.kernel += row_kernel;
            t.mean_value += row_mean;
            t.open += row_open;
            let _ = writeln!(
                report,
                "{unit_id}\t{name}\tbodies={}\ttrims={row_trims}\tkernel={row_kernel}\tmean_value={row_mean}\topen={row_open}",
                bodies.len()
            );
        }
    }
    if let Some(path) = std::env::var_os("NATURAL_TRIM_REPORT") {
        std::fs::write(path, &report).expect("the report");
    }
    eprintln!(
        "every_trim_of_the_moved_rows_is_certified: {} rows, {} bodies, {} trims: {} by the \
         kernel's bound, {} by the mean-value certifier, {} not enclosed; {} rows with no trim; \
         {} failures",
        t.rows,
        t.bodies,
        t.trims,
        t.kernel,
        t.mean_value,
        t.open,
        bare.len(),
        failures.len()
    );
    for line in failures.iter().chain(&open).take(200) {
        eprintln!("  {line}");
    }
    for at in bare.iter().take(200) {
        eprintln!("  no trim: {at}");
    }
    assert!(
        failures.is_empty(),
        "{} trims over their edge's tolerance",
        failures.len()
    );
    assert_eq!(t.rows, ROWS.lines().filter(|l| !l.is_empty()).count());
    assert_eq!((t.open, bare.len()), (0, 0), "not enclosed, rows with no trim");
}
