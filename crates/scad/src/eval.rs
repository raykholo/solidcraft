//! Evaluation is bounded by deterministic work counters. Ordinary names are lexical;
//! the last assignment in each scope wins. Special `$` names follow the call environment.
use crate::{
    Limits, Resolver, Result, Span, error,
    ir::*,
    parser::{self, Argument, Expr, Expression as E, Statement, StatementKind as S},
};
use std::collections::BTreeMap;
#[derive(Clone, Default)]
struct Env {
    values: BTreeMap<String, Value>,
    sources: BTreeMap<String, ArgSource>,
}
impl Env {
    fn new() -> Self {
        Self::default()
    }
}
impl std::ops::Deref for Env {
    type Target = BTreeMap<String, Value>;
    fn deref(&self) -> &Self::Target {
        &self.values
    }
}
impl std::ops::DerefMut for Env {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.values
    }
}
#[derive(Clone)]
struct Definition {
    params: Vec<Argument>,
    body: Statement,
    env: Env,
}
struct Engine<'a> {
    roots: Option<Vec<Node>>,
    root_seen: bool,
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
        roots: None,
        root_seen: false,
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
    for p in &e.doc.params {
        env.sources.insert(
            p.name.clone(),
            ArgSource { expr: p.name.clone(), param_expr: Some(p.name.clone()), refs: vec![p.name.clone()], items: Vec::new() },
        );
    }
    e.doc.tree = e.block(&ast, &env)?;
    if let Some(roots) = e.roots {
        e.doc.tree = roots;
    }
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
    Node::Boolean { sources: BTreeMap::new(), op: BooleanOp::Union, children }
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
    fn arg_source(&self, e: &Expr, env: &Env, depth: usize) -> ArgSource {
        let text = e.source.clone();
        let mut out = ArgSource { expr: text.clone(), param_expr: Some(text), refs: Vec::new(), items: Vec::new() };
        if depth >= 32 {
            out.param_expr = None;
            return out;
        }
        if let E::Comprehension(kind, args, body) = &e.kind
            && kind == "let"
        {
            let mut local = env.clone();
            for a in args {
                if let Some(n) = &a.name {
                    let source = self.arg_source(&a.value, &local, depth + 1);
                    local.sources.insert(n.clone(), source);
                }
            }
            let mut source = self.arg_source(body, &local, depth + 1);
            source.expr = out.expr;
            return source;
        }
        if let E::Name(n) = &e.kind {
            if let Some(s) = env.sources.get(n) {
                out.refs = s.refs.clone();
                out.items = s.items.clone();
                out.param_expr = s.param_expr.as_ref().map(|s| if s == n { s.clone() } else { format!("({s})") });
            } else {
                out.param_expr = None;
            }
            if n.starts_with('$') {
                out.param_expr = None;
            }
            if out.param_expr.as_ref().is_some_and(|s| !bounded_source(s)) {
                out.param_expr = None;
            }
            return out;
        }
        let mut children: Vec<&Expr> = Vec::new();
        match &e.kind {
            E::Vector(v) => children.extend(v),
            E::Range(a, s, b) => {
                children.push(a);
                if let Some(s) = s {
                    children.push(s);
                }
                children.push(b);
            }
            E::Unary(_, a) | E::Member(a, _) => children.push(a),
            E::Binary(_, a, b) | E::Index(a, b) => {
                children.push(a);
                children.push(b);
            }
            E::Ternary(a, b, c) => {
                children.push(a);
                children.push(b);
                children.push(c);
            }
            E::Call(f, args) => {
                out.refs.extend(self.arg_source(f, env, depth + 1).refs);
                children.extend(args.iter().map(|a| &a.value));
                let expressible_builtin = matches!(&f.kind, E::Name(n) if matches!(n.as_str(),
                    "abs" | "sign" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "atan2" |
                    "floor" | "ceil" | "round" | "sqrt" | "pow" | "exp" | "ln" | "log" |
                    "min" | "max" | "len" | "concat" | "str" | "chr" | "ord" | "norm" | "cross" |
                    "is_num" | "is_string" | "is_list" | "is_undef" | "is_bool" | "is_function" | "search" | "lookup")
                    && !self.functions.contains_key(n) && !matches!(env.get(n), Some(Value::Function(_))));
                if !expressible_builtin {
                    out.param_expr = None;
                }
                if let E::Name(n) = &f.kind
                    && let Some((params, body, lexical)) = self.functions.get(match env.get(n) {
                        Some(Value::Function(name)) => name,
                        _ => n,
                    })
                {
                    let mut local = lexical.clone();
                    for (i, p) in params.iter().enumerate() {
                        if let Some(n) = &p.name {
                            let a = args.iter().find(|a| a.name.as_ref() == Some(n)).or_else(|| args.get(i).filter(|a| a.name.is_none()));
                            let s = if let Some(a) = a {
                                self.arg_source(&a.value, env, depth + 1)
                            } else {
                                self.arg_source(&p.value, &local, depth + 1)
                            };
                            local.sources.insert(n.clone(), s);
                        }
                    }
                    out.refs.extend(self.arg_source(body, &local, depth + 1).refs);
                }
            }
            E::Comprehension(_, args, body) => {
                children.extend(args.iter().map(|a| &a.value));
                children.push(body);
                out.param_expr = None;
            }
            E::Function(_, _) => out.param_expr = None,
            E::Literal(_) | E::Name(_) => {}
        }
        // Replace from right to left to preserve byte offsets and original spacing.
        children.sort_by_key(|e| e.span.start);
        for child in children.into_iter().rev() {
            let s = self.arg_source(child, env, depth + 1);
            if matches!(e.kind, E::Vector(_)) {
                out.items.push(s.clone());
            }
            out.refs.extend(s.refs);
            if let (Some(text), Some(replacement)) = (&mut out.param_expr, s.param_expr) {
                let start = child.span.start.saturating_sub(e.span.start);
                let end = child.span.end.saturating_sub(e.span.start);
                if text.get(start..end).is_some() && text.len().saturating_add(replacement.len()) <= 4096 {
                    text.replace_range(start..end, &replacement);
                } else {
                    out.param_expr = None;
                }
            } else {
                out.param_expr = None;
            }
        }
        if out.param_expr.as_ref().is_some_and(|s| !bounded_source(s)) {
            out.param_expr = None;
        }
        out.items.reverse();
        out.refs.sort();
        out.refs.dedup();
        out
    }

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
                    let source = self.arg_source(e, env, 0);
                    env.sources.insert(n.clone(), source);
                    env.insert(n.clone(), v);
                }
                S::Function { name, params, body } => {
                    self.functions.insert(name.clone(), (params.clone(), body.clone(), env.clone()));
                }
                _ => {}
            }
        }
        if self.depth == 0 {
            for p in &self.doc.params {
                env.sources.insert(
                    p.name.clone(),
                    ArgSource { expr: p.name.clone(), param_expr: Some(p.name.clone()), refs: vec![p.name.clone()], items: Vec::new() },
                );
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
        for (n, v) in caller.iter() {
            if n.starts_with('$') {
                env.insert(n.clone(), v.clone());
                if let Some(source) = caller.sources.get(n) {
                    env.sources.insert(n.clone(), source.clone());
                }
            }
        }
        for (i, p) in params.iter().enumerate() {
            if let Some(n) = &p.name {
                let a = args.iter().find(|a| a.name.as_ref() == Some(n)).or_else(|| args.get(i).filter(|a| a.name.is_none()));
                let v = if let Some(a) = a { self.expr(&a.value, caller)? } else { self.expr(&p.value, &env)? };
                let source = if let Some(a) = a { self.arg_source(&a.value, caller, 0) } else { self.arg_source(&p.value, &env, 0) };
                env.sources.insert(n.clone(), source);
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
                    // A comprehension element adds what it generates; a `let` element whose body is a plain
                    // expression adds that one value (`[1, let(w = 2) w]` is `[1, 2]`).
                    let generates = match &e.kind {
                        E::Comprehension(kind, _, body) => kind != "let" || matches!(body.kind, E::Comprehension(..)),
                        _ => false,
                    };
                    if generates {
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
                        "+" | "-" | "*" | "/" => {
                            if op == "*" {
                                self.steps = self.steps.saturating_add(product_work(&a, &b));
                                if self.steps > self.limits.steps {
                                    return Err(error(e.span, "evaluation steps limit"));
                                }
                            }
                            let v = arithmetic(op, &a, &b);
                            if matches!(v, Value::Undef) {
                                self.doc.diagnostics.push(Diagnostic {
                                    kind: "arithmetic".into(),
                                    message: "incompatible arithmetic operands or dimensions".into(),
                                    span: e.span,
                                });
                            }
                            v
                        }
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
                if kind == "let" {
                    let locals = self.environments(args, env, true, e.span)?;
                    if let Some(local) = locals.first() { self.expr(body, local)? } else { Value::Undef }
                } else if kind == "each" {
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
                        let mut source = self.arg_source(&a.value, &env, 0);
                        if !single {
                            source.param_expr = None;
                            source.expr = n.clone();
                        }
                        e.sources.insert(n.clone(), source);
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
            // Advertise the language compatibility baseline, not the host package version.
            "version" => Value::List(vec![number(2021.), number(1.), number(0.)]),
            "version_num" => number(20210100.),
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
                if m == "*" || m == "%" {
                    Vec::new()
                } else {
                    let root = m == "!" && !self.root_seen;
                    if root {
                        self.root_seen = true;
                    }
                    let out = self.statement(child, env)?;
                    if root {
                        self.roots = Some(out.clone());
                    }
                    out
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
                    && let Some(mut pattern) = pattern(args, body, &out)
                {
                    if let Some(a) = args.first() {
                        pattern.sources_mut().insert("range".into(), self.arg_source(&a.value, env, 0));
                    }
                    out = vec![pattern];
                }
                if kind == "intersection_for" {
                    vec![Node::Boolean { sources: BTreeMap::new(), op: BooleanOp::Intersection, children: out }]
                } else {
                    out
                }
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
                        {
                            let mut node = self.node(name, &values, children, env, s.span)?;
                            for (i, a) in args.iter().enumerate() {
                                let key =
                                    a.name.clone().unwrap_or_else(|| argument_name(name, i).map(str::to_owned).unwrap_or_else(|| format!("arg{i}")));
                                node.sources_mut().insert(key, self.arg_source(&a.value, env, 0));
                            }
                            vec![node]
                        }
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
            "cube" => Node::Primitive3 {
                sources: BTreeMap::new(),
                shape: Primitive3::Cube { size: vector(&get("size", 0, number(1.)), 1.), center: b("center", 1) },
                facets,
            },
            "sphere" => Node::Primitive3 { sources: BTreeMap::new(), shape: Primitive3::Sphere { r: radius("r", "d", 0, 1.) }, facets },
            "cylinder" => {
                let r = radius("r", "d", usize::MAX, 1.);
                Node::Primitive3 {
                    sources: BTreeMap::new(),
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
                sources: BTreeMap::new(),
                shape: Primitive3::Polyhedron { points: list(&get("points", 0, Value::Undef)), faces: list(&get("faces", 1, Value::Undef)) },
                facets,
            },
            "square" => Node::Primitive2 {
                sources: BTreeMap::new(),
                shape: Primitive2::Square { size: vector(&get("size", 0, number(1.)), 1.), center: b("center", 1) },
                facets,
            },
            "circle" => Node::Primitive2 { sources: BTreeMap::new(), shape: Primitive2::Circle { r: radius("r", "d", 0, 1.) }, facets },
            "polygon" => Node::Primitive2 {
                sources: BTreeMap::new(),
                shape: Primitive2::Polygon { points: list(&get("points", 0, Value::Undef)), paths: list(&get("paths", 1, Value::Undef)) },
                facets,
            },
            "union" | "difference" | "intersection" => Node::Boolean {
                sources: BTreeMap::new(),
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
                    Node::Transform { sources: BTreeMap::new(), matrix, child: Box::new(child) }
                }
            }
            "color" => {
                let v = get("c", 0, Value::Undef);
                let rgba = if matches!(v, Value::List(_)) {
                    let mut c = vector::<4>(&v, 1.);
                    c[3] = n("alpha", 1, c[3]);
                    c
                } else if let Value::String(s) = &v
                    && let Some(mut rgba) = color_string(s)
                {
                    rgba[3] = n("alpha", 1, rgba[3]);
                    rgba
                } else {
                    self.doc.diagnostics.push(Diagnostic {
                        kind: "color".into(),
                        message: "unknown or invalid color; geometry retained without color".into(),
                        span,
                    });
                    return Ok(union(children));
                };
                Node::Color { sources: BTreeMap::new(), rgba, child: Box::new(union(children)) }
            }
            "linear_extrude" => Node::LinearExtrude {
                sources: BTreeMap::new(),
                height: n("height", 0, 1.),
                center: b("center", 1),
                twist: n("twist", usize::MAX, 0.),
                slices: n("slices", usize::MAX, 20.).max(0.) as usize,
                scale: vector(&get("scale", usize::MAX, number(1.)), 1.),
                child2d: Box::new(union(children)),
            },
            "rotate_extrude" => {
                Node::RotateExtrude { sources: BTreeMap::new(), angle: n("angle", usize::MAX, 360.), child2d: Box::new(union(children)) }
            }
            "projection" => Node::Projection { sources: BTreeMap::new(), cut: b("cut", 0), child: Box::new(union(children)) },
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
        Ok(Node::Unsupported { sources: BTreeMap::new(), kind: kind.into(), reason: reason.into(), children })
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
    let Node::Transform { matrix: first, child, .. } = nodes.first()? else {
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
        sources: BTreeMap::new(),
        kind: if name == "translate" { PatternKind::Linear } else { PatternKind::Circular },
        count: nodes.len(),
        step,
        child: Box::new(nodes.first()?.clone()),
    })
}
fn affine(e: &Expr, var: &str) -> bool {
    match &e.kind {
        E::Literal(Value::Number(_)) => true,
        E::Name(_) => true,
        E::Vector(v) => v.iter().all(|e| affine(e, var)),
        E::Unary(_, a) => affine(a, var),
        E::Binary(op, a, b) if op == "+" || op == "-" => affine(a, var) && affine(b, var),
        E::Binary(op, a, b) if op == "*" => affine(a, var) && affine(b, var) && (!uses_name(a, var) || !uses_name(b, var)),
        E::Binary(op, a, b) if op == "/" => affine(a, var) && affine(b, var) && !uses_name(b, var),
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
        (Value::List(a), Value::List(b)) if op == "*" => product(a, b),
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

fn argument_name(name: &str, i: usize) -> Option<&str> {
    let names: &[&str] = match name {
        "cube" | "square" => &["size", "center"],
        "sphere" | "circle" => &["r"],
        "cylinder" => &["h", "r1", "r2", "center"],
        "polygon" => &["points", "paths", "convexity"],
        "polyhedron" => &["points", "faces", "convexity"],
        "rotate" => &["a", "v"],
        "translate" | "scale" | "mirror" => &["v"],
        "multmatrix" => &["m"],
        "resize" => &["newsize", "auto"],
        "color" => &["c", "alpha"],
        "linear_extrude" => &["height", "center", "convexity", "twist", "slices", "scale"],
        "rotate_extrude" => &["angle", "convexity"],
        "projection" => &["cut"],
        _ => &[],
    };
    names.get(i).copied()
}

fn numeric_vector(v: &[Value]) -> bool {
    v.iter().all(|v| matches!(v, Value::Number(_)))
}
fn matrix_rows(v: &[Value]) -> Option<Vec<&[Value]>> {
    let rows: Option<Vec<_>> = v.iter().map(|v| if let Value::List(r) = v { Some(r.as_slice()) } else { None }).collect();
    let rows = rows?;
    let width = rows.first()?.len();
    if rows.iter().all(|r| r.len() == width && numeric_vector(r)) { Some(rows) } else { None }
}
fn product(a: &[Value], b: &[Value]) -> Value {
    let av = numeric_vector(a);
    let bv = numeric_vector(b);
    if av && bv {
        return if a.len() == b.len() { number(a.iter().zip(b).map(|(x, y)| num(x) * num(y)).sum()) } else { Value::Undef };
    }
    if let Some(rows) = matrix_rows(a) {
        if bv {
            return if rows.first().is_some_and(|r| r.len() == b.len()) {
                Value::List(rows.iter().map(|r| product(r, b)).collect())
            } else {
                Value::Undef
            };
        }
        if let Some(right) = matrix_rows(b)
            && rows.first().is_some_and(|r| r.len() == right.len())
        {
            let width = right.first().map_or(0, |r| r.len());
            return Value::List(
                rows.iter()
                    .map(|row| {
                        Value::List(
                            (0..width).map(|j| number(row.iter().zip(&right).map(|(x, r)| num(x) * r.get(j).map_or(f64::NAN, num)).sum())).collect(),
                        )
                    })
                    .collect(),
            );
        }
    } else if av
        && let Some(rows) = matrix_rows(b)
        && a.len() == rows.len()
    {
        let width = rows.first().map_or(0, |r| r.len());
        return Value::List((0..width).map(|j| number(a.iter().zip(&rows).map(|(x, r)| num(x) * r.get(j).map_or(f64::NAN, num)).sum())).collect());
    }
    Value::Undef
}

// SVG/CSS colour keywords, represented as RGB integers (no external palette dependency).
const NAMED_COLORS: &str = "aliceblue:f0f8ff antiquewhite:faebd7 aqua:00ffff aquamarine:7fffd4 azure:f0ffff beige:f5f5dc bisque:ffe4c4 black:000000 blanchedalmond:ffebcd blue:0000ff blueviolet:8a2be2 brown:a52a2a burlywood:deb887 cadetblue:5f9ea0 chartreuse:7fff00 chocolate:d2691e coral:ff7f50 cornflowerblue:6495ed cornsilk:fff8dc crimson:dc143c cyan:00ffff darkblue:00008b darkcyan:008b8b darkgoldenrod:b8860b darkgray:a9a9a9 darkgrey:a9a9a9 darkgreen:006400 darkkhaki:bdb76b darkmagenta:8b008b darkolivegreen:556b2f darkorange:ff8c00 darkorchid:9932cc darkred:8b0000 darksalmon:e9967a darkseagreen:8fbc8f darkslateblue:483d8b darkslategray:2f4f4f darkslategrey:2f4f4f darkturquoise:00ced1 darkviolet:9400d3 deeppink:ff1493 deepskyblue:00bfff dimgray:696969 dimgrey:696969 dodgerblue:1e90ff firebrick:b22222 floralwhite:fffaf0 forestgreen:228b22 fuchsia:ff00ff gainsboro:dcdcdc ghostwhite:f8f8ff gold:ffd700 goldenrod:daa520 gray:808080 grey:808080 green:008000 greenyellow:adff2f honeydew:f0fff0 hotpink:ff69b4 indianred:cd5c5c indigo:4b0082 ivory:fffff0 khaki:f0e68c lavender:e6e6fa lavenderblush:fff0f5 lawngreen:7cfc00 lemonchiffon:fffacd lightblue:add8e6 lightcoral:f08080 lightcyan:e0ffff lightgoldenrodyellow:fafad2 lightgray:d3d3d3 lightgrey:d3d3d3 lightgreen:90ee90 lightpink:ffb6c1 lightsalmon:ffa07a lightseagreen:20b2aa lightskyblue:87cefa lightslategray:778899 lightslategrey:778899 lightsteelblue:b0c4de lightyellow:ffffe0 lime:00ff00 limegreen:32cd32 linen:faf0e6 magenta:ff00ff maroon:800000 mediumaquamarine:66cdaa mediumblue:0000cd mediumorchid:ba55d3 mediumpurple:9370db mediumseagreen:3cb371 mediumslateblue:7b68ee mediumspringgreen:00fa9a mediumturquoise:48d1cc mediumvioletred:c71585 midnightblue:191970 mintcream:f5fffa mistyrose:ffe4e1 moccasin:ffe4b5 navajowhite:ffdead navy:000080 oldlace:fdf5e6 olive:808000 olivedrab:6b8e23 orange:ffa500 orangered:ff4500 orchid:da70d6 palegoldenrod:eee8aa palegreen:98fb98 paleturquoise:afeeee palevioletred:db7093 papayawhip:ffefd5 peachpuff:ffdab9 peru:cd853f pink:ffc0cb plum:dda0dd powderblue:b0e0e6 purple:800080 rebeccapurple:663399 red:ff0000 rosybrown:bc8f8f royalblue:4169e1 saddlebrown:8b4513 salmon:fa8072 sandybrown:f4a460 seagreen:2e8b57 seashell:fff5ee sienna:a0522d silver:c0c0c0 skyblue:87ceeb slateblue:6a5acd slategray:708090 slategrey:708090 snow:fffafa springgreen:00ff7f steelblue:4682b4 tan:d2b48c teal:008080 thistle:d8bfd8 tomato:ff6347 turquoise:40e0d0 violet:ee82ee wheat:f5deb3 white:ffffff whitesmoke:f5f5f5 yellow:ffff00 yellowgreen:9acd32";
fn color_string(s: &str) -> Option<[f64; 4]> {
    let lower = s.to_ascii_lowercase();
    if lower == "transparent" {
        return Some([0.; 4]);
    }
    let hex = if let Some(hex) = lower.strip_prefix('#') {
        hex
    } else {
        NAMED_COLORS.split_whitespace().find_map(|entry| {
            let (name, hex) = entry.split_once(':')?;
            (name == lower).then_some(hex)
        })?
    };
    if !hex.is_ascii() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut rgba = [1.; 4];
    let (digits, channels) = match hex.len() {
        3 => (1, 3),
        4 => (1, 4),
        6 => (2, 3),
        8 => (2, 4),
        _ => return None,
    };
    for (i, c) in rgba.iter_mut().take(channels).enumerate() {
        let part = hex.get(i * digits..(i + 1) * digits)?;
        let n = u8::from_str_radix(part, 16).ok()?;
        *c = f64::from(n) / if digits == 1 { 15. } else { 255. };
    }
    Some(rgba)
}

fn uses_name(e: &Expr, var: &str) -> bool {
    match &e.kind {
        E::Name(n) => n == var,
        E::Vector(v) => v.iter().any(|e| uses_name(e, var)),
        E::Unary(_, a) => uses_name(a, var),
        E::Binary(_, a, b) => uses_name(a, var) || uses_name(b, var),
        _ => false,
    }
}
fn bounded_source(s: &str) -> bool {
    if s.len() > 4096 {
        return false;
    }
    let mut depth = 0usize;
    for b in s.bytes() {
        if b == b'(' {
            depth += 1;
            if depth > 32 {
                return false;
            }
        }
        if b == b')' {
            depth = depth.saturating_sub(1);
        }
    }
    true
}

fn product_work(a: &Value, b: &Value) -> usize {
    fn leaves(v: &Value) -> usize {
        match v {
            Value::List(v) => v.iter().fold(0usize, |n, v| n.saturating_add(leaves(v))),
            _ => 1,
        }
    }
    match (a, b) {
        (Value::List(a), Value::List(b)) => {
            let right_width = b.first().map_or(1, |v| if let Value::List(v) = v { v.len() } else { 1 });
            if let Some(rows) = matrix_rows(a) {
                rows.len().saturating_mul(rows.first().map_or(0, |r| r.len())).saturating_mul(right_width)
            } else {
                a.len().saturating_mul(right_width)
            }
        }
        _ => leaves(a).saturating_mul(leaves(b)),
    }
}
