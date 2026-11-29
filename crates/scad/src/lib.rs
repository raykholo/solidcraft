//! Bounded, clean-room OpenSCAD reader with a portable data-only IR.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
pub mod eval;
pub mod ir;
pub mod lexer;
pub mod parser;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub span: Span,
    pub message: String,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.span.line, self.span.column, self.message)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
pub(crate) fn error(span: Span, message: impl Into<String>) -> Error {
    Error { span, message: message.into() }
}
#[derive(Clone, Debug)]
pub struct Limits {
    pub source_bytes: usize,
    pub tokens: usize,
    pub ast_depth: usize,
    pub recursion: usize,
    pub iterations: usize,
    pub nodes: usize,
    pub list_length: usize,
    pub string_length: usize,
    pub steps: usize,
    pub include_depth: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            source_bytes: 4 * 1024 * 1024,
            tokens: 500_000,
            ast_depth: 128,
            recursion: 128,
            iterations: 1_000_000,
            nodes: 100_000,
            list_length: 1_000_000,
            string_length: 4 * 1024 * 1024,
            steps: 5_000_000,
            include_depth: 32,
        }
    }
}
/// The caller owns all path access and refusal policy. The reader never accesses a filesystem.
pub trait Resolver {
    fn resolve(&mut self, path: &str) -> std::result::Result<String, String>;
}
pub fn read(source: &str, limits: Limits, resolver: &mut dyn Resolver) -> Result<ir::Document> {
    eval::evaluate(source, limits, resolver)
}
