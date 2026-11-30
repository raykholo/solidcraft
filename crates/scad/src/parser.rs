//! Recursive descent statements and Pratt expressions, with a shared nesting bound.
use crate::{
    Limits, Result, Span, error,
    lexer::{Kind, Token},
};
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: Expression,
    pub source: String,
    pub span: Span,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Expression {
    Literal(crate::ir::Value),
    Name(String),
    Vector(Vec<Expr>),
    Range(Box<Expr>, Option<Box<Expr>>, Box<Expr>),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Argument>),
    Index(Box<Expr>, Box<Expr>),
    Member(Box<Expr>, String),
    Function(Vec<Argument>, Box<Expr>),
    Comprehension(String, Vec<Argument>, Box<Expr>),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Argument {
    pub name: Option<String>,
    pub value: Expr,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}
#[derive(Clone, Debug, PartialEq)]
pub enum StatementKind {
    Empty,
    Block(Vec<Statement>),
    Assignment(String, Expr),
    Call(String, Vec<Argument>, Box<Statement>),
    Definition { name: String, params: Vec<Argument>, body: Box<Statement> },
    Function { name: String, params: Vec<Argument>, body: Expr },
    If(Expr, Box<Statement>, Option<Box<Statement>>),
    Loop(String, Vec<Argument>, Box<Statement>),
    Modifier(String, Box<Statement>),
    Include { path: String, use_only: bool },
}
pub fn parse(source: &str, limits: &Limits) -> Result<Vec<Statement>> {
    let tokens = crate::lexer::lex(source, limits)?.into_iter().filter(|t| !matches!(t.kind, Kind::Comment(_))).collect();
    let mut p = Parser { tokens, at: 0, depth: 0, source: source.to_owned(), limit: limits.ast_depth };
    let mut result = Vec::new();
    while !matches!(p.token().kind, Kind::Eof) {
        result.push(p.statement()?);
    }
    Ok(result)
}
struct Parser {
    source: String,
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    limit: usize,
}
impl Parser {
    fn token(&self) -> Token {
        self.tokens.get(self.at).cloned().unwrap_or(Token { kind: Kind::Eof, span: Span::default() })
    }
    fn bump(&mut self) -> Token {
        let t = self.token();
        self.at = self.at.saturating_add(1);
        t
    }
    fn is(&self, s: &str) -> bool {
        matches!(self.token().kind, Kind::Symbol(ref x) | Kind::Ident(ref x) if x == s)
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.is(s) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn need(&mut self, s: &str) -> Result<()> {
        if self.eat(s) { Ok(()) } else { Err(error(self.token().span, format!("expected {s}"))) }
    }
    fn name(&mut self) -> Result<String> {
        let t = self.bump();
        if let Kind::Ident(n) = t.kind { Ok(n) } else { Err(error(t.span, "expected identifier")) }
    }
    fn enter(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > self.limit { Err(error(self.token().span, "AST depth limit")) } else { Ok(()) }
    }
    fn args(&mut self) -> Result<Vec<Argument>> {
        self.need("(")?;
        let mut args = Vec::new();
        if !self.is(")") {
            loop {
                let named = matches!(self.token().kind, Kind::Ident(_))
                    && self.tokens.get(self.at + 1).is_some_and(|t| matches!(&t.kind, Kind::Symbol(s) if s == "="));
                let name = if named {
                    let n = self.name()?;
                    self.need("=")?;
                    Some(n)
                } else {
                    None
                };
                args.push(Argument { name, value: self.expr(0)? });
                if !self.eat(",") || self.is(")") {
                    break;
                }
            }
        }
        self.need(")")?;
        Ok(args)
    }
    fn params(&mut self) -> Result<Vec<Argument>> {
        self.need("(")?;
        let mut out = Vec::new();
        while !self.is(")") {
            let name = self.name()?;
            let value = if self.eat("=") {
                self.expr(0)?
            } else {
                Expr { source: "undef".into(), kind: Expression::Literal(crate::ir::Value::Undef), span: self.token().span }
            };
            out.push(Argument { name: Some(name), value });
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        Ok(out)
    }
    fn statement(&mut self) -> Result<Statement> {
        self.enter()?;
        let span = self.token().span;
        let kind = if self.eat(";") {
            StatementKind::Empty
        } else if self.eat("{") {
            let mut list = Vec::new();
            while !self.is("}") {
                if matches!(self.token().kind, Kind::Eof) {
                    return Err(error(span, "unterminated block"));
                }
                list.push(self.statement()?);
            }
            self.need("}")?;
            StatementKind::Block(list)
        } else if ["*", "!", "#", "%"].iter().any(|s| self.is(s)) {
            let t = self.bump();
            let Kind::Symbol(s) = t.kind else {
                return Err(error(span, "modifier"));
            };
            StatementKind::Modifier(s, Box::new(self.statement()?))
        } else if self.eat("if") {
            self.need("(")?;
            let condition = self.expr(0)?;
            self.need(")")?;
            let yes = Box::new(self.statement()?);
            let no = if self.eat("else") { Some(Box::new(self.statement()?)) } else { None };
            StatementKind::If(condition, yes, no)
        } else {
            let name = self.name()?;
            match name.as_str() {
                "include" | "use" => {
                    self.need("<")?;
                    let mut path = String::new();
                    while !self.is(">") {
                        match self.bump().kind {
                            Kind::Ident(s) | Kind::Symbol(s) => path.push_str(&s),
                            _ => return Err(error(span, "invalid include path")),
                        }
                    }
                    self.need(">")?;
                    self.eat(";");
                    StatementKind::Include { path, use_only: name == "use" }
                }
                "module" => {
                    let name = self.name()?;
                    let params = self.params()?;
                    StatementKind::Definition { name, params, body: Box::new(self.statement()?) }
                }
                "function" => {
                    let name = self.name()?;
                    let params = self.params()?;
                    self.need("=")?;
                    let body = self.expr(0)?;
                    self.need(";")?;
                    StatementKind::Function { name, params, body }
                }
                "for" | "intersection_for" | "let" => {
                    let args = self.args()?;
                    StatementKind::Loop(name, args, Box::new(self.statement()?))
                }
                _ if self.eat("=") => {
                    let e = self.expr(0)?;
                    self.need(";")?;
                    StatementKind::Assignment(name, e)
                }
                _ => {
                    let args = self.args()?;
                    let child = self.statement()?;
                    StatementKind::Call(name, args, Box::new(child))
                }
            }
        };
        self.depth -= 1;
        Ok(Statement { kind, span: Span { end: self.tokens.get(self.at.saturating_sub(1)).map_or(span.end, |t| t.span.end), ..span } })
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.enter()?;
        let span = self.token().span;
        let mut lhs = if self.eat("for") || self.eat("let") {
            let keyword =
                self.tokens.get(self.at - 1).and_then(|t| if let Kind::Ident(s) = &t.kind { Some(s.clone()) } else { None }).unwrap_or_default();
            let args = self.args()?;
            Expr { source: String::new(), kind: Expression::Comprehension(keyword, args, Box::new(self.expr(0)?)), span }
        } else if self.eat("each") {
            Expr { source: String::new(), kind: Expression::Comprehension("each".into(), Vec::new(), Box::new(self.expr(0)?)), span }
        } else if self.eat("if") {
            self.need("(")?;
            let c = self.expr(0)?;
            self.need(")")?;
            let body = self.expr(0)?;
            let mut args = vec![Argument { name: None, value: c }];
            if self.eat("else") {
                args.push(Argument { name: None, value: self.expr(0)? });
            }
            Expr { source: String::new(), kind: Expression::Comprehension("if".into(), args, Box::new(body)), span }
        } else if self.eat("function") {
            let args = self.params()?;
            Expr { source: String::new(), kind: Expression::Function(args, Box::new(self.expr(0)?)), span }
        } else if self.is("-") || self.is("+") || self.is("!") {
            let Kind::Symbol(op) = self.bump().kind else {
                return Err(error(span, "unary operator"));
            };
            Expr { source: String::new(), kind: Expression::Unary(op, Box::new(self.expr(7)?)), span }
        } else if self.eat("(") {
            let mut e = self.expr(0)?;
            self.need(")")?;
            e.span = span;
            e
        } else if self.eat("[") {
            let mut items = Vec::new();
            let mut range = None;
            if !self.is("]") {
                let first = self.expr(0)?;
                if self.eat(":") {
                    let second = self.expr(0)?;
                    let (step, end) = if self.eat(":") { (Some(Box::new(second)), self.expr(0)?) } else { (None, second) };
                    range = Some(Expression::Range(Box::new(first), step, Box::new(end)));
                } else {
                    items.push(first);
                    while self.eat(",") && !self.is("]") {
                        items.push(self.expr(0)?);
                    }
                }
            }
            self.need("]")?;
            Expr { source: String::new(), kind: range.unwrap_or(Expression::Vector(items)), span }
        } else {
            let t = self.bump();
            let kind = match t.kind {
                Kind::Number(n) => Expression::Literal(crate::ir::Value::Number(n)),
                Kind::String(s) => Expression::Literal(crate::ir::Value::String(s)),
                Kind::Ident(s) => match s.as_str() {
                    "true" => Expression::Literal(crate::ir::Value::Bool(true)),
                    "false" => Expression::Literal(crate::ir::Value::Bool(false)),
                    "undef" => Expression::Literal(crate::ir::Value::Undef),
                    _ => Expression::Name(s),
                },
                _ => return Err(error(span, "expected expression")),
            };
            Expr { source: String::new(), kind, span }
        };
        let mut chain = 0usize;
        loop {
            lhs.span.end = self.tokens.get(self.at.saturating_sub(1)).map_or(span.end, |t| t.span.end);
            lhs.source = self.source.get(lhs.span.start..lhs.span.end).unwrap_or_default().to_owned();
            chain += 1;
            if chain > self.limit {
                return Err(error(span, "AST depth limit"));
            }
            if self.is("(") {
                lhs = Expr { source: String::new(), kind: Expression::Call(Box::new(lhs), self.args()?), span };
                continue;
            }
            if self.eat("[") {
                let i = self.expr(0)?;
                self.need("]")?;
                lhs = Expr { source: String::new(), kind: Expression::Index(Box::new(lhs), Box::new(i)), span };
                continue;
            }
            if self.eat(".") {
                lhs = Expr { source: String::new(), kind: Expression::Member(Box::new(lhs), self.name()?), span };
                continue;
            }
            if min == 0 && self.eat("?") {
                let yes = self.expr(0)?;
                self.need(":")?;
                lhs = Expr { source: String::new(), kind: Expression::Ternary(Box::new(lhs), Box::new(yes), Box::new(self.expr(0)?)), span };
                continue;
            }
            let op = match self.token().kind {
                Kind::Symbol(s) => s,
                _ => break,
            };
            let precedence = match op.as_str() {
                "||" => 1,
                "&&" => 2,
                "==" | "!=" => 3,
                "<" | ">" | "<=" | ">=" => 4,
                "+" | "-" => 5,
                "*" | "/" | "%" => 6,
                "^" | "**" => 8,
                _ => break,
            };
            if precedence < min {
                break;
            }
            self.bump();
            let rhs = self.expr(if precedence == 8 { precedence } else { precedence + 1 })?;
            lhs = Expr { source: String::new(), kind: Expression::Binary(op, Box::new(lhs), Box::new(rhs)), span };
        }
        lhs.span.end = self.tokens.get(self.at.saturating_sub(1)).map_or(span.end, |t| t.span.end);
        lhs.source = self.source.get(lhs.span.start..lhs.span.end).unwrap_or_default().to_owned();
        self.depth -= 1;
        Ok(lhs)
    }
}
