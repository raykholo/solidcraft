//! Evaluation is bounded by deterministic work counters. Ordinary names are lexical;
//! the last assignment in each scope wins. Special `$` names follow the call environment.
use crate::{
    Limits, Resolver, Result, Span, error,
    ir::*,
    parser::{self, Argument, Expr, Expression as E, Statement, StatementKind as S},
};
use std::collections::BTreeMap;
type Env = BTreeMap<String, Value>;
#[derive(Clone)]
struct Definition {
    params: Vec<Argument>,
    body: Statement,
    env: Env,
}
struct Engine<'a> {
    limits: Limits,
    resolver: &'a mut dyn Resolver,
    doc: Document,
    steps: usize,
    iterations: usize,
    nodes: usize,
    depth: usize,
    includes: Vec<String>,
    modules: BTreeMap<String, Definition>,
    functions: BTreeMap<String, (Vec<Argument>, Expr, Env)>,
    children: Vec<Vec<Node>>,
}
pub fn evaluate(source: &str, limits: Limits, resolver: &mut dyn Resolver) -> Result<Document> {
    let ast = parser::parse(source, &limits)?;
    let mut e = Engine {
        limits,
        resolver,
        doc: Document::default(),
        steps: 0,
        iterations: 0,
        nodes: 0,
        depth: 0,
        includes: Vec::new(),
        modules: BTreeMap::new(),
        functions: BTreeMap::new(),
        children: Vec::new(),
    };
    let mut env = Env::new();
    env.insert("$fn".into(), Value::Number(0.));
    env.insert("$fa".into(), Value::Number(12.));
    env.insert("$fs".into(), Value::Number(2.));
    e.prepare(&ast, &mut env)?;
    for s in &ast {
        if let S::Assignment(name, expr) = &s.kind {
            let value = e.expr(expr, &env)?;
            let (customizer, group) = customizer(source, s.span);
            e.doc.params.push(Parameter {
                name: name.clone(),
                expression: source.get(expr.span.start..expr.span.end).unwrap_or_default().to_owned(),
                value,
                customizer,
                group,
            });
        }
    }
    e.doc.tree = e.block(&ast, &env)?;
    Ok(e.doc)
}
fn truth(v: &Value) -> bool {
    match v {
        Value::Undef => false,
        Value::Bool(b) => *b,
        Value::Number(n) => *n != 0.,
        Value::String(s) => !s.is_empty(),
        Value::List(v) => !v.is_empty(),
        Value::Function(_) => true,
    }
}
fn num(v: &Value) -> f64 {
    if let Value::Number(n) = v { *n } else { f64::NAN }
}
fn list(v: &Value) -> Vec<Value> {
    if let Value::List(v) = v { v.clone() } else { Vec::new() }
}
fn number(n: f64) -> Value {
    if n.is_finite() { Value::Number(n) } else { Value::Undef }
}
fn vector<const N: usize>(v: &Value, default: f64) -> [f64; N] {
    std::array::from_fn(|i| match v {
        Value::Number(n) => *n,
        Value::List(a) => a.get(i).map_or(default, num),
        _ => default,
    })
}
fn identity() -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| if i == j { 1. } else { 0. }))
}
fn union(children: Vec<Node>) -> Node {
    Node::Boolean { op: BooleanOp::Union, children }
}
fn customizer(source: &str, span: Span) -> (Option<Customizer>, Option<String>) {
    let prefix = source.get(..span.start).unwrap_or_default();
    let group = prefix.rsplit("/* [").next().filter(|s| s.contains("] */")).and_then(|s| s.split("] */").next()).map(str::to_owned);
    let suffix = source.get(span.end..).unwrap_or_default().lines().next().unwrap_or_default();
    let value = suffix.split_once("//").and_then(|(_, s)| s.trim().strip_prefix('[')).and_then(|s| s.split_once(']').map(|(a, _)| a));
    let c = value.map(|s| {
        let ns: Vec<f64> = s.split(':').filter_map(|x| x.trim().parse().ok()).collect();
        if ns.len() == 2 || ns.len() == 3 {
            Customizer::Range {
                min: ns.first().copied().unwrap_or(0.),
                step: if ns.len() == 3 { ns.get(1).copied() } else { None },
                max: ns.last().copied().unwrap_or(0.),
            }
        } else {
            Customizer::Choices(s.split(',').map(|s| s.trim().to_owned()).collect())
        }
    });
    (c, group)
}
impl Engine<'_> {
    fn tick(&mut self, span: Span) -> Result<()> {
        self.steps += 1;
        if self.steps > self.limits.steps { Err(error(span, "evaluation steps limit")) } else { Ok(()) }
    }
    fn enter(&mut self, span: Span) -> Result<()> {
        self.depth += 1;
        if self.depth > self.limits.recursion { Err(error(span, "recursion depth limit")) } else { Ok(()) }
    }
    fn bounded(&self, value: Value, span: Span) -> Result<Value> {
        match &value {
            Value::List(v) if v.len() > self.limits.list_length => return Err(error(span, "list length limit")),
            Value::String(v) if v.len() > self.limits.string_length => return Err(error(span, "string length limit")),
            _ => {}
        }
        Ok(value)
    }
    fn prepare(&mut self, stmts: &[Statement], env: &mut Env) -> Result<()> {
        // Resolve final assignments lazily through bounded repeated evaluation. This also
        // makes earlier calls see the final value in their lexical scope.
        for s in stmts {
            match &s.kind {
                S::Assignment(n, e) => {
                    let v = self.expr(e, env)?;
                    env.insert(n.clone(), v);
                }
                S::Function { name, params, body } => {
                    self.functions.insert(name.clone(), (params.clone(), body.clone(), env.clone()));
                }
                _ => {}
            }
        }
        for s in stmts {
            match &s.kind {
                S::Definition { name, params, body } => {
                    self.modules.insert(name.clone(), Definition { params: params.clone(), body: *body.clone(), env: env.clone() });
                }
                S::Function { name, params, body } => {
                    self.functions.insert(name.clone(), (params.clone(), body.clone(), env.clone()));
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn block(&mut self, stmts: &[Statement], env: &Env) -> Result<Vec<Node>> {
        let mut local = env.clone();
        self.prepare(stmts, &mut local)?;
        let mut out = Vec::new();
        for s in stmts {
            out.extend(self.statement(s, &local)?);
        }
        Ok(out)
    }
    fn bind(&mut self, params: &[Argument], args: &[Argument], lexical: &Env, caller: &Env) -> Result<Env> {
        let mut env = lexical.clone();
        for (n, v) in caller {
            if n.starts_with('$') {
                env.insert(n.clone(), v.clone());
            }
        }
        for (i, p) in params.iter().enumerate() {
            if let Some(n) = &p.name {
                let a = args.iter().find(|a| a.name.as_ref() == Some(n)).or_else(|| args.get(i).filter(|a| a.name.is_none()));
                let v = if let Some(a) = a { self.expr(&a.value, caller)? } else { self.expr(&p.value, &env)? };
                env.insert(n.clone(), v);
            }
        }
        Ok(env)
    }
    fn expr(&mut self, e: &Expr, env: &Env) -> Result<Value> {
        self.tick(e.span)?;
        self.enter(e.span)?;
        let value = match &e.kind {
            E::Literal(v) => v.clone(),
            E::Name(n) => env.get(n).cloned().unwrap_or(Value::Undef),
            E::Vector(es) => {
                let mut values = Vec::new();
                for e in es {
                    let v = self.expr(e, env)?;
                    if matches!(e.kind, E::Comprehension(..)) {
                        values.extend(list(&v));
                    } else {
                        values.push(v);
                    }
                    if values.len() > self.limits.list_length {
                        return Err(error(e.span, "list length limit"));
                    }
                }
                Value::List(values)
            }
            E::Range(a, s, b) => {
                let start = num(&self.expr(a, env)?);
                let end = num(&self.expr(b, env)?);
                let step = if let Some(s) = s { num(&self.expr(s, env)?) } else { 1. };
                if !start.is_finite() || !end.is_finite() || !step.is_finite() || step == 0. {
                    return Err(error(e.span, "invalid range step"));
                }
                let count = ((end - start) / step).floor() + 1.;
                if count > self.limits.iterations.saturating_sub(self.iterations) as f64 {
                    return Err(error(e.span, "loop iterations limit"));
                }
                if count > self.limits.list_length as f64 {
                    return Err(error(e.span, "list length limit"));
                }
                Value::List((0..count.max(0.) as usize).map(|i| number(start + step * i as f64)).collect())
            }
            E::Unary(op, a) => {
                let v = self.expr(a, env)?;
                match op.as_str() {
                    "!" => Value::Bool(!truth(&v)),
                    "-" => number(-num(&v)),
                    _ => v,
                }
            }
            E::Binary(op, a, b) => {
                let a = self.expr(a, env)?;
                if op == "&&" && !truth(&a) {
                    Value::Bool(false)
                } else if op == "||" && truth(&a) {
                    Value::Bool(true)
                } else {
                    let b = self.expr(b, env)?;
                    let x = num(&a);
                    let y = num(&b);
                    match op.as_str() {
                        "+" | "-" | "*" | "/" => arithmetic(op, &a, &b),
                        "%" => number(x % y),
                        "^" | "**" => number(x.powf(y)),
                        "==" => Value::Bool(a == b),
                        "!=" => Value::Bool(a != b),
                        "<" => Value::Bool(x < y),
                        ">" => Value::Bool(x > y),
                        "<=" => Value::Bool(x <= y),
                        ">=" => Value::Bool(x >= y),
                        "&&" | "||" => Value::Bool(truth(&b)),
                        _ => Value::Undef,
                    }
                }
            }
            E::Ternary(c, a, b) => {
                let c = self.expr(c, env)?;
                self.expr(if truth(&c) { a } else { b }, env)?
            }
            E::Index(a, i) => {
                let a = self.expr(a, env)?;
                let i = num(&self.expr(i, env)?);
                if i < 0. || !i.is_finite() {
                    Value::Undef
                } else {
                    match a {
                        Value::List(v) => v.get(i as usize).cloned().unwrap_or(Value::Undef),
                        Value::String(s) => s.chars().nth(i as usize).map(|c| Value::String(c.to_string())).unwrap_or(Value::Undef),
                        _ => Value::Undef,
                    }
                }
            }
            E::Member(a, n) => {
                let v = self.expr(a, env)?;
                let i = match n.as_str() {
                    "x" => 0,
                    "y" => 1,
                    "z" => 2,
                    _ => usize::MAX,
                };
                list(&v).get(i).cloned().unwrap_or(Value::Undef)
            }
            E::Function(params, body) => {
                let name = format!("@{}", e.span.start);
                self.functions.insert(name.clone(), (params.clone(), *body.clone(), env.clone()));
                Value::Function(name)
            }
            E::Call(f, args) => {
                let name = if let E::Name(n) = &f.kind {
                    match env.get(n) {
                        Some(Value::Function(s)) => s.clone(),
                        _ => n.clone(),
                    }
                } else {
                    match self.expr(f, env)? {
                        Value::Function(s) => s,
                        _ => String::new(),
                    }
                };
                if let Some((params, body, lexical)) = self.functions.get(&name).cloned() {
                    let local = self.bind(&params, args, &lexical, env)?;
                    self.expr(&body, &local)?
                } else {
                    let mut vs = Vec::new();
                    for a in args {
                        vs.push(self.expr(&a.value, env)?);
                    }
                    self.builtin(&name, &vs, e.span)?
                }
            }
            E::Comprehension(kind, args, body) => {
                if kind == "each" {
                    self.expr(body, env)?
                } else if kind == "if" {
                    let c = if let Some(a) = args.first() { truth(&self.expr(&a.value, env)?) } else { false };
                    if c {
                        let v = self.expr(body, env)?;
                        if matches!(body.kind, E::Comprehension(..)) { v } else { Value::List(vec![v]) }
                    } else if let Some(a) = args.get(1) {
                        let v = self.expr(&a.value, env)?;
                        if matches!(a.value.kind, E::Comprehension(..)) { v } else { Value::List(vec![v]) }
                    } else {
                        Value::List(Vec::new())
                    }
                } else {
                    let mut values = Vec::new();
                    for local in self.environments(args, env, kind == "let", e.span)? {
                        let v = self.expr(body, &local)?;
                        if matches!(body.kind, E::Comprehension(..)) {
                            values.extend(list(&v));
                        } else {
                            values.push(v);
                        }
                        if values.len() > self.limits.list_length {
                            return Err(error(e.span, "list length limit"));
                        }
                    }
                    Value::List(values)
                }
            }
        };
        self.depth -= 1;
        self.bounded(value, e.span)
    }
    fn environments(&mut self, args: &[Argument], env: &Env, single: bool, span: Span) -> Result<Vec<Env>> {
        let mut envs = vec![env.clone()];
        for a in args {
            let mut next = Vec::new();
            for env in envs {
                let v = self.expr(&a.value, &env)?;
                let values = if single { vec![v] } else { list(&v) };
                for v in values {
                    self.iterations += 1;
                    if self.iterations > self.limits.iterations {
                        return Err(error(span, "loop iterations limit"));
                    }
                    let mut e = env.clone();
                    if let Some(n) = &a.name {
                        e.insert(n.clone(), v);
                    }
                    next.push(e);
                }
            }
            envs = next;
        }
        Ok(envs)
    }
    fn builtin(&mut self, name: &str, args: &[Value], span: Span) -> Result<Value> {
        let undef = Value::Undef;
        let a = args.first().unwrap_or(&undef);
        let b = args.get(1).unwrap_or(&undef);
        let x = num(a);
        let y = num(b);
        let v = match name {
            "abs" => number(x.abs()),
            "sign" => number(if x == 0. { 0. } else { x.signum() }),
            "sin" => number(x.to_radians().sin()),
            "cos" => number(x.to_radians().cos()),
            "tan" => number(x.to_radians().tan()),
            "asin" => number(x.asin().to_degrees()),
            "acos" => number(x.acos().to_degrees()),
            "atan" => number(x.atan().to_degrees()),
            "atan2" => number(x.atan2(y).to_degrees()),
            "floor" => number(x.floor()),
            "ceil" => number(x.ceil()),
            "round" => number(x.round()),
            "sqrt" => number(x.sqrt()),
            "pow" => number(x.powf(y)),
            "exp" => number(x.exp()),
            "ln" => number(x.ln()),
            "log" => number(x.log10()),
            "min" | "max" => {
                let v = if args.len() == 1 { list(a) } else { args.to_vec() };
                let ns = v.iter().map(num);
                number(if name == "min" { ns.fold(f64::INFINITY, f64::min) } else { ns.fold(f64::NEG_INFINITY, f64::max) })
            }
            "len" => number(match a {
                Value::List(v) => v.len() as f64,
                Value::String(s) => s.chars().count() as f64,
                _ => f64::NAN,
            }),
            "concat" => {
                let mut out = Vec::new();
                for a in args {
                    if let Value::List(v) = a {
                        out.extend(v.clone());
                    } else {
                        out.push(a.clone());
                    }
                    if out.len() > self.limits.list_length {
                        return Err(error(span, "list length limit"));
                    }
                }
                Value::List(out)
            }
            "str" => {
                let mut s = String::new();
                for a in args {
                    s.push_str(&display(a));
                    if s.len() > self.limits.string_length {
                        return Err(error(span, "string length limit"));
                    }
                }
                Value::String(s)
            }
            "chr" => {
                let v = if matches!(a, Value::List(_)) { list(a) } else { vec![a.clone()] };
                Value::String(v.iter().filter_map(|v| char::from_u32(num(v) as u32)).collect())
            }
            "ord" => match a {
                Value::String(s) => s.chars().next().map(|c| number(c as u32 as f64)).unwrap_or(Value::Undef),
                _ => Value::Undef,
            },
            "norm" => number(list(a).iter().map(|v| num(v).powi(2)).sum::<f64>().sqrt()),
            "cross" => {
                let a = vector::<3>(a, 0.);
                let b = vector::<3>(b, 0.);
                Value::List(vec![number(a[1] * b[2] - a[2] * b[1]), number(a[2] * b[0] - a[0] * b[2]), number(a[0] * b[1] - a[1] * b[0])])
            }
            "is_num" => Value::Bool(matches!(a, Value::Number(_))),
            "is_string" => Value::Bool(matches!(a, Value::String(_))),
            "is_list" => Value::Bool(matches!(a, Value::List(_))),
            "is_undef" => Value::Bool(matches!(a, Value::Undef)),
            "is_bool" => Value::Bool(matches!(a, Value::Bool(_))),
            "is_function" => Value::Bool(matches!(a, Value::Function(_))),
            "search" => Value::List(list(b).iter().enumerate().filter(|(_, v)| *v == a).map(|(i, _)| number(i as f64)).collect()),
            "lookup" => {
                let mut rows: Vec<(f64, f64)> = list(b)
                    .iter()
                    .filter_map(|r| {
                        let r = list(r);
                        Some((num(r.first()?), num(r.get(1)?)))
                    })
                    .collect();
                rows.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut result = rows.last().map_or(Value::Undef, |r| number(r.1));
                if let Some(first) = rows.first() {
                    if x <= first.0 {
                        result = number(first.1);
                    } else {
                        for pair in rows.windows(2) {
                            if let [a, b] = pair
                                && x >= a.0
                                && x <= b.0
                            {
                                result = number(a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0));
                                break;
                            }
                        }
                    }
                }
                result
            }
            "echo" | "assert" => {
                self.doc.diagnostics.push(Diagnostic { kind: name.into(), message: args.iter().map(display).collect::<Vec<_>>().join(", "), span });
                if name == "assert" && !truth(a) {
                    return Err(error(span, "assertion failed"));
                }
                Value::Undef
            }
            _ => return Err(error(span, format!("unknown function {name}"))),
        };
        self.bounded(v, span)
    }
    fn statement(&mut self, s: &Statement, env: &Env) -> Result<Vec<Node>> {
        self.tick(s.span)?;
        self.enter(s.span)?;
        let out = match &s.kind {
            S::Empty | S::Assignment(..) | S::Definition { .. } | S::Function { .. } => Vec::new(),
            S::Block(ss) => self.block(ss, env)?,
            S::Modifier(m, child) => {
                if m == "*" {
                    Vec::new()
                } else {
                    self.doc.losses.push(Loss {
                        kind: format!("modifier {m}"),
                        reason: "visual/root modifier is not represented".into(),
                        span: s.span,
                    });
                    self.statement(child, env)?
                }
            }
            S::If(c, a, b) => {
                if truth(&self.expr(c, env)?) {
                    self.statement(a, env)?
                } else if let Some(b) = b {
                    self.statement(b, env)?
                } else {
                    Vec::new()
                }
            }
            S::Loop(kind, args, body) => {
                let mut out = Vec::new();
                for local in self.environments(args, env, kind == "let", s.span)? {
                    out.extend(self.statement(body, &local)?);
                }
                if kind == "for"
                    && let Some(pattern) = pattern(args, body, &out)
                {
                    out = vec![pattern];
                }
                if kind == "intersection_for" { vec![Node::Boolean { op: BooleanOp::Intersection, children: out }] } else { out }
            }
            S::Include { path, use_only } => {
                if self.includes.len() >= self.limits.include_depth {
                    return Err(error(s.span, "include depth limit"));
                }
                if self.includes.contains(path) {
                    return Err(error(s.span, "include cycle"));
                }
                let text = self.resolver.resolve(path).map_err(|m| error(s.span, m))?;
                let ast = parser::parse(&text, &self.limits)?;
                self.includes.push(path.clone());
                let out = if *use_only {
                    let defs: Vec<Statement> = ast.into_iter().filter(|s| matches!(s.kind, S::Definition { .. } | S::Function { .. })).collect();
                    let mut local = env.clone();
                    self.prepare(&defs, &mut local)?;
                    Vec::new()
                } else {
                    self.block(&ast, env)?
                };
                self.includes.pop();
                out
            }
            S::Call(name, args, body) => {
                if name == "children" {
                    let children = self.children.last().cloned().unwrap_or_default();
                    if let Some(a) = args.first() {
                        let index = num(&self.expr(&a.value, env)?) as usize;
                        children.get(index).cloned().into_iter().collect()
                    } else {
                        children
                    }
                } else if let Some(def) = self.modules.get(name).cloned() {
                    let children = self.statement(body, env)?;
                    let mut local = self.bind(&def.params, args, &def.env, env)?;
                    local.insert("$children".into(), number(children.len() as f64));
                    self.children.push(children);
                    let out = self.statement(&def.body, &local)?;
                    self.children.pop();
                    out
                } else {
                    let mut values = Vec::new();
                    for a in args {
                        values.push((a.name.clone(), self.expr(&a.value, env)?));
                    }
                    if name == "echo" || name == "assert" {
                        self.builtin(name, &values.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(), s.span)?;
                        self.statement(body, env)?
                    } else {
                        let children = self.statement(body, env)?;
                        vec![self.node(name, &values, children, env, s.span)?]
                    }
                }
            }
        };
        self.depth -= 1;
        Ok(out)
    }
    fn node(&mut self, name: &str, args: &[(Option<String>, Value)], children: Vec<Node>, env: &Env, span: Span) -> Result<Node> {
        self.nodes += 1;
        if self.nodes > self.limits.nodes {
            return Err(error(span, "CSG nodes limit"));
        }
        let get = |n: &str, i: usize, default: Value| -> Value {
            args.iter()
                .find(|(k, _)| k.as_deref() == Some(n))
                .or_else(|| args.get(i).filter(|(k, _)| k.is_none()))
                .map_or(default, |(_, v)| v.clone())
        };
        let n = |key: &str, i: usize, d: f64| num(&get(key, i, number(d)));
        let b = |key: &str, i: usize| truth(&get(key, i, Value::Bool(false)));
        let facets = Facets {
            fn_: get("$fn", usize::MAX, env.get("$fn").cloned().unwrap_or(Value::Undef)),
            fa: get("$fa", usize::MAX, env.get("$fa").cloned().unwrap_or(Value::Undef)),
            fs: get("$fs", usize::MAX, env.get("$fs").cloned().unwrap_or(Value::Undef)),
        };
        let radius = |r: &str, d: &str, i: usize, default: f64| {
            let diameter = get(d, usize::MAX, Value::Undef);
            if matches!(diameter, Value::Number(_)) { num(&diameter) / 2. } else { n(r, i, default) }
        };
        let node = match name {
            "cube" => Node::Primitive3 { shape: Primitive3::Cube { size: vector(&get("size", 0, number(1.)), 1.), center: b("center", 1) }, facets },
            "sphere" => Node::Primitive3 { shape: Primitive3::Sphere { r: radius("r", "d", 0, 1.) }, facets },
            "cylinder" => {
                let r = radius("r", "d", usize::MAX, 1.);
                Node::Primitive3 {
                    shape: Primitive3::Cylinder {
                        h: n("h", 0, 1.),
                        r1: radius("r1", "d1", 1, r),
                        r2: radius("r2", "d2", 2, r),
                        center: b("center", 3),
                    },
                    facets,
                }
            }
            "polyhedron" => Node::Primitive3 {
                shape: Primitive3::Polyhedron { points: list(&get("points", 0, Value::Undef)), faces: list(&get("faces", 1, Value::Undef)) },
                facets,
            },
            "square" => {
                Node::Primitive2 { shape: Primitive2::Square { size: vector(&get("size", 0, number(1.)), 1.), center: b("center", 1) }, facets }
            }
            "circle" => Node::Primitive2 { shape: Primitive2::Circle { r: radius("r", "d", 0, 1.) }, facets },
            "polygon" => Node::Primitive2 {
                shape: Primitive2::Polygon { points: list(&get("points", 0, Value::Undef)), paths: list(&get("paths", 1, Value::Undef)) },
                facets,
            },
            "union" | "difference" | "intersection" => Node::Boolean {
                op: match name {
                    "difference" => BooleanOp::Difference,
                    "intersection" => BooleanOp::Intersection,
                    _ => BooleanOp::Union,
                },
                children,
            },
            "translate" | "scale" | "rotate" | "mirror" | "multmatrix" => {
                let mut matrix = identity();
                let v = get(
                    if name == "rotate" {
                        "a"
                    } else if name == "multmatrix" {
                        "m"
                    } else {
                        "v"
                    },
                    0,
                    Value::Undef,
                );
                match name {
                    "translate" => {
                        let v = vector::<3>(&v, 0.);
                        for i in 0..3 {
                            matrix[i][3] = v[i];
                        }
                    }
                    "scale" => {
                        let v = vector::<3>(&v, 1.);
                        for i in 0..3 {
                            matrix[i][i] = v[i];
                        }
                    }
                    "multmatrix" => {
                        let rows = list(&v);
                        for (i, row) in rows.iter().take(4).enumerate() {
                            matrix[i] = vector(row, 0.);
                        }
                    }
                    "mirror" => {
                        let v = vector::<3>(&v, 0.);
                        let norm = v.iter().map(|x| x * x).sum::<f64>();
                        if norm == 0. || !norm.is_finite() {
                            return Err(error(span, "invalid mirror normal"));
                        }
                        for i in 0..3 {
                            for j in 0..3 {
                                matrix[i][j] -= 2. * v[i] * v[j] / norm;
                            }
                        }
                    }
                    _ => {
                        if let Value::List(_) = &v {
                            let angles = vector::<3>(&v, 0.);
                            for (axis, angle) in angles.iter().enumerate() {
                                let mut r = identity();
                                let (s, c) = angle.to_radians().sin_cos();
                                let i = (axis + 1) % 3;
                                let j = (axis + 2) % 3;
                                r[i][i] = c;
                                r[j][j] = c;
                                r[i][j] = -s;
                                r[j][i] = s;
                                matrix = multiply(r, matrix);
                            }
                        } else {
                            let axis = get("v", 1, Value::List(vec![number(0.), number(0.), number(1.)]));
                            let axis = vector::<3>(&axis, 0.);
                            let norm = axis.iter().map(|x| x * x).sum::<f64>().sqrt();
                            if norm == 0. || !norm.is_finite() {
                                return Err(error(span, "invalid rotation axis"));
                            }
                            let u = axis.map(|x| x / norm);
                            let (s, c) = num(&v).to_radians().sin_cos();
                            for i in 0..3 {
                                for j in 0..3 {
                                    matrix[i][j] = c * (if i == j { 1. } else { 0. }) + (1. - c) * u[i] * u[j];
                                }
                            }
                            matrix[0][1] -= s * u[2];
                            matrix[0][2] += s * u[1];
                            matrix[1][0] += s * u[2];
                            matrix[1][2] -= s * u[0];
                            matrix[2][0] -= s * u[1];
                            matrix[2][1] += s * u[0];
                        }
                    }
                }
                if matrix.iter().flatten().any(|n| !n.is_finite()) {
                    return Err(error(span, "nonfinite transform"));
                }
                {
                    let child = if children.len() == 1 { children.into_iter().next().unwrap_or_else(|| union(Vec::new())) } else { union(children) };
                    if let Node::Transform { matrix: inner, child } = child {
                        Node::Transform { matrix: multiply(matrix, inner), child }
                    } else {
                        Node::Transform { matrix, child: Box::new(child) }
                    }
                }
            }
            "color" => {
                let v = get("c", 0, Value::Undef);
                let rgba = if matches!(v, Value::List(_)) {
                    let mut c = vector::<4>(&v, 1.);
                    c[3] = n("alpha", 1, c[3]);
                    c
                } else {
                    return self.unsupported(name, "named colors are not yet resolved", children, span);
                };
                Node::Color { rgba, child: Box::new(union(children)) }
            }
            "linear_extrude" => Node::LinearExtrude {
                height: n("height", 0, 1.),
                center: b("center", 1),
                twist: n("twist", usize::MAX, 0.),
                slices: n("slices", usize::MAX, 20.).max(0.) as usize,
                scale: vector(&get("scale", usize::MAX, number(1.)), 1.),
                child2d: Box::new(union(children)),
            },
            "rotate_extrude" => Node::RotateExtrude { angle: n("angle", usize::MAX, 360.), child2d: Box::new(union(children)) },
            "projection" => Node::Projection { cut: b("cut", 0), child: Box::new(union(children)) },
            _ => {
                return self.unsupported(
                    name,
                    if name == "resize" {
                        "requires child bounds"
                    } else if name == "render" {
                        "render retained as pass-through"
                    } else {
                        "module has no exact IR representation"
                    },
                    children,
                    span,
                );
            }
        };
        Ok(node)
    }
    fn unsupported(&mut self, kind: &str, reason: &str, children: Vec<Node>, span: Span) -> Result<Node> {
        self.doc.losses.push(Loss { kind: kind.into(), reason: reason.into(), span });
        Ok(Node::Unsupported { kind: kind.into(), reason: reason.into(), children })
    }
}
fn multiply(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}
fn display(v: &Value) -> String {
    match v {
        Value::Undef => "undef".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::List(v) => format!("[{}]", v.iter().map(display).collect::<Vec<_>>().join(", ")),
        Value::Function(_) => "function".into(),
    }
}

// Only a single affine translate or scalar Z rotation with invariant children qualifies.
// Comparing all evaluated children also prevents loop-dependent radii from being compressed.
fn pattern(args: &[Argument], body: &Statement, nodes: &[Node]) -> Option<Node> {
    if args.len() != 1 || nodes.len() < 2 {
        return None;
    }
    let var = args.first()?.name.as_ref()?;
    let S::Call(name, params, _) = &body.kind else {
        return None;
    };
    if name != "translate" && name != "rotate" {
        return None;
    }
    let expression = &params.first()?.value;
    if !affine(expression, var) {
        return None;
    }
    if name == "rotate" && matches!(expression.kind, E::Vector(_)) {
        return None;
    }
    let Node::Transform { matrix: first, child } = nodes.first()? else {
        return None;
    };
    let Node::Transform { matrix: second, .. } = nodes.get(1)? else {
        return None;
    };
    for node in nodes {
        let Node::Transform { child: other, .. } = node else {
            return None;
        };
        if other != child {
            return None;
        }
    }
    let mut inverse = identity();
    for i in 0..3 {
        for j in 0..3 {
            inverse[i][j] = first[j][i];
        }
    }
    for row in inverse.iter_mut().take(3) {
        row[3] = -(0..3).map(|j| row[j] * first[j][3]).sum::<f64>();
    }
    let step = multiply(*second, inverse);
    // Nonuniform numeric vectors are not a single pattern.
    let mut predicted = *first;
    for node in nodes {
        let Node::Transform { matrix, .. } = node else {
            return None;
        };
        if matrix.iter().flatten().zip(predicted.iter().flatten()).any(|(a, b)| (a - b).abs() > 1e-10) {
            return None;
        }
        predicted = multiply(step, predicted);
    }
    Some(Node::Pattern {
        kind: if name == "translate" { PatternKind::Linear } else { PatternKind::Circular },
        count: nodes.len(),
        step,
        child: Box::new(Node::Transform { matrix: *first, child: child.clone() }),
    })
}
fn affine(e: &Expr, var: &str) -> bool {
    match &e.kind {
        E::Literal(Value::Number(_)) => true,
        E::Name(n) => n == var,
        E::Vector(v) => v.iter().all(|e| affine(e, var)),
        E::Unary(_, a) => affine(a, var),
        E::Binary(op, a, b) if op == "+" || op == "-" => affine(a, var) && affine(b, var),
        E::Binary(op, a, b) if op == "*" => {
            (matches!(a.kind, E::Literal(Value::Number(_))) && affine(b, var)) || (matches!(b.kind, E::Literal(Value::Number(_))) && affine(a, var))
        }
        E::Binary(op, a, b) if op == "/" => affine(a, var) && matches!(b.kind, E::Literal(Value::Number(_))),
        _ => false,
    }
}

fn arithmetic(op: &str, a: &Value, b: &Value) -> Value {
    match (a, b) {
        (Value::List(a), Value::List(b)) if op == "+" || op == "-" => {
            if a.len() != b.len() {
                Value::Undef
            } else {
                Value::List(a.iter().zip(b).map(|(a, b)| arithmetic(op, a, b)).collect())
            }
        }
        (Value::List(a), Value::Number(_)) if op == "*" || op == "/" => Value::List(a.iter().map(|a| arithmetic(op, a, b)).collect()),
        (Value::Number(_), Value::List(b)) if op == "*" => Value::List(b.iter().map(|b| arithmetic(op, a, b)).collect()),
        (Value::List(a), Value::List(b)) if op == "*" && a.len() == b.len() && a.iter().chain(b).all(|v| matches!(v, Value::Number(_))) => {
            number(a.iter().zip(b).map(|(a, b)| num(a) * num(b)).sum())
        }
        (Value::Number(a), Value::Number(b)) => number(match op {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "/" => a / b,
            _ => f64::NAN,
        }),
        _ => Value::Undef,
    }
}
