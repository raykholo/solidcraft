//! Installed generator packages: folders in the user's `generators` folder, each holding a
//! `generator.toml`. This is the only place generator code looks for packages, and it only reads:
//! one folder (`generators` in the per-user data folder, or the one `SOLIDCRAFT_GENERATORS_DIR`
//! names) and the one folder a command is given.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::package::Package;
use crate::schema::generator::GeneratorSummary;

/// The most packages listed from the folder.
const MAX_LISTED: usize = 256;

/// The folder installed packages live in.
pub fn dir() -> Option<PathBuf> {
    match std::env::var_os("SOLIDCRAFT_GENERATORS_DIR").filter(|d| !d.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => crate::recovery::data_dir().map(|d| d.join("generators")),
    }
}

/// One installed package.
#[derive(Clone)]
pub struct Installed {
    pub path: PathBuf,
    pub package: Arc<Package>,
}

impl std::fmt::Debug for Installed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Installed").field("path", &self.path).field("id", &self.package.id).finish()
    }
}

/// A package folder, from what a command was given: the folder, its `generator.toml`, or the id
/// of an installed package.
pub fn locate(given: &str) -> Result<PathBuf, String> {
    let named_path = given.contains('/') || given.contains('\\') || given.starts_with('.');
    if named_path {
        let p = Path::new(given);
        let folder = if p.file_name().is_some_and(|n| n == "generator.toml") { p.parent().unwrap_or(p).to_path_buf() } else { p.to_path_buf() };
        return Ok(folder);
    }
    if given.is_empty() || given.len() > 64 || !given.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(format!("`{given}` is neither a package folder nor an installed package id"));
    }
    let base = dir().ok_or_else(|| "there is no folder for installed generators on this system".to_string())?;
    Ok(base.join(given))
}

/// Load the package `given` names.
pub fn load(given: &str) -> Result<Package, String> {
    let folder = locate(given)?;
    Package::load(&folder).map_err(|e| e.to_string())
}

/// The packages in the folder, by name, and a line for each folder that is not a valid one.
pub fn list() -> (Vec<Installed>, Vec<String>) {
    match dir() {
        Some(base) => loaded_in(&base),
        None => (Vec::new(), Vec::new()),
    }
}

/// Load packages for the dialog, which needs to resolve codes interactively.
fn loaded_in(base: &Path) -> (Vec<Installed>, Vec<String>) {
    let mut folders: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(base) {
        folders = entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.join("generator.toml").is_file()).take(MAX_LISTED).collect();
        folders.sort();
    }
    let mut installed = Vec::new();
    let mut skipped = Vec::new();
    for path in folders {
        match Package::load(&path) {
            Ok(p) => installed.push(Installed { path, package: Arc::new(p) }),
            Err(e) => skipped.push(format!("{}: {e}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())),
        }
    }
    (installed, skipped)
}

/// Installed package summaries, without retaining their tables or script engines.
pub fn summaries() -> (Vec<GeneratorSummary>, Vec<String>) {
    match dir() {
        Some(base) => list_in(&base),
        None => (Vec::new(), Vec::new()),
    }
}

/// Validate each package in `base` and retain only its listing fields.
pub fn list_in(base: &Path) -> (Vec<GeneratorSummary>, Vec<String>) {
    let mut folders: Vec<PathBuf> = match std::fs::read_dir(base) {
        Ok(entries) => entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.join("generator.toml").is_file()).take(MAX_LISTED).collect(),
        Err(_) => Vec::new(),
    };
    folders.sort();
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    for path in folders {
        match Package::load(&path) {
            Ok(g) => found.push(GeneratorSummary {
                id: g.id,
                name: g.name,
                description: g.description,
                license: g.license,
                author: g.author,
                path: path.to_string_lossy().into_owned(),
                templates: g.templates.iter().map(|t| t.template.source().to_string()).collect(),
                prefixes: g.templates.iter().flat_map(|t| t.template.prefixes()).collect(),
            }),
            Err(e) => skipped.push(format!("{}: {e}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())),
        }
    }
    (found, skipped)
}

/// Resolve an ordering code by the longest advertised prefix. Each package appears once;
/// equally specific packages remain ambiguous. Separators and case follow code templates.
pub fn resolve_code(packages: &[Installed], code: &str) -> Vec<usize> {
    let normalise =
        |text: &str| -> String { text.chars().filter(|c| !super::code_template::is_separator(*c)).map(|c| c.to_ascii_uppercase()).collect() };
    let code = normalise(code);
    if code.is_empty() {
        return Vec::new();
    }
    let ranked: Vec<(usize, usize)> = packages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            p.package
                .templates
                .iter()
                .flat_map(|t| t.template.prefixes())
                .map(|prefix| normalise(&prefix))
                .filter(|prefix| code.starts_with(prefix))
                .map(|prefix| prefix.len())
                .max()
                .map(|length| (i, length))
        })
        .collect();
    let longest = ranked.iter().map(|(_, length)| *length).max();
    ranked.into_iter().filter(|(_, length)| Some(*length) == longest).map(|(i, _)| i).collect()
}

/// Select one package for insertion, reporting missing and ambiguous codes as typed parameter errors.
pub fn for_code<'a>(packages: &'a [Installed], code: &str) -> crate::Result<&'a Installed> {
    let matches = resolve_code(packages, code);
    match matches.as_slice() {
        [index] => packages.get(*index).ok_or_else(|| crate::params::bad("generator.insert", "the matching generator is unavailable")),
        [] => Err(crate::params::bad("generator.insert", format!("no installed generator makes {code}"))),
        _ => {
            let ids = matches.iter().filter_map(|i| packages.get(*i)).map(|p| p.package.id.as_str()).collect::<Vec<_>>();
            Err(crate::params::bad("generator.insert", format!("ambiguous ordering code {code}: {}", ids.join(", "))))
        }
    }
}
