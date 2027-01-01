//! Compiled tool designs. Scripts run once, without file access; their saved design then
//! follows the same configuration, tag and body reader as a tool from a file.
use std::sync::OnceLock;

use crate::{Result, Session};

struct Builtin {
    path: &'static str,
    text: &'static str,
    design: OnceLock<std::result::Result<Vec<u8>, String>>,
}

static TOOLS: [Builtin; 4] = [
    Builtin {
        path: "builtin:press-in/nut",
        text: include_str!(concat!(env!("OUT_DIR"), "/package-inputs/examples/tools/press-in/nut.json")),
        design: OnceLock::new(),
    },
    Builtin {
        path: "builtin:press-in/flush-nut",
        text: include_str!(concat!(env!("OUT_DIR"), "/package-inputs/examples/tools/press-in/flush-nut.json")),
        design: OnceLock::new(),
    },
    Builtin {
        path: "builtin:press-in/stud",
        text: include_str!(concat!(env!("OUT_DIR"), "/package-inputs/examples/tools/press-in/stud.json")),
        design: OnceLock::new(),
    },
    Builtin {
        path: "builtin:press-in/blind-standoff",
        text: include_str!(concat!(env!("OUT_DIR"), "/package-inputs/examples/tools/press-in/blind-standoff.json")),
        design: OnceLock::new(),
    },
];

pub(super) fn is_builtin(path: &str) -> bool {
    path.starts_with("builtin:")
}

pub(super) fn script(path: &str) -> Option<&'static str> {
    TOOLS.iter().find(|tool| tool.path == path).map(|tool| tool.text)
}

pub(super) fn digest(path: &str) -> Option<String> {
    script(path).map(|text| solidcraft_doc::DesignLink::file_digest(text.as_bytes()))
}

pub(super) fn kind(path: &str) -> Option<solidcraft_doc::hardware_catalog::HardwareKind> {
    use solidcraft_doc::hardware_catalog::HardwareKind;
    match path {
        "builtin:press-in/nut" => Some(HardwareKind::Nut),
        "builtin:press-in/flush-nut" => Some(HardwareKind::FlushNut),
        "builtin:press-in/stud" => Some(HardwareKind::Stud),
        "builtin:press-in/blind-standoff" => Some(HardwareKind::Standoff),
        _ => None,
    }
}

pub(super) fn design(path: &str, cmd: &str) -> Result<&'static [u8]> {
    let tool = TOOLS.iter().find(|tool| tool.path == path).ok_or_else(|| {
        crate::params::bad(
            cmd,
            format!("unknown built-in tool `{path}`; known tools: {}", TOOLS.iter().map(|tool| tool.path).collect::<Vec<_>>().join(", ")),
        )
    })?;
    let built = tool.design.get_or_init(|| {
        solidcraft_io::vfs::scoped(Some(solidcraft_io::vfs::PathScope::new([])), || {
            let mut part = Session::default();
            let commands = serde_json::from_str(tool.text).map_err(|error| format!("{path}: {error}"))?;
            part.run_script(&commands).map_err(|error| format!("{path}: {error}"))?;
            if let Some(error) = part.model.results.iter().find_map(|result| result.error.as_ref()) {
                return Err(format!("{path}: {error}"));
            }
            solidcraft_io::write_design(&part.doc).map_err(|error| format!("{path}: {error}"))
        })
    });
    built.as_deref().map_err(|error| crate::params::bad(cmd, error.clone()))
}
