use crate::{Reply, args, f64s, fail, reply};
use ::foil::{Error, Layout, Shape, build, fit, read, write};
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

fn pairs(p: &[[f64; 2]]) -> Value {
    f64s(p.as_flattened())
}

#[derive(Deserialize)]
struct Text {
    text: String,
}

#[wasm_bindgen]
pub fn foil_read(text: &str) -> Reply {
    let a: Text = args(text)?;
    let r = read(&a.text).map_err(|e| fail(&e))?;
    reply(json!({ "name": r.name, "points": r.points, "notes": r.notes }))
}

#[derive(Deserialize)]
struct One {
    foil: model::Foil,
    #[serde(default)]
    foils: Vec<model::Foil>,
}

#[wasm_bindgen]
pub fn foil_shape(text: &str) -> Reply {
    let a: One = args(text)?;
    let s = build(&a.foil, &a.foils).map_err(|e| fail(&e))?;
    let m = s.measures();
    reply(json!({
        "points": pairs(&s.points),
        "camber": pairs(&s.mean_line()),
        "thickness": m.thickness,
        "camberMax": m.camber,
        "noseRadius": m.nose_radius,
        "gap": m.gap,
        "trailingAngle": m.trailing_angle.to_degrees(),
        "area": m.area,
        "key": format!("{:016x}", s.key()),
    }))
}

#[derive(Deserialize)]
struct Export {
    points: Vec<[f64; 2]>,
    name: String,
    format: String,
}

#[wasm_bindgen]
pub fn foil_write(text: &str) -> Reply {
    let a: Export = args(text)?;
    let layout = match a.format.as_str() {
        "lednicer" => Layout::Lednicer,
        _ => Layout::Selig,
    };
    reply(Value::String(write(&a.name, &a.points, layout)))
}

#[derive(Deserialize)]
struct Wanted {
    points: Vec<[f64; 2]>,
    controls: usize,
}

#[wasm_bindgen]
pub fn foil_fit(text: &str) -> Reply {
    let a: Wanted = args(text)?;
    if a.points.len() < 5 {
        return Err(fail(&Error::TooFewPoints { count: a.points.len() }));
    }
    let s = Shape::new(a.points);
    let f = fit(&s, a.controls);
    reply(json!({ "off": s.distance(&Shape::from_controls(&f)), "upper": f.upper, "lower": f.lower }))
}
