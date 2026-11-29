//! Generic sandbox regressions, moved from the generator tests.
use serde_json::json;
use solidcraft_script::*;
struct Empty;
impl Profile for Empty {
    fn register(&self, _: &mut Engine) {}
}
fn script(source: &str) -> Result<Runtime, ScriptError> {
    Runtime::compile(source, &Empty, Control::default())
}
fn resolve(runtime: &Runtime) -> Result<Dynamic, ScriptError> {
    runtime.call("resolve", json!({}), Dynamic::UNIT).map_err(|e| map_error(*e))
}
#[test]
fn runaway_scripts_stop_with_a_limit_not_a_hang() {
    for src in [
        "fn resolve(f) { loop { } }",
        "fn resolve(f) { let i = 0; while true { i += 1; } }",
        "fn resolve(f) { resolve(f) }",
        r#"fn resolve(f) { let s = "x"; loop { s += s; } }"#,
        "fn resolve(f) { let a = []; loop { a.push(1); } }",
        "fn resolve(f) { let m = #{}; let i = 0; loop { m[i.to_string()] = i; i += 1; } }",
    ] {
        let s = script(src).unwrap();
        let e = resolve(&s).unwrap_err();
        assert!(matches!(e, ScriptError::Limit(_)), "{src}: {e:?}");
    }
}

#[test]
fn deep_expressions_and_oversized_scripts_are_refused_when_compiled() {
    let deep = format!("fn resolve(f) {{ {}1{} }}", "(".repeat(200), ")".repeat(200));
    assert!(script(&deep).is_err());
    let big = format!("fn resolve(f) {{ 1 }} // {}", "x".repeat(40 * 1024));
    assert!(matches!(script(&big), Err(ScriptError::Limit(_))));
    assert!(script("fn resolve(f) {").is_err());
}

#[test]
fn a_script_cannot_reach_files_modules_eval_or_the_clock() {
    for src in [
        r#"import "other" as o; fn resolve(f) { 1 }"#,
        r#"fn resolve(f) { eval("1 + 1") }"#,
        r#"fn resolve(f) { timestamp() }"#,
        r#"fn resolve(f) { open("/etc/passwd") }"#,
    ] {
        match script(src) {
            Err(_) => {}
            Ok(s) => assert!(resolve(&s).is_err(), "{src}"),
        }
    }
}

#[test]
fn stop_and_deadline_cannot_be_caught() {
    for control in [Control { deadline: Some(std::sync::Arc::new(|| true)), ..Control::default() }, {
        let control = Control::default();
        control.cancel();
        control
    }] {
        let runtime = Runtime::compile("fn resolve(f) { try { loop {} } catch (e) { 1 } }", &Empty, control).unwrap();
        assert_eq!(resolve(&runtime).unwrap_err(), ScriptError::Cancelled);
    }
}
#[test]
fn errors_keep_positions_and_values_have_a_depth_cap() {
    assert!(matches!(script("fn resolve( {"), Err(ScriptError::Compile { line: Some(_), .. })));
    let runtime = script(
        "fn resolve(f) {
 missing()
}",
    )
    .unwrap();
    assert!(matches!(resolve(&runtime), Err(ScriptError::Runtime { line: Some(_), .. })));
    let mut value = Dynamic::UNIT;
    for _ in 0..18 {
        value = Dynamic::from_array(vec![value]);
    }
    assert!(from_dynamic(&value, 0).is_err());
}
