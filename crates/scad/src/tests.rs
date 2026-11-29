use super::*;
use ir::*;
struct Refuse;
impl Resolver for Refuse {
    fn resolve(&mut self, path: &str) -> std::result::Result<String, String> {
        Err(format!("refused {path}"))
    }
}
fn run(s: &str) -> Document {
    read(s, Limits::default(), &mut Refuse).expect("valid self-authored script")
}
#[test]
fn tokens_and_parser() {
    let t = lexer::lex("// comment\n$fn=1e-3; /* two */ echo(\"a\\n\");", &Limits::default()).expect("lex");
    assert!(t.iter().any(|t| matches!(t.kind,lexer::Kind::Number(n) if n==0.001)));
    assert!(t.iter().any(|t| t.span.line == 2 && t.span.column == 1));
    assert!(
        parser::parse("include <parts/foo.scad> use <lib.scad> function f(x)=x?x:0; module m(a=2) if(a) cube(); else sphere();", &Limits::default())
            .is_ok()
    );
    for s in ["/*", "\"", "cube(", "a=[1:];", "module x("] {
        assert!(parser::parse(s, &Limits::default()).is_err());
    }
}
#[test]
fn parametric_box() {
    let d = run("width=20; depth=width/2; difference(){cube([width,depth,3]); cylinder(h=3,r=2);}");
    assert_eq!(d.params[1].expression, "width/2");
    let Node::Boolean { op: BooleanOp::Difference, children } = &d.tree[0] else { panic!("difference") };
    assert!(matches!(children[0], Node::Primitive3 { shape: Primitive3::Cube { size: [20., 10., 3.], .. }, .. }));
    assert!(matches!(children[1], Node::Primitive3 { shape: Primitive3::Cylinder { r1: 2., r2: 2., .. }, .. }));
}
#[test]
fn transforms_and_patterns() {
    let d = run("translate([1,2,3]) scale([2,3,4]) cube();");
    let Node::Transform { matrix, .. } = &d.tree[0] else { panic!("translation") };
    assert_eq!(matrix[0][3], 1.);
    assert_eq!(matrix[2][2], 4.);
    for (s, kind) in
        [("for(i=[0:3]) translate([i*5,0,0]) cylinder();", PatternKind::Linear), ("for(i=[0:3]) rotate(i*90) cube();", PatternKind::Circular)]
    {
        let d = run(s);
        let Node::Pattern { kind: k, count, step, .. } = &d.tree[0] else { panic!("pattern") };
        assert_eq!(k, &kind);
        assert_eq!(*count, 4);
        if kind == PatternKind::Linear {
            assert_eq!(step[0][3], 5.);
        }
    }
    assert_eq!(run("for(i=[0:3]) translate([i*i,0,0]) cube();").tree.len(), 4);
}
#[test]
fn comments_and_children() {
    let d = run("/* [Shape] */\na=2; // [1:0.5:9]\nb=1; // [1, 2, 3]\nmodule copy(){echo($children);children();} copy(){cube();sphere();}");
    assert_eq!(d.params[0].group.as_deref(), Some("Shape"));
    assert!(matches!(d.params[0].customizer, Some(Customizer::Range { step: Some(0.5), .. })));
    assert!(matches!(d.params[1].customizer, Some(Customizer::Choices(_))));
    assert_eq!(d.tree.len(), 2);
    assert_eq!(d.diagnostics[0].message, "2");
}
#[test]
fn limits_and_losses() {
    let mut limits = Limits::default();
    limits.recursion = 24;
    assert!(read("module forever(){forever();} forever();", limits, &mut Refuse).expect_err("depth").message.contains("recursion"));
    let mut limits = Limits::default();
    limits.iterations = 10;
    assert!(read("for(i=[0:1000000000]) cube();", limits, &mut Refuse).expect_err("iterations").message.contains("iterations"));
    let d = run("hull(){cube();sphere();} text(\"hello\");");
    assert_eq!(d.losses.len(), 2);
    assert!(matches!(d.tree[0], Node::Unsupported { .. }));
}
#[test]
fn functions_scopes_and_comprehensions() {
    let d = run("a=1; a=5; function twice(x)=x*2; v=[for(i=[0:2]) i*2]; b=twice(a); module m(){sphere(r=$r);} let($r=3) m();");
    assert_eq!(d.params[3].value, Value::Number(10.));
    assert!(matches!(d.tree[0], Node::Primitive3 { shape: Primitive3::Sphere { r: 3. }, .. }));
}
#[test]
fn token_soup_never_panics() {
    let alphabet = b"ab01[]{}();=+-/*?:\"$.,!";
    let mut state = 71u32;
    for _ in 0..500 {
        let mut s = String::new();
        for _ in 0..80 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            s.push(alphabet[state as usize % alphabet.len()] as char);
        }
        let mut limits = Limits::default();
        limits.steps = 1000;
        limits.iterations = 100;
        limits.ast_depth = 24;
        limits.recursion = 24;
        assert!(std::panic::catch_unwind(|| read(&s, limits, &mut Refuse)).is_ok());
    }
}
