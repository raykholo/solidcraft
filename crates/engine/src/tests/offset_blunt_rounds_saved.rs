//! Offset Face on the end of a prism whose upright rounds meet each other at a very blunt edge
//! (#36673).

use super::*;
use cad_geom::det::DetMath;
use std::f64::consts::PI;

/// A pentagon's corners, 7.7 from the centre.
fn corners() -> Vec<[f64; 2]> {
    (0..5).map(|i| 0.3 + 2.0 * PI * f64::from(i) / 5.0).map(|t| [7.7 * t.det_cos(), 7.7 * t.det_sin()]).collect()
}

/// The area the five rounds of radius 6.3 leave of that pentagon. They are larger than the circle
/// that fits in it (6.229), so no flat is left: each side is met by two rounds, whose centres lie
/// `c` past the axis from their corners. A round is the sector of half angle `b` about its centre
/// less the two triangles between that centre and the axis: `r² b - c r sin b`.
fn outline() -> f64 {
    let (r, a) = (6.3_f64, PI / 5.0);
    let c = r / a.det_cos() - 7.7;
    let b = a - (c * a.det_sin() / r).det_asin();
    5.0 * (r * r * b - c * r * b.det_sin())
}

/// The only body's volume and number of faces.
fn prism(s: &mut Session) -> (f64, u64) {
    let m = run(s, "inspect.measure", json!({}));
    assert_eq!(m["body_count"], 1, "{m}");
    let b = &m["bodies"][0];
    (b["volume_mm3"].as_f64().unwrap(), b["faces"].as_u64().unwrap())
}

fn extent(height: u32) -> Value {
    json!({"convention": "total_distance", "direction": "positive", "distance": height.to_string()})
}

/// The end moved out 1 makes the same outline 1 taller, whatever the height. Neighbouring rounds
/// meet at about 1 degree, and the moved arcs end on the upright edge between them. Before, each arc
/// ended where it crossed the next round to within the tolerance, up to 6.5e-5 apart in a corner, and
/// the check refused the body at about half of these heights.
#[test]
fn a_prism_whose_large_rounds_meet_is_offset_at_every_height() {
    for height in [5, 10, 12, 20, 25, 30, 31, 35, 40, 50, 80] {
        let mut s = Session::default();
        let ends = corners();
        let mut points = vec![json!({"fixed": true, "id": "origin", "pos": [0, 0]})];
        points.extend(ends.iter().enumerate().map(|(i, p)| {
            let id = if i == 0 { "l1.start".to_owned() } else { format!("l{i}.end") };
            json!({"fixed": false, "id": id, "pos": p})
        }));
        let curves: Vec<Value> =
            (0..5).map(|i| json!({"a": i + 1, "b": (i + 1) % 5 + 1, "construction": false, "id": format!("l{}", i + 1), "type": "line"})).collect();
        run(
            &mut s,
            "timeline.add",
            json!({"feature": {"id": 1, "name": "S", "type": "sketch", "suppressed": false, "plane": {"name": "XY", "type": "origin"},
                "sketch": {"constraints": [], "counters": {"l": 5}, "points": points, "curves": curves}}}),
        );
        run(
            &mut s,
            "timeline.add",
            json!({"feature": {"id": 2, "name": "E", "type": "extrude", "suppressed": false, "operation": "new_body", "body_names": ["B"],
                "param_names": ["d1"], "profiles": {"type": "all"}, "sketch": 1, "extent": extent(height)}}),
        );
        let edges: Vec<[f64; 3]> = ends.iter().map(|p| [p[0], p[1], f64::from(height) / 2.0]).collect();
        run(&mut s, "solid.fillet", json!({"body": "B", "edges": edges, "radius": 6.3, "fit": "reduce"}));
        run(&mut s, "solid.offset_face", json!({"faces": [[0, 0, height]], "distance": 1}));
        let (volume, faces) = prism(&mut s);
        let want = outline() * f64::from(height + 1);
        assert!(rel(volume, want) < 1e-6 && faces == 7, "{height} high: {volume} with {faces} faces, against {want}");
    }
}

/// `offset-prism-large-rounds-0.69.0.sc`, saved by SolidCraft 0.69.0: that prism 12 high, its end
/// moved out 1. 0.69.0 reduced the rounds to the circle that fits, 6.229, and left flats between
/// them. A round keeps the size it was saved with while its edges and faces are the same (#36476),
/// so the design opens and rebuilds with 6.229 and nothing is said. Another height changes them:
/// the rounds then get the size asked for, 6.3, their warning names both sizes, and the Offset
/// Face builds at every height, where it was refused at some. Back at 12 the rounds are 6.229
/// again: 5 R² sin(2π/5) / 2 - r² (5 tan(π/5) - π) of the section.
#[test]
fn a_prism_with_large_rounds_offset_by_0_69_0_takes_another_height() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/offset-prism-large-rounds-0.69.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let said = s.settle_recheck(true).join(" ");
    assert!(!said.contains("differently"), "{said}");
    let fillet = s.doc.features.iter().find(|f| matches!(f.kind, solidcraft_doc::FeatureKind::Fillet { .. })).unwrap().id;
    let reduced = 2.5 * 7.7 * 7.7 * (0.4 * PI).det_sin() - 6.229 * 6.229 * (5.0 * (PI / 5.0).det_tan() - PI);
    let built = |s: &mut Session, height: u32, section: f64, faces: u64| {
        let errors: Vec<_> = s.model.results.iter().filter_map(|r| r.error.clone()).collect();
        assert!(errors.is_empty(), "{height} high: {errors:?}");
        let (volume, count) = prism(s);
        let want = section * f64::from(height + 1);
        assert!(rel(volume, want) < 1e-6 && count == faces, "{height} high: {volume} with {count} faces, against {want}");
        s.model.result(fillet).and_then(|r| r.warning.clone()).unwrap_or_default()
    };
    built(&mut s, 12, reduced, 12);
    let mut again = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
    built(&mut again, 12, reduced, 12);
    for height in [5, 10, 25, 31, 80] {
        run(&mut s, "timeline.edit", json!({"feature": "E", "set": {"extent": extent(height)}}));
        let warning = built(&mut s, height, outline(), 7);
        assert!(warning.contains("6.229") && warning.contains("6.3"), "{height} high: {warning}");
    }
    run(&mut s, "timeline.edit", json!({"feature": "E", "set": {"extent": extent(12)}}));
    built(&mut s, 12, reduced, 12);
}

/// The volume of an M12 rod 4 long, its top edge chamfered 1.25 and threaded along its whole length,
/// after every face but the bottom moves out by `moved`.
///
/// A slice across a screw is the same figure at every height, turned, so at the radius r the ridge
/// fills the share `2 w / P` of the circle, w its half width along the axis: `P/16 + (6 - r) / sqrt 3`
/// before the move. The flank's normal there is `(r / sqrt 3, -p, r) / D` along the radius, the turn
/// and the axis, with `p = P / 2 pi` and `D² = 4 r² / 3 + p²`. The point moved along it is at the
/// radius `hypot(a, b)`, turned by `atan2(b, a)`, and turning it back along the screw gives the half
/// width there. The core and the crest move by `moved`, the top too, and the chamfer's cone by
/// `sqrt 2 moved` along the axis.
fn chamfered_thread(moved: f64) -> f64 {
    let (crest, pitch, height) = (6.0_f64, 1.75_f64, 4.0_f64);
    let (slope, p) = (3f64.sqrt().recip(), pitch / (2.0 * PI));
    let root = crest - 5.0 / 16.0 * pitch * 3f64.sqrt();
    let top = |r: f64| (height + moved).min(height + moved * 2f64.sqrt() + crest - 1.25 - r);
    // The moved flank at the radius it started at: its radius and its half width there.
    let flank = |r: f64| {
        let d = (4.0 / 3.0 * r * r + p * p).sqrt();
        let (a, b) = (r + moved * slope * r / d, -moved * p / d);
        (a.det_hypot(b), pitch / 16.0 + (crest - r) * slope + moved * r / d - p * b.det_atan2(a))
    };
    let half_width = |r: f64| {
        let (mut lo, mut hi) = (root - 1.0, crest + 1.0);
        for _ in 0..60 {
            let mid = f64::midpoint(lo, hi);
            if flank(mid).0 < r { lo = mid } else { hi = mid }
        }
        flank(lo).1
    };
    // Simpson's rule, on each side of the chamfer's rim, where the slope of `top` jumps.
    let integral = |from: f64, to: f64, f: &dyn Fn(f64) -> f64| {
        let step = (to - from) / 200.0;
        let weight = |i: i32| if i == 0 || i == 200 { 1.0 } else { f64::from(2 + 2 * (i % 2)) };
        (0..=200).map(|i| weight(i) * f(from + step * f64::from(i))).sum::<f64>() * step / 3.0
    };
    let shell = |r: f64| 2.0 * PI * r * top(r);
    let ridge = |r: f64| shell(r) * 2.0 * half_width(r) / pitch;
    let (core, rim) = (root + moved, crest - 1.25 + moved * (2f64.sqrt() - 1.0));
    integral(0.0, rim, &shell) + integral(rim, core, &shell) + integral(core, crest + moved, &ridge)
}

/// #16866: `chamfered-thread-offset-refused-0.69.0.sc`, saved by SolidCraft 0.69.0: that rod, all its
/// faces but the bottom moved in 0.1 with Offset Face. 0.69.0 refused the move, because it had no
/// bound for how far the flanks run on to a chamfer, and saved the rod as it was. The rod is hidden,
/// which keeps the file's preview picture small.
///
/// The design opens as saved, the note says Rod came out differently, and Undo shows it moved.
#[test]
fn a_chamfered_threads_offset_refused_by_0_69_0_builds_when_opened() {
    let (saved, rebuilt) = (chamfered_thread(0.0), chamfered_thread(-0.1));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/chamfered-thread-offset-refused-0.69.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    assert!(rel(volume(&mut s), saved) < 1e-6, "shown as saved: {}", volume(&mut s));
    let said = s.settle_recheck(true).join(" ");
    assert!(said.contains("Rod came out differently"), "{said}");
    assert!(rel(volume(&mut s), saved) < 1e-6, "kept as saved: {}", volume(&mut s));
    run(&mut s, "edit.undo", json!({}));
    assert!(s.model.results.iter().all(|r| r.error.is_none()), "{:?}", s.model.results);
    assert!(rel(volume(&mut s), rebuilt) < 1e-6, "rebuilt: {} against {rebuilt}", volume(&mut s));
}
