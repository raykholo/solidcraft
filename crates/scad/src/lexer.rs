//! UTF-8 byte spans; line and column are one-based (columns count Unicode characters).
use crate::{Limits, Result, Span, error};
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Number(f64),
    String(String),
    Ident(String),
    Symbol(String),
    Comment(String),
    Eof,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: Kind,
    pub span: Span,
}
pub fn lex(source: &str, limits: &Limits) -> Result<Vec<Token>> {
    if source.len() > limits.source_bytes {
        return Err(error(Span::default(), "source bytes limit"));
    }
    let mut out = Vec::new();
    let (mut at, mut line, mut column) = (0, 1, 1);
    while at < source.len() {
        let tail = source.get(at..).ok_or_else(|| error(Span::default(), "invalid source offset"))?;
        let Some(c) = tail.chars().next() else { break };
        let start = at;
        let span = Span { start, end: start, line, column };
        let mut length = c.len_utf8();
        let kind = if c.is_whitespace() {
            None
        } else if tail.starts_with("//") || tail.starts_with("/*") {
            length = if tail.starts_with("//") {
                tail.find('\n').unwrap_or(tail.len())
            } else {
                tail.find("*/").map(|n| n + 2).ok_or_else(|| error(span, "unterminated comment"))?
            };
            Some(Kind::Comment(tail.get(..length).unwrap_or_default().to_owned()))
        } else if c == '"' {
            let mut s = String::new();
            let mut escaped = false;
            let mut closed = false;
            for (i, ch) in tail.char_indices().skip(1) {
                length = i + ch.len_utf8();
                if escaped {
                    s.push(match ch {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        other => other,
                    });
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    closed = true;
                    break;
                } else {
                    s.push(ch);
                }
                if s.len() > limits.string_length {
                    return Err(error(span, "string length limit"));
                }
            }
            if !closed {
                return Err(error(span, "unterminated string"));
            }
            Some(Kind::String(s))
        } else if c.is_ascii_digit() || (c == '.' && tail.as_bytes().get(1).is_some_and(u8::is_ascii_digit)) {
            let bytes = tail.as_bytes();
            let mut i = 0;
            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            if bytes.get(i) == Some(&b'.') {
                i += 1;
                while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
            }
            if matches!(bytes.get(i), Some(b'e' | b'E')) {
                i += 1;
                if matches!(bytes.get(i), Some(b'+' | b'-')) {
                    i += 1;
                }
                while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
            }
            length = i;
            let n = tail.get(..i).unwrap_or_default().parse::<f64>().map_err(|_| error(span, "invalid number"))?;
            if !n.is_finite() {
                return Err(error(span, "nonfinite literal"));
            }
            Some(Kind::Number(n))
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            length = tail
                .char_indices()
                .take_while(|(_, x)| x.is_alphanumeric() || *x == '_' || *x == '$')
                .map(|(i, x)| i + x.len_utf8())
                .last()
                .unwrap_or(length);
            Some(Kind::Ident(tail.get(..length).unwrap_or_default().to_owned()))
        } else {
            for op in ["==", "!=", "<=", ">=", "&&", "||", "**"] {
                if tail.starts_with(op) {
                    length = 2;
                    break;
                }
            }
            Some(Kind::Symbol(tail.get(..length).unwrap_or_default().to_owned()))
        };
        let consumed = tail.get(..length).unwrap_or_default();
        for ch in consumed.chars() {
            if ch == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
        at += length;
        if let Some(kind) = kind {
            if out.len() >= limits.tokens {
                return Err(error(span, "tokens limit"));
            }
            out.push(Token { kind, span: Span { end: at, ..span } });
        }
    }
    out.push(Token { kind: Kind::Eof, span: Span { start: at, end: at, line, column } });
    Ok(out)
}
