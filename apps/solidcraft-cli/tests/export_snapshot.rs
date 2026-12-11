//! `export-snapshot`: a design saved by the CLI, written as the exchange snapshot at the
//! parameter values given, the same bytes every time; a failing feature or a bad parameter
//! fails the command and writes nothing.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("solidcraft-export-snapshot-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    /// A `w` × 20 × 10 mm block with a 2 mm fillet radius `r` on one edge, saved as a design.
    fn design(&self) -> PathBuf {
        let script = self.0.join("block.json");
        let commands = json!({"commands": [
            {"command": "parameters.add", "params": {"name": "w", "expression": "20 mm"}},
            {"command": "parameters.add", "params": {"name": "r", "expression": "2 mm"}},
            {"command": "solid.box", "params": {"length": "w", "width": 20, "height": 10}},
            {"command": "solid.fillet", "params": {"edges": [[10, 0, 10]], "radius": "r"}},
        ]});
        std::fs::write(&script, commands.to_string()).unwrap();
        let saved = self.0.join("block.sc");
        let out = cli().arg("run").arg(&script).arg("--quiet").arg("--save").arg(&saved).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        saved
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_solidcraft-cli"))
}

fn export(design: &Path, out: &Path, extra: &[&str]) -> std::process::Output {
    cli().arg("export-snapshot").arg(design).arg("--out").arg(out).args(extra).output().unwrap()
}

fn largest_x(snapshot: &Value) -> f64 {
    snapshot["bodies"][0]["positions"].as_array().unwrap().iter().map(|p| p[0].as_f64().unwrap()).fold(f64::MIN, f64::max)
}

#[test]
fn export_snapshot_writes_the_design_at_the_values_given() {
    let dir = Scratch::new();
    let design = dir.design();
    let (a, b, wide) = (dir.0.join("a.json"), dir.0.join("b.json"), dir.0.join("wide.json"));
    for out in [&a, &b] {
        let o = export(&design, out, &[]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    let text = std::fs::read(&a).unwrap();
    assert_eq!(text, std::fs::read(&b).unwrap(), "the same bytes every time");
    let snapshot: Value = serde_json::from_slice(&text).unwrap();
    assert_eq!((snapshot["schema"].as_u64(), snapshot["unit"].as_str()), (Some(1), Some("mm")));
    let faces = snapshot["bodies"][0]["faces"].as_array().unwrap();
    assert_eq!(faces.len(), 7, "six planes and the fillet");
    assert!(faces.iter().any(|f| f["surface"]["type"] == "cylinder" && (f["surface"]["radius"].as_f64().unwrap() - 2.0).abs() < 1e-9));
    assert!((largest_x(&snapshot) - 20.0).abs() < 1e-9);

    let o = export(&design, &wide, &["--param", "w=35", "--param", "r=1.5 mm", "--relative-tolerance", "1e-4"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let wide: Value = serde_json::from_slice(&std::fs::read(&wide).unwrap()).unwrap();
    assert!((largest_x(&wide) - 35.0).abs() < 1e-9);
    let names = |s: &Value| s["bodies"][0]["faces"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&snapshot), names(&wide), "face names stay");
    let w = wide["parameters"].as_array().unwrap().iter().find(|p| p["name"] == "w").unwrap();
    assert_eq!(w["value"]["quantity"]["length"].as_f64(), Some(35.0));
    assert!(snapshot["bodies"][0].get("record").is_none_or(Value::is_null), "no record unless asked");

    // `--record`: each body's exact B-rep, as many faces as the body lists.
    let exact = dir.0.join("exact.json");
    let o = export(&design, &exact, &["--record"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let exact: Value = serde_json::from_slice(&std::fs::read(&exact).unwrap()).unwrap();
    assert_eq!(exact["bodies"][0]["record"]["faces"].as_array().map(Vec::len), Some(7));
    // A switch before the design path is still a switch.
    let first = dir.0.join("first.json");
    let o = cli().arg("export-snapshot").arg("--record").arg(&design).arg("--out").arg(&first).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(std::fs::read(&first).unwrap(), std::fs::read(dir.0.join("exact.json")).unwrap());
}

#[test]
fn export_snapshot_refuses_what_it_cannot_write() {
    let dir = Scratch::new();
    let design = dir.design();
    let out = dir.0.join("out.json");
    for extra in [
        &["--param", "r=50 mm"][..],
        &["--param", "nope=1"][..],
        &["--param", "w"][..],
        &["--param", "w=NaN"][..],
        &["--tolerance", "0"][..],
        &["--tolerance", "0.1", "--relative-tolerance", "1e-4"][..],
        &["--body", "Body7"][..],
        &["--color", "red"][..],
    ] {
        let o = export(&design, &out, extra);
        assert_eq!(o.status.code(), Some(1), "{extra:?}");
        assert!(!out.exists(), "{extra:?}");
    }
    // The failing fillet is named.
    let o = export(&design, &out, &["--param", "r=50 mm"]);
    assert!(String::from_utf8_lossy(&o.stderr).contains("Fillet1"), "{}", String::from_utf8_lossy(&o.stderr));
    // A second file is named, not left out without a word.
    let o = export(&design, &out, &["second.sc"]);
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("export-snapshot takes one design, and `second.sc` is a second one"), "{stderr}");
    assert!(!out.exists());
    let o = cli().arg("export-snapshot").arg(&design).output().unwrap();
    assert_eq!(o.status.code(), Some(1), "--out is required");
}

/// `--suppress` rebuilds without the fillet (six planar faces); `--edits` cuts the block in two at
/// x = 5; a bad edits file fails and writes nothing.
#[test]
fn export_snapshot_applies_suppressions_and_edits() {
    let dir = Scratch::new();
    let design = dir.design();
    let out = dir.0.join("plain.json");
    assert!(export(&design, &out, &[]).status.success());
    let plain: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let fillet = plain["features"].as_array().unwrap().iter().find(|f| f["kind_name"] == "fillet").unwrap()["id"].as_u64().unwrap();
    let out = dir.0.join("sharp.json");
    let r = export(&design, &out, &["--suppress", &format!("F{fillet}")]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let sharp: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(sharp["bodies"][0]["faces"].as_array().unwrap().len(), 6);
    assert_eq!(sharp["edits"][0]["edit"]["suppress"], fillet);
    let edits = dir.0.join("edits.json");
    std::fs::write(&edits, r#"[{"partition": {"name": "Mid", "plane": {"point": [5, 0, 0], "normal": [1, 0, 0]}}}]"#).unwrap();
    let out = dir.0.join("cut.json");
    let r = export(&design, &out, &["--edits", edits.to_str().unwrap()]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let cut: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(cut["bodies"].as_array().unwrap().len(), 2);
    std::fs::write(&edits, r#"[{"explode": 1}]"#).unwrap();
    let out = dir.0.join("bad.json");
    assert!(!export(&design, &out, &["--edits", edits.to_str().unwrap()]).status.success());
    assert!(!export(&design, &out, &["--suppress", "Fx"]).status.success());
    assert!(!out.exists());
}

/// Add an exactly retraced exterior line to a command-built box's first loop.
fn box_with_exterior_spur(mut b: serde_json::Value) -> serde_json::Value {
    let first = b["faces"][0]["loops"][0]["edges"][0].clone();
    let edge = &b["edges"][first["edge"].as_u64().unwrap() as usize];
    let forward = first["forward"].as_bool().unwrap();
    let ends = edge["vertices"].as_array().unwrap();
    let a = ends[usize::from(!forward)].as_u64().unwrap() as usize;
    let c = ends[usize::from(forward)].as_u64().unwrap() as usize;
    let point = |i: usize| b["vertices"][i]["point"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
    let (pa, pc) = (point(a), point(c));
    let tip: Vec<_> = pa.iter().zip(&pc).map(|(a, c)| 2.0 * a - c).collect();
    let points = first["pcurve"]["points"].as_array().expect("box line pcurve");
    let (qa, qc) = if forward { (&points[0], &points[1]) } else { (&points[1], &points[0]) };
    let qa: Vec<_> = qa.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let qt: Vec<_> = qa.iter().zip(qc.as_array().unwrap()).map(|(a, c)| 2.0 * a - c.as_f64().unwrap()).collect();
    let vertex = b["vertices"].as_array().unwrap().len();
    let edge = b["edges"].as_array().unwrap().len();
    b["vertices"].as_array_mut().unwrap().push(serde_json::json!({"point": tip, "tolerance": 0.0}));
    b["edges"].as_array_mut().unwrap().push(serde_json::json!({
        "curve": {"kind": "line", "start": pa, "end": tip}, "interval": [0.0, 1.0],
        "vertices": [a, vertex], "tolerance": 0.0, "uses": []
    }));
    for (k, value) in qt.iter().enumerate() {
        if !b["faces"][0]["domain"].is_null() {
            let lo = b["faces"][0]["domain"][k][0].as_f64().unwrap().min(*value);
            let hi = b["faces"][0]["domain"][k][1].as_f64().unwrap().max(*value);
            b["faces"][0]["domain"][k] = serde_json::json!([lo, hi]);
        }
    }
    let pcurve = serde_json::json!({"kind": "spline", "knots": [0.0,0.0,1.0,1.0], "points": [qa, qt]});
    let uses = b["faces"][0]["loops"][0]["edges"].as_array_mut().unwrap();
    uses.insert(0, serde_json::json!({"edge": edge, "forward": false, "pcurve": pcurve}));
    uses.insert(0, serde_json::json!({"edge": edge, "forward": true, "pcurve": pcurve}));
    for e in b["edges"].as_array_mut().unwrap() {
        e["uses"] = serde_json::json!([]);
    }
    let mut radial = Vec::new();
    for (fi, f) in b["faces"].as_array().unwrap().iter().enumerate() {
        for (li, l) in f["loops"].as_array().unwrap().iter().enumerate() {
            for (pi, u) in l["edges"].as_array().unwrap().iter().enumerate() {
                radial.push((
                    u["edge"].as_u64().unwrap() as usize,
                    serde_json::json!({"face":fi,"loop":li,"position":pi,"upper":!u["forward"].as_bool().unwrap()}),
                ));
            }
        }
    }
    for (ei, u) in radial {
        b["edges"][ei]["uses"].as_array_mut().unwrap().push(u);
    }
    b
}

#[test]
fn export_snapshot_cancels_an_exterior_doubled_spur() {
    let dir = Scratch::new();
    let mut session = solidcraft_engine_app::session();
    session.execute("solid.box", &json!({"length":12,"width":8,"height":3})).unwrap();
    let state = std::sync::Arc::make_mut(&mut session.model.results.last_mut().unwrap().state);
    let body = &mut state.bodies[0].body;
    let record = box_with_exterior_spur(serde_json::to_value(body.record()).unwrap());
    *body = solidcraft_kernel::Body::from_record(serde_json::from_value(record).unwrap()).unwrap();
    let design = dir.0.join("spur.sc");
    session.execute("file.save_as", &json!({"path":design})).unwrap();
    let out = dir.0.join("spur.json");
    let result = export(&design, &out, &["--record"]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let snapshot: Value = serde_json::from_slice(&std::fs::read(out).unwrap()).unwrap();
    let b = &snapshot["bodies"][0];
    assert_eq!(b["record"]["edges"].as_array().unwrap().len(), 13, "the saved input still contains the spur");
    assert_eq!(b["closed"], true);
    for p in b["positions"].as_array().unwrap() {
        for (k, max) in [12.0, 8.0, 3.0].into_iter().enumerate() {
            let x = p[k].as_f64().unwrap();
            assert!(x >= 0.0 && x <= max, "no mesh vertex on the exterior spur: {p}");
        }
    }
}
