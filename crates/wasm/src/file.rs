use crate::{Reply, args, fail, reply, u8s};
use formats::Format;
use model::Project;
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
struct Open {
    name: String,
    text: String,
}

/// A project replaces the open one, `aircraft` and `foils` of the other files are added to it.
#[wasm_bindgen]
pub fn file_open(text: &str) -> Reply {
    let a: Open = args(text)?;
    let o = formats::open(&a.name, a.text.as_bytes()).map_err(|e| fail(&e))?;
    let whole = o.project.is_some();
    let project = match o.project {
        Some(p) => json!(p),
        None => json!({ "aircraft": o.aircraft, "foils": o.foils }),
    };
    reply(json!({ "whole": whole, "project": project, "missing": o.missing, "notes": o.notes }))
}

#[derive(Deserialize)]
struct Save {
    project: Project,
    #[serde(default)]
    what: String,
    format: Format,
}

#[wasm_bindgen]
pub fn file_save(text: &str) -> Reply {
    let a: Save = args(text)?;
    let s = formats::save(&a.project, &a.what, a.format).map_err(|e| fail(&e))?;
    reply(json!({ "bytes": u8s(&s.bytes), "notes": s.notes }))
}
