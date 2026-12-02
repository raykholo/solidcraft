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
    let Node::Boolean { op: BooleanOp::Difference, children, .. } = &d.tree[0] else { panic!("difference") };
    assert!(matches!(children[0], Node::Primitive3 { shape: Primitive3::Cube { size: [20., 10., 3.], .. }, .. }));
    assert!(matches!(children[1], Node::Primitive3 { shape: Primitive3::Cylinder { r1: 2., r2: 2., .. }, .. }));
}
#[test]
fn transforms_and_patterns() {
    let d = run("translate([1,2,3]) scale([2,3,4]) cube();");
    let Node::Transform { matrix, child, .. } = &d.tree[0] else { panic!("translation") };
    assert_eq!(matrix[0][3], 1.);
    let Node::Transform { matrix: scale, .. } = child.as_ref() else { panic!("scale") };
    assert_eq!(scale[2][2], 4.);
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
    let limits = Limits { recursion: 24, ..Limits::default() };
    assert!(read("module forever(){forever();} forever();", limits, &mut Refuse).expect_err("depth").message.contains("recursion"));
    let limits = Limits { iterations: 10, ..Limits::default() };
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
        let limits = Limits { steps: 1000, iterations: 100, ast_depth: 24, recursion: 24, ..Limits::default() };
        assert!(std::panic::catch_unwind(|| read(&s, limits, &mut Refuse)).is_ok());
    }
}

#[test]
fn geometry_modifiers() {
    let d = run("cube(2); %sphere(5); *cube(8); #cube(3);");
    assert_eq!(d.tree.len(), 2);
    assert!(matches!(d.tree[0], Node::Primitive3 { shape: Primitive3::Cube { size: [2., 2., 2.], .. }, .. }));
    let d = run("!cube(1); %sphere(5); cube(9); !sphere(2);");
    assert_eq!(d.tree.len(), 1);
    assert!(matches!(d.tree[0], Node::Primitive3 { shape: Primitive3::Cube { size: [1., 1., 1.], .. }, .. }));
    let d = run("translate([8,0,0]) { !cube(1); sphere(); } cube(9);");
    assert!(matches!(d.tree[0], Node::Primitive3 { .. }));
}
#[test]
fn matrix_products_and_dimensions() {
    let d = run(
        "m=[[1,0],[0,2]]; v=m*[3,4]; a=[3,4]*m; b=m*m; c=3*m; dot=[3,4]*[2,5]; bad=m*[1]; ragged=[[1],[2,3]]*[1]; bad2=[1,2]*[[1,2,3]]; bad3=m*[[1,2,3]];",
    );
    let nums = |v: &[f64]| Value::List(v.iter().copied().map(Value::Number).collect());
    assert_eq!(d.params[1].value, nums(&[3., 8.]));
    assert_eq!(d.params[2].value, nums(&[3., 8.]));
    assert_eq!(d.params[3].value, Value::List(vec![nums(&[1., 0.]), nums(&[0., 4.])]));
    assert_eq!(d.params[4].value, Value::List(vec![nums(&[3., 0.]), nums(&[0., 6.])]));
    assert_eq!(d.params[5].value, Value::Number(26.));
    assert!(d.params[6..].iter().all(|p| p.value == Value::Undef));
    assert!(d.diagnostics.iter().any(|d| d.kind == "arithmetic"));
}
#[test]
fn named_and_hex_colors() {
    for (s, rgba) in [
        ("red", [1., 0., 0., 1.]),
        ("ReBeccAPurple", [0.4, 0.2, 0.6, 1.]),
        ("#f80", [1., 8. / 15., 0., 1.]),
        ("#ff8800", [1., 136. / 255., 0., 1.]),
        ("#f808", [1., 8. / 15., 0., 8. / 15.]),
        ("#ff880080", [1., 136. / 255., 0., 128. / 255.]),
    ] {
        let d = run(&format!("color(\"{s}\") cube();"));
        let Node::Color { rgba: actual, .. } = &d.tree[0] else { panic!("color") };
        assert_eq!(*actual, rgba);
    }
    let d = run("color(\"navy\", 0.25) cube();");
    assert!(matches!(d.tree[0], Node::Color { rgba: [0., 0., _, 0.25], .. }));
    let d = run("color(\"unknown\") cube(); color(\"#ggg\") sphere();");
    assert!(d.losses.is_empty());
    assert_eq!(d.diagnostics.iter().filter(|d| d.kind == "color").count(), 2);
    assert!(d.tree.iter().all(|n| matches!(n, Node::Boolean { .. })));
}
#[test]
fn argument_provenance() {
    let d = run("module box(w){ cube([w, w/2, 3]); } width=20; box(width);");
    let source = &d.tree[0].sources()["size"];
    assert_eq!(source.expr, "[w, w/2, 3]");
    assert_eq!(source.param_expr.as_deref(), Some("[(width), (width)/2, 3]"));
    assert_eq!(source.refs, ["width"]);
    assert!(source.items[2].refs.is_empty());
    let d = run("width=20; { local=width/2; let(w=local+1) cube(w); }");
    let source = &d.tree[0].sources()["size"];
    assert_eq!(source.refs, ["width"]);
    assert_eq!(source.param_expr.as_deref(), Some("((width/2)+1)"));
    let d = run("width=20; cube(let(x=width/2) x); cube(3);");
    assert_eq!(d.tree[0].sources()["size"].param_expr.as_deref(), Some("(width/2)"));
    assert!(d.tree[1].sources()["size"].refs.is_empty());
    assert_eq!(d.tree[1].sources()["size"].param_expr.as_deref(), Some("3"));
    let d = run("width=20; function f(x)=x+width; cube(f(width));");
    assert_eq!(d.tree[0].sources()["size"].refs, ["width"]);
    assert!(d.tree[0].sources()["size"].param_expr.is_none());
}
#[test]
fn pattern_and_profile_provenance() {
    let d = run("count=4; pitch=5; for(i=[0:count-1]) translate([i*pitch,0,0]) cube(2);");
    let Node::Pattern { sources, child, count, .. } = &d.tree[0] else { panic!("pattern") };
    assert_eq!(*count, 4);
    assert_eq!(sources["range"].expr, "[0:count-1]");
    assert_eq!(sources["range"].refs, ["count"]);
    assert!(sources["range"].param_expr.is_some());
    assert_eq!(child.sources()["v"].expr, "[i*pitch,0,0]");
    assert!(child.sources()["v"].param_expr.is_none());
    let d = run("w=2; polygon([[0,0],[w,0],[0,w]]); polyhedron(points=[[0,0,0],[w,0,0]],faces=[]); resize([w,0,0]) cube();");
    for node in &d.tree[..2] {
        assert_eq!(node.sources()["points"].refs, ["w"]);
        assert!(!node.sources()["points"].items.is_empty());
    }
    assert_eq!(d.tree[2].sources()["newsize"].refs, ["w"]);
}
#[test]
fn provenance_expansion_is_bounded() {
    let mut s = String::from("p=1; {");
    s.push_str("a0=p;");
    for i in 1..80 {
        s.push_str(&format!("a{i}=a{}+a{};", i - 1, i - 1));
    }
    s.push_str("cube(a79); }");
    let d = run(&s);
    assert!(d.tree[0].sources()["size"].param_expr.is_none());
    assert_eq!(d.tree[0].sources()["size"].refs, ["p"]);
}
#[test]
fn rectangular_matrix_products() {
    let d = run("a=[[1,2,3],[4,5,6]]*[2,3,4]; b=[2,3]*[[1,2,3],[4,5,6]]; c=[[1,2,3]]*[[1,2],[3,4],[5,6]];");
    let nums = |v: &[f64]| Value::List(v.iter().copied().map(Value::Number).collect());
    assert_eq!(d.params[0].value, nums(&[20., 47.]));
    assert_eq!(d.params[1].value, nums(&[14., 19., 24.]));
    assert_eq!(d.params[2].value, Value::List(vec![nums(&[22., 28.])]));
}
#[test]
fn all_transform_argument_sources() {
    for (call, keys) in [
        ("translate([p,0,0])", vec!["v"]),
        ("rotate(a=p,v=[0,0,1])", vec!["a", "v"]),
        ("scale([p,1,1])", vec!["v"]),
        ("mirror([p,0,0])", vec!["v"]),
        ("multmatrix([[1,0,0,p],[0,1,0,0],[0,0,1,0],[0,0,0,1]])", vec!["m"]),
        ("resize([p,0,0])", vec!["newsize"]),
    ] {
        let d = run(&format!("p=2; {call} cube();"));
        for key in keys {
            assert!(d.tree[0].sources().contains_key(key));
        }
    }
    let d = run("p=2; let($special=p) translate([$special,0,0]) cube();");
    assert!(d.tree[0].sources()["v"].param_expr.is_none());
    assert_eq!(d.tree[0].sources()["v"].refs, ["p"]);
}
#[test]
fn builtin_and_parenthesized_provenance() {
    let d = run("width=20; cube([sin(width), (width+1)*2, let(w=width/2) w]);");
    let source = &d.tree[0].sources()["size"];
    assert_eq!(source.expr, "[sin(width), (width+1)*2, let(w=width/2) w]");
    assert_eq!(source.param_expr.as_deref(), Some("[sin(width), (width+1)*2, (width/2)]"));
    assert_eq!(source.refs, ["width"]);
    let Node::Primitive3 { shape: Primitive3::Cube { size, .. }, .. } = d.tree[0] else { panic!("cube") };
    assert_eq!(size[2], 10.);
}

#[test]
fn version_and_echo_compatibility() {
    let d = run(r#"
        v = version();
        assert(v == [2021, 1, 0]);
        assert(version_num() == v[0]*10000 + v[1]*100 + v[2]);
        echo();
        echo(version=version(), number=version_num(), "hello", true, undef, [1, [2]]);
        echo("child") cube(2);
        cube(3);
    "#);
    assert_eq!(d.tree.len(), 2);
    assert_eq!(d.diagnostics.iter().filter(|d| d.kind == "echo").count(), 3);
    let empty = run("echo(version=version());");
    assert!(empty.tree.is_empty());
}
