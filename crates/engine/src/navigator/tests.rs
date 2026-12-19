use super::*;
use serde_json::json;
use solidcraft_io::safe_zip::File;

fn session_with_box(length: f64, width: f64, height: f64) -> Session {
    let mut s = Session::default();
    s.execute("solid.box", &json!({"length": length, "width": width, "height": height})).unwrap();
    s
}

fn first_body(s: &Session) -> String {
    s.world_state().unwrap().bodies[0].name.clone()
}

fn decl(id: &str, source: &str) -> NavigatorDecl {
    serde_json::from_value(json!({"id": id, "source": source})).unwrap()
}

fn files(list: Vec<(&str, Vec<u8>)>) -> Vec<File> {
    list.into_iter().map(|(path, bytes)| File { path: path.to_string(), bytes }).collect()
}

fn design_bytes(s: &Session) -> Vec<u8> {
    solidcraft_io::write_design_container(&s.doc).unwrap()
}

#[test]
fn an_exported_file_reads_back_to_the_same_drawing() {
    let s = session_with_box(40.0, 20.0, 10.0);
    let shape = snapshot_of(&s, &first_body(&s)).unwrap();
    let bytes = file_bytes("Little box", &shape, Some(Texture::Themed)).unwrap();
    let package = files(vec![("box.json", bytes)]);
    let loaded = load(&decl("box", "box.json"), &read_from_files(&package)).unwrap();
    assert_eq!(loaded.name, "Little box");
    assert_eq!(loaded.texture, Some(Texture::Themed));
    assert_eq!(loaded.shape.mesh.positions, shape.mesh.positions);
    assert_eq!(loaded.shape.mesh.tri_face, shape.mesh.tri_face);
    assert_eq!(loaded.shape.mesh.edges.len(), shape.mesh.edges.len());
}

#[test]
fn a_design_source_is_read_into_the_snapshot_the_picker_makes() {
    let s = session_with_box(40.0, 20.0, 10.0);
    let body = first_body(&s);
    let package = files(vec![("door.sc", design_bytes(&s))]);
    let mut d = decl("door", "door.sc");
    d.body = Some(body.clone());
    d.anchors.insert("top".into(), [0.0, 0.0, 1.0]);
    let loaded = load(&d, &read_from_files(&package)).unwrap();
    let picked = snapshot_of(&s, &body).unwrap();
    assert_eq!(loaded.name, body);
    assert_eq!(loaded.shape.mesh.positions, picked.mesh.positions);
    assert_eq!(loaded.anchors.get("top"), Some(&[0.0, 0.0, 1.0]));
    assert_eq!(loaded.texture, None);
}

#[test]
fn a_design_source_needs_a_body_that_exists_and_fits() {
    let s = session_with_box(100.0, 10.0, 10.0);
    let body = first_body(&s);
    let package = files(vec![("a.sc", design_bytes(&s))]);
    let none = load(&decl("a", "a.sc"), &read_from_files(&package)).unwrap_err();
    assert!(none.contains("no body is named"), "{none}");
    let mut missing = decl("a", "a.sc");
    missing.body = Some("Nothing".into());
    assert!(load(&missing, &read_from_files(&package)).unwrap_err().contains("does not have"));
    let mut thin = decl("a", "a.sc");
    thin.body = Some(body);
    assert!(load(&thin, &read_from_files(&package)).unwrap_err().contains("too thin"));
}

#[test]
fn views_must_name_a_face_the_snapshot_has() {
    let s = session_with_box(40.0, 20.0, 10.0);
    let body = first_body(&s);
    let package = files(vec![("a.sc", design_bytes(&s))]);
    let mut d = decl("a", "a.sc");
    d.body = Some(body);
    d.views.insert("9999".into(), View { look: [0.0, -1.0, 0.0], up: None });
    let err = load(&d, &read_from_files(&package)).unwrap_err();
    assert!(err.contains("face 9999"), "{err}");
    d.views.clear();
    d.views.insert("0".into(), View { look: [0.0, -1.0, 0.0], up: Some([0.0, 0.0, 1.0]) });
    assert!(load(&d, &read_from_files(&package)).unwrap().views.contains_key(&0));
}

#[test]
fn files_over_the_limits_or_damaged_are_refused_with_a_reason() {
    let package = files(vec![
        ("big.json", vec![b' '; declared::MAX_JSON_BYTES + 1]),
        ("junk.json", b"not json".to_vec()),
        ("other.json", serde_json::to_vec(&json!({"format": "something-else/1", "name": "x", "body": {}})).unwrap()),
        ("empty.json", serde_json::to_vec(&json!({"format": declared::FORMAT, "name": "x", "body": {"name": "x"}})).unwrap()),
        ("what.txt", b"x".to_vec()),
    ]);
    let read = read_from_files(&package);
    for source in ["big.json", "junk.json", "other.json", "empty.json", "what.txt", "missing.json"] {
        let err = load(&decl("n", source), &read).unwrap_err();
        assert!(err.starts_with(source), "{err}");
    }
    let sc_limit = read_from_files(&package)("big.json", 10).unwrap_err();
    assert!(sc_limit.contains("larger"), "{sc_limit}");
}

#[test]
fn one_refused_navigator_leaves_the_others_and_problems_names_it() {
    let s = session_with_box(40.0, 20.0, 10.0);
    let shape = snapshot_of(&s, &first_body(&s)).unwrap();
    let package = files(vec![("ok.json", file_bytes("Fine", &shape, None).unwrap()), ("bad.json", b"{}".to_vec())]);
    let list = vec![decl("ok", "ok.json"), decl("bad", "bad.json")];
    let all = load_all(&list, &read_from_files(&package));
    assert!(all[0].1.is_ok());
    assert!(all[1].1.is_err());
    let problems = problems(&list, &package);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].0, "bad");
}

#[test]
fn export_refuses_what_the_picker_refuses() {
    let thin = session_with_box(100.0, 10.0, 10.0);
    assert_eq!(snapshot_of(&thin, &first_body(&thin)).unwrap_err(), "view_gizmo.too_thin");
    assert_eq!(snapshot_of(&thin, "Nothing").unwrap_err(), "view_gizmo.no_such_body");
    let s = session_with_box(40.0, 20.0, 10.0);
    let shape = snapshot_of(&s, &first_body(&s)).unwrap();
    assert!(file_bytes("", &shape, None).is_err());
    assert!(file_bytes(&"x".repeat(81), &shape, None).is_err());
}

#[test]
fn a_design_over_the_limit_or_a_snapshot_over_ten_thousand_triangles_is_refused() {
    let package = files(vec![("big.sc", vec![0; declared::MAX_SC_BYTES + 1])]);
    let mut d = decl("big", "big.sc");
    d.body = Some("Body1".into());
    let err = load(&d, &read_from_files(&package)).unwrap_err();
    assert!(err.starts_with("big.sc") && err.contains("larger than 16 MiB"), "{err}");
    let too_many = json!({"name": "x", "v": vec![0; 9], "t": vec![0; 3 * (MAX_TRIANGLES + 1)], "f": vec![0; MAX_TRIANGLES + 1]});
    assert!(Shape::read(&too_many).unwrap_err().contains("10,000"));
    let file = json!({"format": declared::FORMAT, "name": "Dense", "body": too_many});
    let package = files(vec![("dense.json", serde_json::to_vec(&file).unwrap())]);
    assert!(load(&decl("dense", "dense.json"), &read_from_files(&package)).is_err());
}
