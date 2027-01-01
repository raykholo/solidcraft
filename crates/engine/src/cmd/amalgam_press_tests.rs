//! The press-in command scripts are tool designs, with independently derived catalogue geometry.
#![cfg(feature = "solidcore")]

use std::f64::consts::PI;

use crate::Session;
use serde_json::Value;
use solidcraft_derive::json;
use solidcraft_doc::hardware_catalog::{HardwareKind, hardware_sizes, hardware_sizes_of};
use solidcraft_doc::{AlignFrame, FeatureKind};
use solidcraft_kernel::{self as kernel, BoolOp};

const NUT: &str = "builtin:press-in/nut";
const FLUSH_NUT: &str = "builtin:press-in/flush-nut";
const STUD: &str = "builtin:press-in/stud";
const STANDOFF: &str = "builtin:press-in/blind-standoff";

fn square(x: f64) -> f64 {
    x * x
}

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn clean(s: &Session) {
    for result in &s.model.results {
        assert!(result.error.is_none(), "{}: {:?}", result.name, result.error);
    }
}

fn script(path: &str) -> Session {
    let text = super::amalgam_builtin::script(path).unwrap();
    let mut s = Session::default();
    let commands: Value = serde_json::from_str(text).unwrap();
    s.run_script(&commands).unwrap();
    clean(&s);
    s
}

fn change(s: &mut Session, name: &str, value: f64) {
    run(s, "parameters.change", json!({"name": name, "expression": format!("{value} mm")}));
}

fn body(s: &Session, name: &str) -> kernel::Body {
    s.model.state().body(name).unwrap_or_else(|| panic!("no {name}")).body.clone()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

fn geometry(body: &kernel::Body, volume: f64, radius: f64, low: f64, high: f64) {
    close(kernel::measure(body).unwrap().volume, volume);
    // These are the exact trimmed-surface bounds; framing bounds are not a geometry oracle.
    let bounds = body.exact_bounds().unwrap();
    for (actual, expected) in [bounds.min.x, bounds.min.y, bounds.min.z, bounds.max.x, bounds.max.y, bounds.max.z]
        .into_iter()
        .zip([-radius, -radius, low, radius, radius, high])
    {
        close(actual, expected);
    }
}

/// The figures below are transcribed from docs/hardware-catalogue.md, independently of
/// the scripts. Each row supplies (thin sheet, shank depth there, depth at
/// 4 mm). For projecting parts depth is L, not L-t. No embedded head adds to that cylinder.
struct Row {
    thread: &'static str,
    diameter: f64,
    hole: f64,
    shank: f64,
    head: f64,
    head_height: f64,
    thin: f64,
    depths: [f64; 2],
}

fn rows(kind: HardwareKind) -> Vec<Row> {
    let figures = match kind {
        HardwareKind::Nut => vec![
            ("M2", 2.0, 4.25, 4.20, 6.35, 1.5, 0.8, [0.77, 1.38]),
            ("M2.5", 2.5, 4.25, 4.20, 6.35, 1.5, 0.8, [0.77, 1.38]),
            ("M3", 3.0, 4.25, 4.20, 6.35, 1.5, 0.8, [0.77, 1.38]),
            ("M4", 4.0, 5.4, 5.38, 7.95, 2.0, 0.8, [0.77, 1.38]),
            ("M5", 5.0, 6.4, 6.33, 8.75, 2.0, 0.8, [0.77, 1.38]),
            ("M6", 6.0, 8.75, 8.72, 11.10, 4.08, 0.92, [0.89, 2.21]),
            ("M8", 8.0, 10.5, 10.47, 12.65, 5.47, 1.4, [1.38, 2.21]),
        ],
        HardwareKind::FlushNut => vec![
            ("M2.5", 2.5, 4.4, 4.35, 0.0, 0.0, 1.53, [1.50, 2.30]),
            ("M3", 3.0, 4.4, 4.35, 0.0, 0.0, 1.53, [1.50, 2.30]),
            ("M4", 4.0, 7.4, 7.35, 0.0, 0.0, 1.53, [1.50, 2.30]),
            ("M5", 5.0, 7.92, 7.90, 0.0, 0.0, 1.53, [1.50, 2.30]),
            ("M6", 6.0, 8.75, 8.72, 0.0, 0.0, 3.18, [3.05, 3.05]),
        ],
        HardwareKind::Stud => vec![
            ("M3", 3.0, 3.0, 3.0, 0.0, 0.0, 1.0, [12.0; 2]),
            ("M4", 4.0, 4.0, 4.0, 0.0, 0.0, 1.0, [12.0; 2]),
            ("M5", 5.0, 5.0, 5.0, 0.0, 0.0, 1.0, [12.0; 2]),
            ("M6", 6.0, 6.0, 6.0, 0.0, 0.0, 1.6, [12.0; 2]),
            ("M8", 8.0, 8.0, 8.0, 0.0, 0.0, 2.4, [12.0; 2]),
        ],
        HardwareKind::Standoff => vec![
            ("M3", 3.0, 4.2, 4.19, 0.0, 0.0, 1.0, [12.0; 2]),
            ("M4", 4.0, 7.2, 7.12, 0.0, 0.0, 1.3, [12.0; 2]),
            ("M5", 5.0, 7.2, 7.12, 0.0, 0.0, 1.3, [12.0; 2]),
        ],
    };
    figures
        .into_iter()
        .map(|(thread, diameter, hole, shank, head, head_height, thin, depths)| Row {
            thread,
            diameter,
            hole,
            shank,
            head,
            head_height,
            thin,
            depths,
        })
        .collect()
}

/// R, C, E and d are the hole, shank, head and nominal thread diameters from the table.
/// Remove = pi/4 R²(t+0.02): only 0.01 mm run-out beyond each sheet face.
/// Nut = pi/4 [(C²-d²)s + (E²-d²)T], box ±E/2, -s..T.
/// Flush nut = pi/4 (C²-d²)s, box ±C/2, -s..0.
/// Stud = pi/4 d²L, box ±d/2, -t..L-t; a blind standoff subtracts pi/4 d²b
/// from pi/4 C²L and has the same axial box. At L=12 the table gives b=5 mm.
fn check_row(s: &Session, kind: HardwareKind, row: &Row, thickness: f64, depth: f64, length: f64, bore_depth: f64) {
    clean(s);
    let state = s.model.state();
    assert_eq!(state.bodies.len(), 2);
    let tag = s.doc.features.iter().find(|feature| matches!(feature.kind, FeatureKind::AmalgamTag { .. })).unwrap();
    let FeatureKind::AmalgamTag { remove, add, new, seat } = &tag.kind else { panic!("another feature") };
    assert_eq!(remove.iter().map(|body| body.0.as_str()).collect::<Vec<_>>(), ["Mounting hole"]);
    assert!(add.is_empty());
    assert_eq!(new.iter().map(|body| body.0.as_str()).collect::<Vec<_>>(), ["Part"]);
    assert!(matches!(seat, Some(AlignFrame::SketchPoint { point, .. }) if point == "seat"));
    let frame = seat.as_ref().unwrap().placement(&s.doc, &state).unwrap();
    assert_eq!(frame, solidcraft_doc::IDENTITY);
    geometry(&body(s, "Mounting hole"), PI / 4.0 * square(row.hole) * (thickness + 0.02), row.hole / 2.0, -thickness - 0.01, 0.01);
    let (volume, radius, low, high) = match kind {
        HardwareKind::Nut => (
            PI / 4.0 * ((square(row.shank) - square(row.diameter)) * depth + (square(row.head) - square(row.diameter)) * row.head_height),
            row.head / 2.0,
            -depth,
            row.head_height,
        ),
        HardwareKind::FlushNut => (PI / 4.0 * (square(row.shank) - square(row.diameter)) * depth, row.shank / 2.0, -depth, 0.0),
        HardwareKind::Stud => (PI / 4.0 * square(row.diameter) * length, row.diameter / 2.0, -thickness, length - thickness),
        HardwareKind::Standoff => {
            (PI / 4.0 * (square(row.shank) * length - square(row.diameter) * bore_depth), row.shank / 2.0, -thickness, length - thickness)
        }
    };
    let part = body(s, "Part");
    geometry(&part, volume, radius, low, high);
    // Build an independent analytic solid from the printed cylinders: a nut's two
    // annuli, a flush nut's single annulus, a pin, or a barrel with a blind bore.
    let cylinder = |radius, low, high| kernel::cylinder(cad_values::Vec3::new(0.0, 0.0, low), cad_values::Vec3::Z, radius, high - low).unwrap();
    let mut expected = cylinder(if kind == HardwareKind::Stud { row.diameter / 2.0 } else { row.shank / 2.0 }, low, high);
    if kind == HardwareKind::Nut {
        expected = kernel::boolean(&cylinder(row.shank / 2.0, -depth, 0.0), &cylinder(row.head / 2.0, 0.0, high), BoolOp::Union).unwrap().unwrap();
    }
    if kind != HardwareKind::Stud {
        let bore_low = if kind == HardwareKind::Standoff { high - bore_depth } else { low };
        expected = kernel::boolean(&expected, &cylinder(row.diameter / 2.0, bore_low, high), BoolOp::Cut).unwrap().unwrap();
    }
    geometry(&expected, volume, radius, low, high);
    // Equal boxes and volume alone would miss a displaced bore. Neither solid may have
    // material outside the other: check both exact differences, including the blind bottom.
    for (a, b) in [(&part, &expected), (&expected, &part)] {
        if let Some(difference) = kernel::boolean(a, b, BoolOp::Cut).unwrap() {
            close(kernel::measure(&difference).unwrap().volume, 0.0);
        }
    }
    assert!(state.modelled_threads.is_empty());
    assert_eq!(state.threads.len(), 1);
    assert_eq!(state.threads[0].designation, row.thread);
    assert_eq!(state.threads[0].internal, kind != HardwareKind::Stud);
}

fn check_script(text: &str, kind: HardwareKind) {
    let mut s = script(text);
    let rows = rows(kind);
    let expected: Vec<_> = rows.iter().map(|row| row.thread).collect();
    assert_eq!(s.doc.configs.rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), expected);
    assert_eq!(hardware_sizes_of(kind).iter().map(|row| row.thread).collect::<Vec<_>>(), expected);
    for row in rows {
        run(&mut s, "config.activate", json!({"row": row.thread}));
        for (thickness, depth) in [row.thin, 4.0].into_iter().zip(row.depths) {
            change(&mut s, "SheetThickness", thickness);
            check_row(&s, kind, &row, thickness, depth, 12.0, 5.0);
        }
    }
}

#[test]
fn nut_script_has_catalogue_remove_and_new_bodies_for_every_row_and_two_thicknesses() {
    check_script(NUT, HardwareKind::Nut);
}

#[test]
fn flush_nut_script_has_catalogue_remove_and_new_bodies_for_every_row_and_two_thicknesses() {
    check_script(FLUSH_NUT, HardwareKind::FlushNut);
}

#[test]
fn stud_script_has_catalogue_remove_and_new_bodies_for_every_row_and_two_thicknesses() {
    check_script(STUD, HardwareKind::Stud);
}

#[test]
fn blind_standoff_script_has_catalogue_remove_and_new_bodies_for_every_row_and_two_thicknesses() {
    check_script(STANDOFF, HardwareKind::Standoff);
}

/// Just below the first printed code no part exists. At the code itself the table's
/// shorter shank fits: e.g. a 1.53 mm sheet admits a 1.50 mm flush nut, but 1.52 does not.
/// Recover at the boundary and recheck the neighbour at 4 mm to catch stale bodies.
#[test]
fn nut_scripts_do_not_invent_a_shank_for_thin_stock_and_recover_when_a_code_fits() {
    for (text, kind) in [(NUT, HardwareKind::Nut), (FLUSH_NUT, HardwareKind::FlushNut)] {
        let mut s = script(text);
        for row in rows(kind) {
            run(&mut s, "config.activate", json!({"row": row.thread}));
            let too_thin = row.thin - 0.01;
            change(&mut s, "SheetThickness", too_thin);
            assert!(s.model.state().body("Part").is_none(), "{} at {too_thin} invented a part", row.thread);
            assert!(s.model.results.iter().any(|result| result.error.is_some()));
            geometry(&body(&s, "Mounting hole"), PI / 4.0 * square(row.hole) * (too_thin + 0.02), row.hole / 2.0, -too_thin - 0.01, 0.01);
            for (thickness, depth) in [row.thin, 4.0].into_iter().zip(row.depths) {
                change(&mut s, "SheetThickness", thickness);
                check_row(&s, kind, &row, thickness, depth, 12.0, 5.0);
            }
        }
    }
}

/// The M3 nut's intermediate code is 0.97 mm from 1.0 to below 1.4 mm; M6 has
/// 0.89 from 0.92, 1.15 from 1.2, 1.38 from 1.4 and 2.21 from 2.3 mm.
#[test]
fn nut_script_changes_shank_only_at_the_printed_codes() {
    let mut s = script(NUT);
    for (thread, cases) in [
        ("M3", &[(0.99, 0.77), (1.0, 0.97), (1.39, 0.97), (1.4, 1.38)][..]),
        ("M6", &[(1.19, 0.89), (1.2, 1.15), (1.39, 1.15), (1.4, 1.38), (2.29, 1.38), (2.3, 2.21)][..]),
        ("M8", &[(2.29, 1.38), (2.3, 2.21)][..]),
    ] {
        change(&mut s, "SheetThickness", 4.0);
        run(&mut s, "config.activate", json!({"row": thread}));
        let row = rows(HardwareKind::Nut).into_iter().find(|row| row.thread == thread).unwrap();
        for &(thickness, depth) in cases {
            change(&mut s, "SheetThickness", thickness);
            check_row(&s, HardwareKind::Nut, &row, thickness, depth, 12.0, 5.0);
        }
    }
}

/// L=6 has a 3.2 mm blind bore, 8 and 10 have 4, 12 has 5, 14 and 16
/// have 6.5, and 18..25 have 9.5. In between, retain the next shorter entry.
/// Nut/flush volumes do not depend on L; projecting parts must change with it.
#[test]
fn projecting_scripts_follow_overall_length_and_refuse_a_part_that_cannot_project() {
    for (text, kind) in [(STUD, HardwareKind::Stud), (STANDOFF, HardwareKind::Standoff)] {
        let mut s = script(text);
        change(&mut s, "SheetThickness", 2.0);
        for row in rows(kind).into_iter().filter(|row| row.thread == "M3") {
            run(&mut s, "config.activate", json!({"row": row.thread}));
            for (length, bore) in [
                (6.0, 3.2),
                (7.99, 3.2),
                (8.0, 4.0),
                (10.0, 4.0),
                (11.99, 4.0),
                (12.0, 5.0),
                (14.0, 6.5),
                (16.0, 6.5),
                (17.99, 6.5),
                (18.0, 9.5),
                (20.0, 9.5),
                (22.0, 9.5),
                (25.0, 9.5),
                (27.0, 9.5),
            ] {
                change(&mut s, "OverallLength", length);
                check_row(&s, kind, &row, 2.0, length, length, bore);
            }
            let bad = if kind == HardwareKind::Stud { 2.0 } else { 5.99 };
            change(&mut s, "OverallLength", bad);
            assert!(s.model.state().body("Part").is_none());
            assert!(s.model.results.iter().any(|result| result.error.is_some()));
            change(&mut s, "OverallLength", 12.0);
            check_row(&s, kind, &row, 2.0, 12.0, 12.0, 5.0);
            change(&mut s, "SheetThickness", 12.0);
            assert!(s.model.state().body("Part").is_none());
            change(&mut s, "SheetThickness", 2.0);
            check_row(&s, kind, &row, 2.0, 12.0, 12.0, 5.0);
        }
    }
}

/// An ordinary 40 x 30 x 2 solid plate has volume 2,400 mm³. The nut's M3
/// mounting diameter is 4.25 mm, so two disjoint through holes remove
/// 2*pi*(4.25/2)²*2 = 18.0625*pi mm³. The 0.01 mm cutter run-outs remove
/// no extra sheet. A third point is present but not selected: it must remain uncut.
#[test]
fn nut_remove_cuts_an_ordinary_plate_at_two_sketch_points() {
    let dir = crate::tests::Folder::new("amalgam-press-nut");
    let file = dir.path("nut.sc");
    let mut tool = script(NUT);
    run(&mut tool, "config.activate", json!({"row": "M3"}));
    change(&mut tool, "SheetThickness", 2.0);
    // Keep the original two-role tag untouched and select a separate Remove-only
    // tag: this neighbour must keep its hole-only result now that New is placed.
    run(&mut tool, "solid.amalgam_tag", json!({"remove": "Mounting hole", "seat": {"sketch": "Seat", "point": "seat"}, "name": "Hole only"}));
    run(&mut tool, "file.save", json!({"path": file}));
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 40, "width": 30, "height": 2, "corner": [0, 0, -2], "body_name": "Plate"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Places"}));
    for (id, point) in [("left", [10, 15]), ("right", [30, 15]), ("unused", [20, 25])] {
        run(&mut s, "sketch.point", json!({"point": point, "id": id}));
    }
    run(&mut s, "sketch.finish", json!({}));
    run(
        &mut s,
        "solid.amalgamate",
        json!({
            "path": file,
            "tag": "Hole only",
            "seeds": [{"sketch": "Places", "point": "left"}, {"sketch": "Places", "point": "right"}],
            "remove_from": "Plate"
        }),
    );
    clean(&s);
    assert_eq!(s.model.state().bodies.len(), 1);
    let plate = body(&s, "Plate");
    close(kernel::measure(&plate).unwrap().volume, 2400.0 - 18.0625 * PI);
    for (x, y, present) in [(10.0, 15.0, false), (30.0, 15.0, false), (20.0, 25.0, true)] {
        let probe = kernel::cylinder(cad_values::Vec3::new(x, y, -2.0), cad_values::Vec3::Z, 1.0, 2.0).unwrap();
        let common = kernel::boolean(&plate, &probe, BoolOp::Intersect).unwrap();
        if present {
            close(kernel::measure(&common.unwrap()).unwrap().volume, 2.0 * PI);
        } else {
            assert!(common.is_none(), "the selected place ({x}, {y}) was not drilled");
        }
    }
    let bounds = plate.exact_bounds().unwrap();
    assert_eq!([bounds.min.x, bounds.min.y, bounds.min.z, bounds.max.x, bounds.max.y, bounds.max.z], [0.0, 0.0, -2.0, 40.0, 30.0, 0.0]);
}

/// A 40*30*2 plate loses two diameter-4.25 through holes: 18.0625*pi mm³.
/// Each M3 nut has shank depth 1.38 and head height 1.5 at this thickness:
/// pi/4*((4.2²-3²)*1.38+(6.35²-3²)*1.5) = 14.7267375*pi mm³.
/// Both disjoint placements share one parts-list row of count 2; the unused
/// sketch point and the neighbouring Remove-only test keep their original result.
#[test]
fn m3_nut_tool_places_remove_and_new_at_two_points_in_one_parts_list_row() {
    let dir = crate::tests::Folder::new("amalgam-press-nut-both-roles");
    let file = dir.path("nut.sc");
    let mut tool = script(NUT);
    run(&mut tool, "file.save", json!({"path": file}));
    two_nuts(&file);
}

#[test]
fn builtin_m3_nut_places_two_copies_in_one_parts_list_row_and_cuts_only_holes() {
    two_nuts(NUT);
}

fn two_nuts(file: &str) {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 40, "width": 30, "height": 2, "corner": [0, 0, -2], "body_name": "Plate"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Places"}));
    for (id, point) in [("left", [10, 15]), ("right", [30, 15]), ("unused", [20, 25])] {
        run(&mut s, "sketch.point", json!({"point": point, "id": id}));
    }
    run(&mut s, "sketch.finish", json!({}));
    let owner = run(
        &mut s,
        "solid.amalgamate",
        json!({
            "path": file, "configuration": "M3", "parameters": {"SheetThickness": "2 mm"},
            "seeds": [{"sketch": "Places", "point": "left"}, {"sketch": "Places", "point": "right"}], "remove_from": "Plate"
        }),
    )["feature"]
        .as_u64()
        .unwrap();
    clean(&s);
    close(kernel::measure(&body(&s, "Plate")).unwrap().volume, 2400.0 - 18.0625 * PI);
    let (component, link) = s.doc.amalgam_new.iter().find(|(_, link)| link.occurrences.contains_key(&owner)).unwrap();
    assert_eq!(link.occurrences[&owner].len(), 2);
    let part = s.model.state().bodies.iter().find(|b| s.doc.model_body_component(b) == *component).unwrap().body.clone();
    close(kernel::measure(&part).unwrap().volume, 14.7267375 * PI);
    let component_name = s.doc.components.iter().find(|c| c.id == *component).unwrap().name.clone();
    assert_eq!(component_name, "nut (M3)");
    let bom = run(&mut s, "assembly.bom", json!({}));
    let rows = bom["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{bom}");
    assert_eq!(rows[0]["count"], 2);
    // At each placed centre the plate is drilled; at the unused place a radius-1,
    // height-2 probe intersects the untouched plate in precisely 2*pi mm³.
    let plate = body(&s, "Plate");
    for (x, y, present) in [(10.0, 15.0, false), (30.0, 15.0, false), (20.0, 25.0, true)] {
        let probe = kernel::cylinder(cad_values::Vec3::new(x, y, -2.0), cad_values::Vec3::Z, 1.0, 2.0).unwrap();
        let common = kernel::boolean(&plate, &probe, BoolOp::Intersect).unwrap();
        if present {
            close(kernel::measure(&common.unwrap()).unwrap().volume, 2.0 * PI);
        } else {
            assert!(common.is_none());
        }
    }
}

/// A YZ sketch's normal is +X. The M3 stud has radius 1.5 and length 12,
/// starting 2 mm behind the seed: its world x interval is -2..10. Flip
/// reverses that interval to -10..2. Its buried head is omitted entirely.
#[test]
fn builtin_stud_follows_the_seeds_direction() {
    placed_stud(false, [-2.0, 10.0]);
}

#[test]
fn flip_reverses_the_builtin_stud_about_its_seed() {
    placed_stud(true, [-10.0, 2.0]);
}

fn placed_stud(flip: bool, axial: [f64; 2]) {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 4, "width": 30, "height": 30, "corner": [-2, 0, 0], "body_name": "Plate"}));
    run(&mut s, "sketch.create", json!({"plane": "YZ", "name": "Places"}));
    run(&mut s, "sketch.point", json!({"point": [10, 15], "id": "stud"}));
    run(&mut s, "sketch.finish", json!({}));
    let owner = run(
        &mut s,
        "solid.amalgamate",
        json!({"path": STUD, "configuration": "M3", "parameters": {"SheetThickness": "2 mm", "OverallLength": "12 mm"},
            "seeds": [{"sketch": "Places", "point": "stud"}], "remove_from": "Plate", "flip": flip}),
    )["feature"]
        .as_u64()
        .unwrap();
    clean(&s);
    let (component, link) = s.doc.amalgam_new.iter().find(|(_, link)| link.occurrences.contains_key(&owner)).unwrap();
    let occurrence = *link.occurrences[&owner].values().next().unwrap();
    let state = s.model.state();
    let part = state.bodies.iter().find(|body| s.doc.model_body_component(body) == *component).unwrap();
    let frame = s.doc.body_frame_at(part, &[occurrence]).unwrap();
    let placed = kernel::transform_matrix(&part.body, frame).unwrap();
    close(kernel::measure(&placed).unwrap().volume, 27.0 * PI);
    let bounds = placed.exact_bounds().unwrap();
    for (got, expected) in [bounds.min.x, bounds.min.y, bounds.min.z, bounds.max.x, bounds.max.y, bounds.max.z]
        .into_iter()
        .zip([axial[0], 8.5, 13.5, axial[1], 11.5, 16.5])
    {
        close(got, expected);
    }
}

/// The warning limit is the catalogue's common minimum, distinct from the
/// available shank codes: e.g. M6 nuts warn below 1.4 mm although a 0.92 mm
/// code exists. Every script row must carry the table's hole, thread and limit.
#[test]
fn every_builtin_configuration_matches_the_hardware_sizes_table() {
    for (path, kind) in
        [(NUT, HardwareKind::Nut), (FLUSH_NUT, HardwareKind::FlushNut), (STUD, HardwareKind::Stud), (STANDOFF, HardwareKind::Standoff)]
    {
        let commands: Value = serde_json::from_str(super::amalgam_builtin::script(path).unwrap()).unwrap();
        let rows: Vec<_> = commands["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|command| command["command"] == "config.row" && command["params"]["values"].is_object())
            .map(|command| &command["params"])
            .collect();
        let sizes: Vec<_> = hardware_sizes().iter().filter(|size| size.kind == kind).collect();
        assert_eq!(rows.len(), sizes.len(), "{path}");
        for (row, size) in rows.into_iter().zip(sizes) {
            assert_eq!(row["name"], size.thread, "{path}");
            let millimetres = |name: &str| row["values"][name].as_str().unwrap().strip_suffix(" mm").unwrap().parse::<f64>().unwrap();
            close(millimetres("HoleDiameter"), size.hole);
            close(millimetres("MinimumSheetThickness"), size.min_sheet);
            let nominal = size.thread.strip_prefix('M').unwrap().parse::<f64>().unwrap();
            close(millimetres("ThreadDiameter"), nominal);
            assert_eq!(row["values"][format!("suppress:Thread {}", size.thread)], false);
        }
    }
}

/// A 73*47*2 sheet with M3 nuts. Each 4.25 mm hole takes pi/4*4.25² from the flat
/// and twice that from the volume; the nuts are a component of their own. A centre
/// 3 mm from the edge is under the nut's 4.8 mm, and a tool left at its 4 mm default
/// thickness differs from the 2 mm sheet: both warn and still build.
#[test]
fn a_built_in_nut_goes_into_a_sheet_with_its_hole_in_the_flat_and_warns_where_it_does_not_fit() {
    let hole = PI / 4.0 * square(4.25);
    for (x, thickness, near_edge, differs) in [(31, Some("2 mm"), false, false), (3, Some("2 mm"), true, false), (31, None, false, true)] {
        let mut s = Session::default();
        run(&mut s, "sheet.manage_rules", json!({"name": "Gauge", "thickness": 2, "active": true}));
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Base"}));
        run(&mut s, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [73, 47]}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "sheet.flange", json!({"sketch": "Base", "body_name": "Panel"}));
        run(&mut s, "sketch.create", json!({"plane": {"origin": [0, 0, 2], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "Places"}));
        run(&mut s, "sketch.point", json!({"point": [x, 23], "id": "nut"}));
        run(&mut s, "sketch.finish", json!({}));
        let mut params = json!({"path": NUT, "configuration": "M3", "seeds": [{"sketch": "Places", "point": "nut"}], "remove_from": "Panel"});
        if let Some(thickness) = thickness {
            params["parameters"] = json!({"SheetThickness": thickness});
        }
        let feature = run(&mut s, "solid.amalgamate", params)["feature"].as_u64().unwrap();
        clean(&s);
        let state = s.model.state();
        let area = state.surface_sheets[0].shown().regions.iter().map(solidcraft_geom::Region2Geom::area).sum::<f64>();
        close(area, 73.0 * 47.0 - hole);
        close(kernel::measure(&body(&s, "Panel")).unwrap().volume, 2.0 * (73.0 * 47.0 - hole));
        assert_eq!(s.doc.occurrences.len(), 1);
        let warning = s.model.result(feature).unwrap().warning.clone().unwrap_or_default();
        assert_eq!(warning.contains("3 mm from the nearest edge"), near_edge, "{warning}");
        assert_eq!(warning.contains("SheetThickness is 4 mm, but Panel is 2 mm thick"), differs, "{warning}");
        assert_eq!(warning.is_empty(), !near_edge && !differs, "{warning}");
    }
}

/// A 100 x 60 base with a 20 mm outside flange at Y=0 (R=1, T=2, K=0.5).
/// Outside leaves the base intact: the bend starts at Y=0, its flat zone extends
/// below that, and the far edge is Y=60. All mounting holes below lie on the base.
fn patterned_sheet_nut(direction: [f64; 3], spacing: f64, thickness: f64) -> (Session, u64, u64, f64) {
    let mut s = Session::default();
    run(&mut s, "sheet.manage_rules", json!({"name": "Gauge", "thickness": 2, "bend_radius": 1, "k_factor": 0.5, "active": true}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Base"}));
    run(&mut s, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [100, 60]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "sheet.flange", json!({"sketch": "Base", "body_name": "Panel"}));
    run(&mut s, "sheet.flange", json!({"edges": [[50, 0, 2]], "height": 20, "radius": 1, "position": "outside"}));
    // Base: 100*60*2; leg: 100*(20-R-T)*2 = 3400; bend: a quarter
    // annulus, 100*pi/4*((R+T)^2-R^2) = 200*pi. No relief at full-width ends.
    let uncut = 15_400.0 + 200.0 * PI;
    close(kernel::measure(&body(&s, "Panel")).unwrap().volume, uncut);
    run(&mut s, "sketch.create", json!({"plane": {"origin": [0, 0, 2], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "Places"}));
    run(&mut s, "sketch.point", json!({"point": [30, 24], "id": "nut"}));
    run(&mut s, "sketch.finish", json!({}));
    let source = run(
        &mut s,
        "solid.amalgamate",
        json!({"path": NUT, "configuration": "M3", "parameters": {"SheetThickness": thickness},
            "seeds": [{"sketch": "Places", "point": "nut"}], "remove_from": "Panel", "name": "Placed nut"}),
    )["feature"]
        .as_u64()
        .unwrap();
    let pattern = run(
        &mut s,
        "solid.pattern.rectangular",
        json!({"features": [source], "dir1": direction, "count1": 3, "spacing1": spacing, "name": "Nut copies"}),
    )["feature"]
        .as_u64()
        .unwrap();
    clean(&s);
    (s, source, pattern, uncut)
}

fn press_warning(s: &Session, feature: u64) -> String {
    s.model.result(feature).unwrap().warning.clone().unwrap_or_default()
}

fn check_pattern_nut_volume(s: &Session, source: u64, pattern: u64, uncut: f64, count: usize) {
    let size = hardware_sizes_of(HardwareKind::Nut).into_iter().find(|size| size.thread == "M3").unwrap();
    // Each disjoint, fully contained mounting hole removes T*pi*(d/2)^2.
    // The table gives d=4.25; T=2. Cutter run-out and the New nut remove no more.
    let expected = uncut - count as f64 * 2.0 * PI * square(size.hole / 2.0);
    close(kernel::measure(&body(s, "Panel")).unwrap().volume, expected);
    assert_eq!(s.doc.occurrences.len(), count);
    // The same frozen tool and pattern, with only the warning metadata removed,
    // must produce the same volume. No catalogue check may change the booleans.
    let mut unchecked = (*s.doc).clone();
    let FeatureKind::Amalgamate { tool, .. } = &mut unchecked.feature_mut(source).unwrap().kind else { panic!("another feature") };
    tool.source.press_in = None;
    let unchecked = Session::opened(unchecked, None);
    clean(&unchecked);
    close(kernel::measure(&body(&unchecked, "Panel")).unwrap().volume, expected);
    assert!(press_warning(&unchecked, source).is_empty());
    assert!(press_warning(&unchecked, pattern).is_empty());
}

/// M3 has a 4.8 mm minimum centre-to-edge/bend clearance and a 4.25 mm hole.
/// Centres (30,24), (45,24), (60,24) are at least 24 from any free edge/bend;
/// neighbouring hole rims are 15-4.25/2=12.875 away, also above 4.8.
#[test]
fn amalgam_pattern_of_nuts_clear_of_edges_bends_and_each_other_has_no_warning() {
    let (s, source, pattern, uncut) = patterned_sheet_nut([1.0, 0.0, 0.0], 15.0, 2.0);
    assert!(press_warning(&s, source).is_empty());
    assert!(press_warning(&s, pattern).is_empty());
    check_pattern_nut_volume(&s, source, pattern, uncut, 3);
}

/// Moving by -10 in Y puts copies at Y=14 (clear) and Y=4, only 4 mm from
/// the bend's start Y=0: below M3's 4.8. The R=2.125 hole stays in the base.
#[test]
fn amalgam_pattern_warns_once_at_the_copy_too_near_a_bend() {
    let (s, source, pattern, uncut) = patterned_sheet_nut([0.0, -1.0, 0.0], 10.0, 2.0);
    let warning = press_warning(&s, pattern);
    assert!(press_warning(&s, source).is_empty());
    assert_eq!(warning.matches("4 mm from a bend").count(), 1, "{warning}");
    assert_eq!(warning.matches("The hole at").count(), 1, "{warning}");
    assert!(warning.contains("(30, 4)"), "{warning}");
    check_pattern_nut_volume(&s, source, pattern, uncut, 3);
}

/// Moving by -13.5 in X puts copies at X=16.5 (clear) and X=3, only
/// 3 mm from X=0: below M3's 4.8, but the R=2.125 hole remains contained.
#[test]
fn amalgam_pattern_warns_once_at_the_copy_too_near_an_edge() {
    let (s, source, pattern, uncut) = patterned_sheet_nut([-1.0, 0.0, 0.0], 13.5, 2.0);
    let warning = press_warning(&s, pattern);
    assert!(press_warning(&s, source).is_empty());
    assert_eq!(warning.matches("3 mm from the nearest edge").count(), 1, "{warning}");
    assert_eq!(warning.matches("The hole at").count(), 1, "{warning}");
    assert!(warning.contains("(3, 24)"), "{warning}");
    check_pattern_nut_volume(&s, source, pattern, uncut, 3);
}

/// At X=30,36,42, each copy is 6-4.25/2=3.875 mm from another mounting
/// hole's rim (below M3's 4.8). The holes are disjoint since 6 > 4.25.
/// The X=36 copy must count the original X=30 hole as well as the X=42 copy.
#[test]
fn amalgam_pattern_checks_clearance_between_copies_and_the_original() {
    let (mut s, source, pattern, uncut) = patterned_sheet_nut([1.0, 0.0, 0.0], 6.0, 2.0);
    let warning = press_warning(&s, pattern);
    assert!(press_warning(&s, source).is_empty());
    assert_eq!(warning.matches("3.87 mm from the nearest edge").count(), 2, "{warning}");
    for at in ["(36, 24)", "(42, 24)"] {
        assert!(warning.contains(at), "{warning}");
    }
    assert!(!warning.contains("(30, 24)"), "do not repeat the source's findings: {warning}");
    check_pattern_nut_volume(&s, source, pattern, uncut, 3);
    let first_copy_warning = warning.split(';').next().unwrap().to_string();
    // With only one copy left, the original's hole alone still triggers the warning.
    run(&mut s, "timeline.edit", json!({"feature": pattern, "set": {"pattern.count1": 2}}));
    clean(&s);
    let warning = press_warning(&s, pattern);
    assert_eq!(warning.matches("3.87 mm from the nearest edge").count(), 1, "{warning}");
    assert!(warning.contains("(36, 24)"), "{warning}");
    assert_eq!(warning, first_copy_warning);
    check_pattern_nut_volume(&s, source, pattern, uncut, 2);
}

/// Excluding address 3 removes the X=3 copy, leaving X=30 and X=16.5.
/// Both exceed 4.8 from X=0, and their hole-rim separation is 11.375.
#[test]
fn amalgam_pattern_does_not_check_a_bad_copy_that_was_left_out() {
    let (mut s, source, pattern, uncut) = patterned_sheet_nut([-1.0, 0.0, 0.0], 13.5, 2.0);
    let warning = press_warning(&s, pattern);
    assert!(warning.contains("3 mm from the nearest edge"), "{warning}");
    run(&mut s, "timeline.edit", json!({"feature": pattern, "set": {"pattern.skip": [3]}}));
    clean(&s);
    assert!(press_warning(&s, source).is_empty());
    assert!(press_warning(&s, pattern).is_empty());
    check_pattern_nut_volume(&s, source, pattern, uncut, 2);
    run(&mut s, "edit.undo", json!({}));
    clean(&s);
    assert_eq!(press_warning(&s, pattern), warning);
    check_pattern_nut_volume(&s, source, pattern, uncut, 3);
}

/// A tool built for 4 mm stock still drills through a 2 mm sheet. All places
/// are clear, so the only finding is the gauge mismatch, shared by both copies.
#[test]
fn amalgam_pattern_reports_a_shared_thickness_warning_once() {
    let (s, source, pattern, uncut) = patterned_sheet_nut([1.0, 0.0, 0.0], 15.0, 4.0);
    let note = "SheetThickness is 4 mm, but Panel is 2 mm thick";
    assert_eq!(press_warning(&s, source), note);
    let warning = press_warning(&s, pattern);
    assert_eq!(warning, note);
    check_pattern_nut_volume(&s, source, pattern, uncut, 3);
}
