//! A generator's script: plain Rhai in a sandbox (docs/formats/generator.md, section 5). It can
//! compute and call three registered functions (`code_template`, `table`, `refuse`); it cannot
//! reach a file, the network, the clock, another module or `eval`, and it cannot change the
//! design: it only returns data. Every run is bounded, and every way it can fail is a typed error.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value as Json;
use solidcraft_script::{
    Control, Dynamic, Engine, EvalAltResult, ImmutableString, Map, NativeCallContext, Position, Profile, Runtime, failure, from_dynamic, to_dynamic,
};

use super::code_template::{Params, Template, match_any};
use super::csv_table::{Table, key_text};

/// Why a code is refused by the script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalKind {
    /// Not a code of this series, or a combination it does not offer.
    Invalid,
    /// A real code this generator does not model.
    NotModelled,
    /// A bound was exceeded (reading the code, or the script's sandbox).
    Limit,
    /// The package or its script could not answer.
    Error,
}

impl RefusalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RefusalKind::Invalid => "invalid",
            RefusalKind::NotModelled => "not_modelled",
            RefusalKind::Limit => "limit",
            RefusalKind::Error => "error",
        }
    }
}

/// How a script call ended badly.
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptError {
    /// The script called `refuse`: an answer, in the generator's own words.
    Refused { kind: RefusalKind, message: String },
    /// A sandbox limit stopped it (operations, call depth, size, nesting).
    Limit(String),
    /// It did not compile, or failed while running.
    Script(String),
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScriptError::Refused { message, .. } => f.write_str(message),
            ScriptError::Limit(m) => write!(f, "generator script limit: {m}"),
            ScriptError::Script(m) => write!(f, "generator script: {m}"),
        }
    }
}

impl std::error::Error for ScriptError {}

/// A compiled script and the data it can see.
pub struct Script {
    runtime: Runtime,
    template_count: usize,
}
struct GeneratorProfile {
    templates: Arc<Vec<Template>>,
    tables: Arc<BTreeMap<String, Table>>,
}
impl Profile for GeneratorProfile {
    fn register(&self, engine: &mut Engine) {
        let templates = self.templates.clone();
        let tables = self.tables.clone();
        engine.register_fn("refuse", |kind: ImmutableString, message: ImmutableString| -> Result<Dynamic, Box<EvalAltResult>> {
            match kind.as_str() {
                "invalid" | "not_modelled" => Err(refusal(kind.as_str(), message.as_str())),
                other => Err(failure(format!("refuse() takes \"invalid\" or \"not_modelled\", not \"{other}\""))),
            }
        });

        let t = tables.clone();
        engine.register_fn("table", move |name: ImmutableString, key: Dynamic| -> Result<Dynamic, Box<EvalAltResult>> {
            let Some(table) = t.get(name.as_str()) else { return Err(failure(format!("there is no table `{name}`"))) };
            let Some(key) = from_dynamic(&key, 0).ok().as_ref().and_then(key_text) else { return Ok(Dynamic::UNIT) };
            let Some(row) = table.row(&key) else { return Ok(Dynamic::UNIT) };
            let mut m = Map::new();
            for (col, v) in row {
                m.insert(col.into(), to_dynamic(v, 0));
            }
            Ok(Dynamic::from_map(m))
        });
        let t = tables;
        engine.register_fn("table", move |name: ImmutableString, key: Dynamic, column: ImmutableString| -> Result<Dynamic, Box<EvalAltResult>> {
            let Some(table) = t.get(name.as_str()) else { return Err(failure(format!("there is no table `{name}`"))) };
            if !table.columns.iter().any(|c| c == column.as_str()) {
                return Err(failure(format!("the table `{name}` has no column `{column}`")));
            }
            let Some(key) = from_dynamic(&key, 0).ok().as_ref().and_then(key_text) else { return Ok(Dynamic::UNIT) };
            let Some(row) = table.row(&key) else { return Ok(Dynamic::UNIT) };
            Ok(row.into_iter().find(|(c, _)| *c == column.as_str()).map_or(Dynamic::UNIT, |(_, v)| to_dynamic(v, 0)))
        });

        engine.register_fn("code_template", move |ctx: NativeCallContext, values: Map| -> Result<String, Box<EvalAltResult>> {
            let params = params_of(&values)?;
            let mut last = None;
            for (index, t) in templates.iter().enumerate() {
                if let Some(selected) = ctx.tag().and_then(|tag| tag.clone().try_cast::<i64>())
                    && selected != index as i64
                {
                    continue;
                }
                match t.print(&params) {
                    Ok(code) => return Ok(code),
                    Err(e) => last = Some(e.to_string()),
                }
            }
            Err(failure(last.unwrap_or_else(|| "the generator has no template".into())))
        });
    }
}

fn refusal(kind: &str, message: &str) -> Box<EvalAltResult> {
    let mut m = Map::new();
    m.insert("refusal".into(), Dynamic::from(kind.to_string()));
    m.insert("message".into(), Dynamic::from(message.to_string()));
    Box::new(EvalAltResult::ErrorRuntime(Dynamic::from_map(m), Position::NONE))
}

fn map_error(e: EvalAltResult) -> ScriptError {
    match e {
        EvalAltResult::ErrorInFunctionCall(_, _, inner, _) => map_error(*inner),
        EvalAltResult::ErrorRuntime(d, _) => {
            if let Some(m) = d.clone().try_cast::<Map>()
                && let Some(kind) = m.get("refusal").and_then(|k| k.clone().into_string().ok())
            {
                let message = m.get("message").and_then(|k| k.clone().into_string().ok()).unwrap_or_default();
                let kind = if kind == "not_modelled" { RefusalKind::NotModelled } else { RefusalKind::Invalid };
                return ScriptError::Refused { kind, message };
            }
            ScriptError::Script(d.clone().into_string().unwrap_or_else(|_| d.to_string()))
        }
        other => match solidcraft_script::map_error(other) {
            solidcraft_script::ScriptError::Limit(m) => ScriptError::Limit(m),
            other => ScriptError::Script(other.to_string()),
        },
    }
}

fn params_of(map: &Map) -> Result<Params, Box<EvalAltResult>> {
    let mut out = Params::new();
    for (k, v) in map {
        out.insert(k.to_string(), from_dynamic(v, 0).map_err(failure)?);
    }
    Ok(out)
}

impl Script {
    /// Compile `source`. `templates` and `tables` are what `code_template` and `table` see.
    pub fn compile(source: &str, templates: Arc<Vec<Template>>, tables: Arc<BTreeMap<String, Table>>) -> Result<Script, ScriptError> {
        let template_count = templates.len();
        let runtime = Runtime::compile(source, &GeneratorProfile { templates, tables }, Control::default()).map_err(|e| match e {
            solidcraft_script::ScriptError::Limit(m) => ScriptError::Limit(m),
            other => ScriptError::Script(other.to_string()),
        })?;
        Ok(Self { runtime, template_count })
    }

    /// Whether the script defines `name` with `arity` parameters.
    pub fn defines(&self, name: &str, arity: usize) -> bool {
        self.runtime.defines(name, arity)
    }

    fn call(&self, name: &str, arg: Json) -> Result<Json, ScriptError> {
        self.call_in(Dynamic::UNIT, name, arg)
    }

    fn call_in(&self, context: Dynamic, name: &str, arg: Json) -> Result<Json, ScriptError> {
        let out = self.runtime.call(name, arg, context).map_err(|e| map_error(*e))?;
        from_dynamic(&out, 0).map_err(ScriptError::Script)
    }

    /// `resolve(fields)`: `{configuration, parameters}` for a code's fields, or a refusal.
    /// `None` when the script defines no `resolve`.
    pub fn resolve(&self, fields: &Params) -> Result<Option<Json>, ScriptError> {
        if !self.defines("resolve", 1) {
            return Ok(None);
        }
        self.call("resolve", Json::Object(fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect())).map(Some)
    }

    /// Resolve using the matched template for the script's `code_template` helper.
    pub fn resolve_in(&self, fields: &Params, template: usize) -> Result<Option<Json>, ScriptError> {
        if !self.defines("resolve", 1) {
            return Ok(None);
        }
        if template >= self.template_count {
            return Err(ScriptError::Script("no such template".into()));
        }
        let context = Dynamic::from(template as i64);
        self.call_in(context, "resolve", Json::Object(fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect())).map(Some)
    }

    /// Describe using the matched template for the script's `code_template` helper.
    pub fn describe_in(&self, fields: &Params, template: usize) -> Result<Option<String>, ScriptError> {
        if !self.defines("describe", 1) {
            return Ok(None);
        }
        if template >= self.template_count {
            return Err(ScriptError::Script("no such template".into()));
        }
        let context = Dynamic::from(template as i64);
        match self.call_in(context, "describe", Json::Object(fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect()))? {
            Json::String(s) => Ok(Some(s)),
            Json::Null => Ok(None),
            other => Err(ScriptError::Script(format!("describe() must return text, not {other}"))),
        }
    }

    /// `describe(parameters)`: a line of text beside the code. `None` when not defined.
    pub fn describe(&self, params: &Params) -> Result<Option<String>, ScriptError> {
        if !self.defines("describe", 1) {
            return Ok(None);
        }
        match self.call("describe", Json::Object(params.iter().map(|(k, v)| (k.clone(), v.clone())).collect()))? {
            Json::String(s) => Ok(Some(s)),
            Json::Null => Ok(None),
            other => Err(ScriptError::Script(format!("describe() must return text, not {other}"))),
        }
    }
}

/// Read a code against `templates` for a script that wants to (shared with the commands).
pub fn read_code(templates: &[Template], code: &str) -> Result<Option<(usize, Params)>, super::code_template::TemplateError> {
    match_any(templates, code)
}
