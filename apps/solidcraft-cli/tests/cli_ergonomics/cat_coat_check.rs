//! SolidCat coat files through `solidcraft-cli cat check-coat` (kept apart so the file it extends can change upstream).
use super::*;

// Exercise the same headless entry point used by the desktop --check-coat flag.
#[test]
fn check_coat_examples_and_bad_files() {
    let scratch = Scratch::new("coat");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/solidcat/coats");
    for entry in std::fs::read_dir(&examples).unwrap() {
        let path = entry.unwrap().path();
        assert_eq!(path.extension().unwrap(), "json");
        let coat: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let output = cli().args(["cat", "check-coat"]).arg(&path).output().unwrap();
        assert_eq!(output.status.code(), Some(0));
        let name = coat["name"].as_str().unwrap();
        let expected = match coat["breed"].as_str() {
            Some("lion") => "ok: Lion (breed: lion, size: 1.6)\n".to_owned(),
            Some("tiger") => "ok: Tiger (breed: tiger, size: 1.6)\n".to_owned(),
            Some(breed) if breed != "house" => format!("ok: {name} (breed: {breed}, size: 1)\n"),
            _ => format!("ok: {name}\n"),
        };
        assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
        assert!(output.stderr.is_empty());
    }
    let original: Value = serde_json::from_slice(&std::fs::read(examples.join("default.json")).unwrap()).unwrap();
    let mut version = original.clone();
    version["solidcat_coat"] = json!(2);
    let mut colour = original.clone();
    colour["stripes"] = json!("#zzz");
    let mut markings = original.clone();
    markings["markings"] = json!([{}, {}, {}, {}]);
    let mut unknown = original.clone();
    unknown["surprise"] = json!(true);
    let mut multiline_key = original.clone();
    multiline_key["surprise\nfield"] = json!(true);
    for (text, expected) in [
        ("not JSON".to_owned(), "coat: expected ident at line 1 column 2"),
        (String::new(), "coat: EOF while parsing a value at line 1 column 0"),
        (version.to_string(), "solidcat_coat: This coat needs a newer SolidCat"),
        (colour.to_string(), "stripes: use a colour like #a85a1c"),
        (markings.to_string(), "markings: at most 3 items"),
        (unknown.to_string(), "surprise: unknown field"),
        (multiline_key.to_string(), "surprise field: unknown field"),
    ] {
        let path = scratch.0.join("bad.json");
        std::fs::write(&path, text).unwrap();
        let output = cli().args(["cat", "check-coat"]).arg(&path).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert_eq!(String::from_utf8(output.stderr).unwrap(), format!("{expected}\n"));
    }
}
