//! Shared sandbox and value boundary for embedded scripts.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
pub use rhai::{AST, Array, CallFnOptions, Dynamic, Engine, EvalAltResult, ImmutableString, Map, NativeCallContext, Position, Scope};
use serde_json::Value as Json;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Operations one call may run.
pub const MAX_OPERATIONS: u64 = 100_000;
pub const MAX_CALL_LEVELS: usize = 16;
pub const MAX_EXPR_DEPTH: usize = 32;
pub const MAX_FN_EXPR_DEPTH: usize = 16;
pub const MAX_STRING_SIZE: usize = 4096;
pub const MAX_ARRAY_SIZE: usize = 1024;
pub const MAX_MAP_SIZE: usize = 256;
/// A script file, in bytes.
pub const MAX_SCRIPT_BYTES: usize = 32 * 1024;
/// Nesting of a value passed between SolidCraft and the script.
const MAX_VALUE_DEPTH: usize = 16;

pub fn to_dynamic(v: &Json, depth: usize) -> Dynamic {
    if depth > MAX_VALUE_DEPTH {
        return Dynamic::UNIT;
    }
    match v {
        Json::Null => Dynamic::UNIT,
        Json::Bool(b) => Dynamic::from(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => Dynamic::from(i),
            None => Dynamic::from(n.as_f64().unwrap_or(0.0)),
        },
        Json::String(s) => Dynamic::from(s.clone()),
        Json::Array(a) => Dynamic::from_array(a.iter().map(|x| to_dynamic(x, depth + 1)).collect::<Array>()),
        Json::Object(o) => {
            let mut m = Map::new();
            for (k, x) in o {
                m.insert(k.as_str().into(), to_dynamic(x, depth + 1));
            }
            Dynamic::from_map(m)
        }
    }
}

pub fn from_dynamic(d: &Dynamic, depth: usize) -> Result<Json, String> {
    if depth > MAX_VALUE_DEPTH {
        return Err("a value nests too deeply".into());
    }
    if d.is_unit() {
        return Ok(Json::Null);
    }
    if let Ok(b) = d.as_bool() {
        return Ok(Json::Bool(b));
    }
    if let Ok(i) = d.as_int() {
        return Ok(Json::from(i));
    }
    if let Ok(x) = d.as_float() {
        return serde_json::Number::from_f64(x).map(Json::Number).ok_or_else(|| "a number is not finite".to_string());
    }
    if d.is_string() {
        return d.clone().into_string().map(Json::String).map_err(|t| format!("expected text, found {t}"));
    }
    if let Some(a) = d.clone().try_cast::<Array>() {
        return a.iter().map(|x| from_dynamic(x, depth + 1)).collect::<Result<Vec<_>, _>>().map(Json::Array);
    }
    if let Some(m) = d.clone().try_cast::<Map>() {
        let mut out = serde_json::Map::new();
        for (k, x) in &m {
            out.insert(k.to_string(), from_dynamic(x, depth + 1)?);
        }
        return Ok(Json::Object(out));
    }
    Err(format!("a value of type {} cannot be used here", d.type_name()))
}

pub fn failure(message: impl Into<String>) -> Box<EvalAltResult> {
    Box::new(EvalAltResult::ErrorRuntime(Dynamic::from(message.into()), Position::NONE))
}

/// A host-provided clock/deadline predicate, also usable on wasm.
#[derive(Clone, Default)]
pub struct Control {
    pub stop: Arc<AtomicBool>,
    pub deadline: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
}
impl Control {
    /// Request Stop from another thread (or the host event loop).
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
    /// Native generator budget; wasm callers supply their own clock predicate.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn for_duration(duration: std::time::Duration) -> Self {
        let start = std::time::Instant::now();
        Self { deadline: Some(Arc::new(move || start.elapsed() >= duration)), ..Self::default() }
    }

    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.deadline.as_ref().is_some_and(|expired| expired())
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptError {
    Limit(String),
    Cancelled,
    Compile { line: Option<usize>, column: Option<usize>, message: String },
    Runtime { line: Option<usize>, column: Option<usize>, message: String },
}
impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ScriptError {}
pub fn map_error(e: EvalAltResult) -> ScriptError {
    let pos = e.position();
    match e {
        EvalAltResult::ErrorInFunctionCall(_, _, inner, _) => map_error(*inner),
        EvalAltResult::ErrorTooManyOperations(..) => ScriptError::Limit(format!("more than {MAX_OPERATIONS} operations")),
        EvalAltResult::ErrorStackOverflow(..) => ScriptError::Limit(format!("more than {MAX_CALL_LEVELS} calls")),
        EvalAltResult::ErrorDataTooLarge(what, _) => ScriptError::Limit(format!("{what} grew too large")),
        EvalAltResult::ErrorTerminated(..) => ScriptError::Cancelled,
        other => ScriptError::Runtime { line: pos.line(), column: pos.position(), message: other.to_string() },
    }
}
/// Callers register their host functions here; only Runtime builds an engine.
pub trait Profile {
    fn register(&self, engine: &mut Engine);
}
pub struct Runtime {
    engine: Engine,
    ast: AST,
    control: Control,
}
impl Runtime {
    pub fn compile(source: &str, profile: &impl Profile, control: Control) -> Result<Self, ScriptError> {
        if source.len() > MAX_SCRIPT_BYTES {
            return Err(ScriptError::Limit("source too large".into()));
        }
        let mut engine = Engine::new_raw();
        use rhai::packages::{Package, StandardPackage};
        engine.register_global_module(StandardPackage::new().as_shared_module());
        engine.set_max_operations(MAX_OPERATIONS);
        engine.set_max_call_levels(MAX_CALL_LEVELS);
        engine.set_max_expr_depths(MAX_EXPR_DEPTH, MAX_FN_EXPR_DEPTH);
        engine.set_max_string_size(MAX_STRING_SIZE);
        engine.set_max_array_size(MAX_ARRAY_SIZE);
        engine.set_max_map_size(MAX_MAP_SIZE);
        engine.set_max_variables(256);
        engine.disable_symbol("eval");
        engine.on_print(|_| {});
        engine.on_debug(|_, _, _| {});

        engine.disable_symbol("import");
        engine.disable_symbol("sleep");
        engine.set_fast_operators(false);
        engine.register_fn("sleep", |_: i64| -> Result<(), Box<EvalAltResult>> { Err(failure("sleep is disabled")) });
        let progress = control.clone();
        engine.on_progress(move |_| progress.cancelled().then(|| Dynamic::from("cancelled")));
        profile.register(&mut engine);
        let ast = engine.compile(source).map_err(|e| ScriptError::Compile {
            line: e.position().line(),
            column: e.position().position(),
            message: e.to_string(),
        })?;
        Ok(Self { engine, ast: ast.clone_functions_only(), control })
    }
    pub fn defines(&self, name: &str, arity: usize) -> bool {
        self.ast.iter_functions().any(|f| f.name == name && f.params.len() == arity)
    }
    pub fn control(&self) -> &Control {
        &self.control
    }
    pub fn call(&self, name: &str, arg: Json, context: Dynamic) -> Result<Dynamic, Box<EvalAltResult>> {
        if self.control.cancelled() {
            return Err(Box::new(EvalAltResult::ErrorTerminated(Dynamic::UNIT, Position::NONE)));
        }
        self.engine.call_fn_with_options(CallFnOptions::new().with_tag(context), &mut Scope::new(), &self.ast, name, (to_dynamic(&arg, 0),))
    }
}
