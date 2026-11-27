pub mod mdj;

use crate::model::Project;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const EXTENSION: &str = "cxuml";
const FORMAT: &str = "cxuml";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Document {
    format: String,
    version: u32,
    project: Project,
}

pub fn is_staruml(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mdj"))
}

pub fn parse(text: &str) -> Result<Project, String> {
    match serde_json::from_str::<Document>(text) {
        Ok(doc) if doc.format == FORMAT => Ok(doc.project),
        _ => mdj::import(text),
    }
}

pub fn load(path: &Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text)
}

pub fn serialize(project: &Project) -> Result<String, String> {
    let doc = Document { format: FORMAT.into(), version: VERSION, project: project.clone() };
    serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
}

pub fn save(project: &Project, path: &Path) -> Result<(), String> {
    let text = if is_staruml(path) { mdj::export(project) } else { serialize(project)? };
    let tmp = path.with_extension("tmp~");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}
