//! Stable data contract. Matrices are row-major and act on column vectors; angles are degrees.
use crate::Span;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Undef,
    Bool(bool),
    Number(f64),
    String(String),
    List(Vec<Value>),
    Function(String),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    pub name: String,
    pub expression: String,
    pub value: Value,
    pub customizer: Option<Customizer>,
    pub group: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Customizer {
    Range { min: f64, step: Option<f64>, max: f64 },
    Choices(Vec<String>),
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub params: Vec<Parameter>,
    pub tree: Vec<Node>,
    pub losses: Vec<Loss>,
    pub diagnostics: Vec<Diagnostic>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loss {
    pub kind: String,
    pub reason: String,
    pub span: Span,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub kind: String,
    pub message: String,
    pub span: Span,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Facets {
    pub fn_: Value,
    pub fa: Value,
    pub fs: Value,
}
pub type Matrix = [[f64; 4]; 4];
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Primitive3 {
    Cube { size: [f64; 3], center: bool },
    Sphere { r: f64 },
    Cylinder { h: f64, r1: f64, r2: f64, center: bool },
    Polyhedron { points: Vec<Value>, faces: Vec<Value> },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Primitive2 {
    Square { size: [f64; 2], center: bool },
    Circle { r: f64 },
    Polygon { points: Vec<Value>, paths: Vec<Value> },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum BooleanOp {
    Union,
    Difference,
    Intersection,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PatternKind {
    Linear,
    Circular,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Node {
    Primitive3 { shape: Primitive3, facets: Facets },
    Primitive2 { shape: Primitive2, facets: Facets },
    Transform { matrix: Matrix, child: Box<Node> },
    Color { rgba: [f64; 4], child: Box<Node> },
    Boolean { op: BooleanOp, children: Vec<Node> },
    LinearExtrude { height: f64, center: bool, twist: f64, slices: usize, scale: [f64; 2], child2d: Box<Node> },
    RotateExtrude { angle: f64, child2d: Box<Node> },
    Projection { cut: bool, child: Box<Node> },
    Pattern { kind: PatternKind, count: usize, step: Matrix, child: Box<Node> },
    Unsupported { kind: String, reason: String, children: Vec<Node> },
}
