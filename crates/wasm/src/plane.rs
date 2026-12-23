use crate::{Reply, args, f32s, fail, reply, u8s, u32s};
use lift::{Case, Point, geometry};
use model::{Air, Aircraft, Foil, Method, PolarMode, Range, Study};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use viscous::{Polar, PolarSet};
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
struct Shape {
    aircraft: Aircraft,
    foils: Vec<Foil>,
    detail: u32,
}

/// points on one side of a station outline
const OUTLINE: usize = 32;

#[wasm_bindgen]
pub fn plane_shape(text: &str) -> Reply {
    let a: Shape = args(text)?;
    let g = geometry(&a.aircraft, &a.foils).map_err(|e| fail(&e))?;
    let parts: Vec<Value> = g
        .parts(a.detail)
        .iter()
        .map(|p| {
            let mut v = json!({ "id": p.id, "kind": p.kind, "positions": f32s(&p.positions), "normals": f32s(&p.normals), "indices": u32s(&p.indices) });
            if let Some(h) = p.hinge {
                v["hinge"] = json!(h);
                v["moves"] = json!(p.moves);
            }
            v
        })
        .collect();
    let r = g.reference;
    let ribs = &g.wing().ribs;
    let solids = g.solids();
    reply(json!({
        "parts": parts,
        "stations": f32s(&g.outlines(OUTLINE)),
        "area": r.area,
        "span": r.span,
        "mac": r.mac,
        "macAt": r.at,
        "aspect": r.span * r.span / r.area,
        "taper": ribs[ribs.len() - 1].chord / ribs[0].chord,
        "sweep": g.wing().sweep().to_degrees(),
        "wetted": solids.iter().map(|s| s.area).sum::<f64>(),
        "volume": solids.iter().map(|s| s.volume).sum::<f64>(),
    }))
}

/// A section polar the page has computed. Sections without one are answered by the network.
#[derive(Deserialize)]
struct Known {
    foil: String,
    polar: Polar,
}

fn polars(case: &Case, known: Vec<Known>, ncrit: f64) -> PolarSet {
    let mut set = case.polars(ncrit);
    let keys: HashMap<&str, u64> = case.geometry.sheets.iter().flat_map(|s| &s.ribs).map(|r| (r.foil.as_str(), r.profile.key)).collect();
    for k in known {
        if let Some(&key) = keys.get(k.foil.as_str()) {
            set.insert(key, k.polar);
        }
    }
    set
}

fn point(case: &Case, p: &Point, arrays: bool) -> Value {
    let c = &p.condition;
    let k = &p.solution.coefficients;
    let controls: Map<String, Value> =
        case.lattice.controls().iter().zip(&c.controls).map(|(i, a)| (i.id.clone(), json!(a.to_degrees()))).collect();
    let mut v = json!(k);
    let more = json!({
        "alpha": c.alpha.to_degrees(),
        "beta": c.beta.to_degrees(),
        "speed": c.speed,
        "controls": controls,
        "stalled": p.solution.loads.stalled,
        "ok": p.note.is_none(),
        "force": p.solution.loads.force,
        "moment": p.solution.loads.moment,
    });
    v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    if let Some(n) = p.note {
        v["note"] = json!(n);
    }
    if arrays {
        let s = &p.solution.strips;
        let degrees = |v: &[f32]| f32s(&v.iter().map(|a| a.to_degrees()).collect::<Vec<_>>());
        v["strips"] = json!({
            "surface": u8s(&s.surface),
            "y": f32s(&s.y),
            "at": f32s(&s.at),
            "chord": f32s(&s.chord),
            "width": f32s(&s.width),
            "cl": f32s(&s.cl),
            "cd": f32s(&s.cd),
            "cm": f32s(&s.cm),
            "alphaI": degrees(&s.alpha_i),
            "alpha": degrees(&s.alpha),
            "reynolds": f32s(&s.reynolds),
            "stalled": u8s(&s.stalled),
        });
        match &p.skin {
            Some(s) => {
                v["surface"] = json!({ "positions": f32s(&s.positions), "normals": f32s(&s.normals), "indices": u32s(&s.indices), "cp": f32s(&s.cp) });
            }
            None => v["panels"] = json!({ "corners": f32s(&p.solution.corners), "dcp": f32s(&p.solution.dcp) }),
        }
    }
    v
}

fn natural() -> f64 {
    9.0
}

fn lattice() -> Method {
    Method::Lattice
}

fn viscous() -> bool {
    true
}

#[derive(Deserialize)]
struct Condition {
    alpha: f64,
    #[serde(default)]
    beta: f64,
    speed: f64,
    air: Air,
    /// degrees by id, the others stay as the document has them
    #[serde(default)]
    controls: HashMap<String, f64>,
    #[serde(default = "natural")]
    ncrit: f64,
    #[serde(default = "viscous")]
    viscous: bool,
    #[serde(default = "lattice")]
    method: Method,
}

#[derive(Deserialize)]
struct Solve {
    aircraft: Aircraft,
    foils: Vec<Foil>,
    condition: Condition,
    #[serde(default)]
    polars: Vec<Known>,
}

#[wasm_bindgen]
pub fn plane_solve(text: &str) -> Reply {
    let mut a: Solve = args(text)?;
    for control in a.aircraft.surfaces.iter_mut().flat_map(|s| &mut s.controls) {
        if let Some(&angle) = a.condition.controls.get(&control.id) {
            control.deflection = angle;
        }
    }
    let case = Case::with(&a.aircraft, &a.foils, a.condition.method).map_err(|e| fail(&e))?;
    let c = a.condition;
    let set = c.viscous.then(|| polars(&case, a.polars, c.ncrit));
    let p = case.point(PolarMode::Speed, c.alpha.to_radians(), c.beta.to_radians(), c.speed, c.air, set.as_ref());
    reply(point(&case, &p, true))
}

#[derive(Deserialize)]
struct Job {
    aircraft: Aircraft,
    foils: Vec<Foil>,
    study: Study,
    #[serde(default)]
    polars: Vec<Known>,
}

fn wrong() -> JsValue {
    fail(&json!({ "code": "study" }))
}

#[wasm_bindgen]
pub struct PlanePolar {
    case: Case,
    set: Option<PolarSet>,
    mode: PolarMode,
    speed: f64,
    alpha: Range,
    beta: f64,
    air: Air,
    next: usize,
}

#[wasm_bindgen]
impl PlanePolar {
    #[wasm_bindgen(constructor)]
    pub fn new(text: &str) -> Result<PlanePolar, JsValue> {
        let a: Job = args(text)?;
        let Study::Polar { mode, speed, alpha, beta, viscous, ncrit, air, method, .. } = a.study else { return Err(wrong()) };
        let case = Case::with(&a.aircraft, &a.foils, method).map_err(|e| fail(&e))?;
        let set = viscous.then(|| polars(&case, a.polars, ncrit));
        Ok(PlanePolar { case, set, mode, speed, alpha, beta, air, next: 0 })
    }

    pub fn step(&mut self) -> Reply {
        let r = self.alpha;
        let step = r.step.abs().max(1e-3);
        let count = ((r.to - r.from).abs() / step + 1e-6) as usize;
        if self.next > count {
            return Ok(JsValue::NULL);
        }
        let alpha = r.from + step * self.next as f64 * (r.to - r.from).signum();
        self.next += 1;
        let p = self.case.point(self.mode, alpha.to_radians(), self.beta.to_radians(), self.speed, self.air, self.set.as_ref());
        reply(point(&self.case, &p, true))
    }
}

#[wasm_bindgen]
pub fn plane_needs(text: &str) -> Reply {
    let a: Job = args(text)?;
    let case = Case::new(&a.aircraft, &a.foils).map_err(|e| fail(&e))?;
    let near = |alpha: f64| Range { from: alpha - 4.0, to: alpha + 4.0, step: 0.5 };
    let wide = Range { from: -4.0, to: 14.0, step: 0.5 };
    let needs = match a.study {
        Study::Polar { viscous: false, .. } | Study::Section { .. } | Study::Tunnel { .. } => vec![],
        Study::Polar { mode, speed, alpha, beta, ncrit, air, .. } => case.needs(mode, alpha, beta, speed, air, ncrit),
        Study::Modes { speed, air, .. } | Study::Flight { speed, air, .. } => case.needs(PolarMode::Speed, wide, 0.0, speed, air, 9.0),
        Study::Motion { speed, alpha, air, .. } => case.needs(PolarMode::Speed, near(alpha), 0.0, speed, air, 9.0),
    };
    let list: Vec<Value> = needs.iter().map(|n| json!({ "foil": n.foil, "flap": 0, "reynolds": n.reynolds, "alpha": n.alpha })).collect();
    reply(json!(list))
}
