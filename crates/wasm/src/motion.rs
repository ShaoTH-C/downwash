use crate::{Reply, args, f32s, fail, reply};
use lift::{ControlInfo, Geometry, Lattice};
use model::{Air, Aircraft, Foil, Input, Study};
use motion::{Flight, Frame, Linear, Mode, Path, Setup, Sweep, SweepFrame, Trim, Unsteady, level, linearise, margin, trim_speed};
use serde::Deserialize;
use serde_json::{Map, Value, json, to_value};
use std::cell::RefCell;
use std::rc::Rc;
use viscous::{Polar, PolarSet};
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
struct Plane {
    aircraft: Aircraft,
    foils: Vec<Foil>,
}

#[derive(Deserialize)]
struct Section {
    foil: String,
    #[serde(default)]
    flap: f64,
    polar: Polar,
}

#[derive(Deserialize)]
struct Job {
    #[serde(flatten)]
    plane: Plane,
    study: Study,
    #[serde(default)]
    polars: Vec<Section>,
    #[serde(default)]
    speeds: Vec<f64>,
    #[serde(default)]
    inputs: Vec<Input>,
    #[serde(default)]
    duration: f64,
}

const NCRIT: f64 = 9.0;

fn sections(plane: &Plane, polars: Vec<Section>) -> Result<Rc<PolarSet>, JsValue> {
    let mut set = PolarSet::new(polars.first().map_or(NCRIT, |p| p.polar.ncrit));
    let mut keys = Vec::new();
    for f in &plane.foils {
        let shape = foil::build(f, &plane.foils).map_err(|e| fail(&e))?;
        set.register(&shape);
        keys.push((f.id.clone(), shape.key()));
    }
    for p in polars.into_iter().filter(|p| p.flap == 0.0) {
        if let Some((_, key)) = keys.iter().find(|(id, _)| *id == p.foil) {
            set.insert(*key, p.polar);
        }
    }
    Ok(Rc::new(set))
}

fn wrong() -> JsValue {
    fail(&json!({ "code": "arguments", "detail": "study" }))
}

fn setup(job: &mut Job, air: Air) -> Result<Setup, JsValue> {
    let set = sections(&job.plane, std::mem::take(&mut job.polars))?;
    Setup::new(&job.plane.aircraft, &job.plane.foils, air, Some(set)).map_err(|e| fail(&e))
}

type Shaped = (String, Rc<Geometry>, Rc<Lattice>);

thread_local! {
    /// geometry and lattice of the last call: moving a mass changes neither
    static LAST: RefCell<Option<Shaped>> = const { RefCell::new(None) };
}

fn shaped(a: &Plane) -> Result<(Rc<Geometry>, Rc<Lattice>), JsValue> {
    let key = serde_json::to_string(&(&a.aircraft.surfaces, &a.aircraft.bodies, &a.foils)).unwrap();
    if let Some(found) = LAST.with_borrow(|l| l.as_ref().filter(|l| l.0 == key).map(|l| (l.1.clone(), l.2.clone()))) {
        return Ok(found);
    }
    let geometry = Rc::new(lift::geometry(&a.aircraft, &a.foils).map_err(|e| fail(&e))?);
    let lattice = Rc::new(Lattice::new(&geometry));
    LAST.set(Some((key, geometry.clone(), lattice.clone())));
    Ok((geometry, lattice))
}

#[wasm_bindgen]
pub fn motion_balance(text: &str) -> Reply {
    let a: Plane = args(text)?;
    let (geometry, lattice) = shaped(&a)?;
    let s = Setup::with(&a.aircraft, geometry, lattice, Air::default(), None).map_err(|e| fail(&e))?;
    let b = &s.case.body;
    let i = &b.inertia;
    let m = margin(&s.case, 0.05, 10.0);
    reply(json!({
        "mass": b.mass, "cg": b.cg, "inertia": [i[0][0], i[1][1], i[2][2], -i[0][2]],
        "neutralPoint": m.neutral, "staticMargin": 100.0 * m.margin,
    }))
}

fn trim_json(t: &Trim, infos: &[ControlInfo]) -> Value {
    let controls: Map<String, Value> = infos.iter().zip(&t.point.controls).map(|(i, a)| (i.id.clone(), json!(a.to_degrees()))).collect();
    json!({
        "alpha": t.point.alpha.to_degrees(), "elevator": t.elevator.map(f64::to_degrees), "gamma": t.path.to_degrees(), "speed": t.point.speed,
        "sink": -t.point.speed * t.path.sin(), "glide": -1.0 / t.path.tan(), "controls": controls,
    })
}

fn mode_json(m: &Mode) -> Value {
    let shape: Vec<f64> = m.shape.iter().flat_map(|c| [c.re, c.im]).collect();
    json!({
        "name": m.name, "re": m.value.re, "im": m.value.im, "wn": m.wn, "zeta": m.zeta, "period": m.period, "half": m.half,
        "level": level(m), "shape": shape,
    })
}

const ROWS: [&str; 6] = ["CL", "CD", "CY", "Cl", "Cm", "Cn"];

fn derivatives_json(l: &Linear, infos: &[ControlInfo]) -> Value {
    let d = &l.derivatives;
    let mut out = Map::new();
    for (i, row) in ROWS.iter().enumerate() {
        out.insert(row.to_string(), json!(d.base[i]));
        for (k, by) in ["V", "a", "b"].iter().enumerate() {
            out.insert(format!("{row}{by}"), json!(d.motion[i][k]));
        }
        for (k, by) in ["p", "q", "r"].iter().enumerate() {
            out.insert(format!("{row}{by}"), json!(d.rates[i][k]));
        }
        for (info, c) in infos.iter().zip(&d.controls) {
            out.insert(format!("{row}.{}", info.id), json!(c[i]));
        }
    }
    Value::Object(out)
}

#[wasm_bindgen]
pub fn motion_modes(text: &str) -> Reply {
    let mut a: Job = args(text)?;
    let Study::Modes { speed, air, .. } = a.study.clone() else { return Err(wrong()) };
    let s = setup(&mut a, air)?;
    let trim = trim_speed(&s.case, speed).map_err(|e| fail(&e))?;
    let linear = linearise(&s.case, &trim);
    let infos = s.case.aero.controls();
    reply(json!({
        "trim": trim_json(&trim, infos),
        "derivatives": derivatives_json(&linear, infos),
        "modes": linear.modes().iter().map(mode_json).collect::<Vec<_>>(),
    }))
}

/// One part per speed: the modes, or why there is no trim.
#[wasm_bindgen]
pub struct MotionLocus {
    setup: Setup,
    speeds: Vec<f64>,
    next: usize,
}

#[wasm_bindgen]
impl MotionLocus {
    #[wasm_bindgen(constructor)]
    pub fn new(text: &str) -> Result<MotionLocus, JsValue> {
        let mut a: Job = args(text)?;
        let Study::Modes { air, .. } = a.study else { return Err(wrong()) };
        Ok(MotionLocus { setup: setup(&mut a, air)?, speeds: a.speeds, next: 0 })
    }

    pub fn step(&mut self) -> Reply {
        let Some(&speed) = self.speeds.get(self.next) else { return Ok(JsValue::NULL) };
        self.next += 1;
        let case = &self.setup.case;
        reply(match trim_speed(case, speed) {
            Ok(t) => {
                let modes = linearise(case, &t).modes();
                json!({ "speed": speed, "trim": trim_json(&t, case.aero.controls()), "modes": modes.iter().map(mode_json).collect::<Vec<_>>() })
            }
            Err(e) => json!({ "speed": speed, "error": e, "modes": [] }),
        })
    }
}

/// Small motions about the trim: angles in degrees, speeds in m/s, rates in degrees per second.
#[wasm_bindgen]
pub fn motion_response(text: &str) -> Reply {
    let mut a: Job = args(text)?;
    let Study::Modes { speed, air, .. } = a.study.clone() else { return Err(wrong()) };
    let s = setup(&mut a, air)?;
    let trim = trim_speed(&s.case, speed).map_err(|e| fail(&e))?;
    let infos = s.case.aero.controls();
    let input = |t: f64| infos.iter().map(|c| a.inputs.iter().filter(|i| i.control == c.role).map(|i| motion::deflection(i, t)).sum()).collect();
    let step = 0.01;
    let rows = linearise(&s.case, &trim).response(a.duration.clamp(1.0, 600.0), step, [0.0; 8], input);
    let mut out = Map::new();
    out.insert("step".into(), json!(step));
    for (k, name) in ["u", "w", "q", "theta", "v", "p", "r", "phi"].iter().enumerate() {
        let factor = if [2, 3, 5, 6, 7].contains(&k) { 1f64.to_degrees() } else { 1.0 };
        out.insert(name.to_string(), f32s(&rows.iter().map(|r| (r[k] * factor) as f32).collect::<Vec<_>>()));
    }
    reply(Value::Object(out))
}

fn wake_json(v: &Unsteady) -> Value {
    v.wake()
        .map(|(columns, nodes, strength)| {
            // the last row lies a kilometre behind
            let near = nodes.len() - if nodes.len() > columns * 2 { columns } else { 0 };
            let nodes: Vec<f32> = nodes[..near].iter().flat_map(|p| p.map(|v| v as f32)).collect();
            let strength: Vec<f32> = strength.iter().take((near / columns).saturating_sub(1) * (columns - 1)).map(|v| *v as f32).collect();
            json!({ "columns": columns, "nodes": f32s(&nodes), "strength": f32s(&strength) })
        })
        .collect()
}

/// How long one `step` computes, milliseconds.
const SLICE: f64 = 40.0;

/// Parts are lists of frames. With the free wake the last frame of a part carries it as `wake`.
#[wasm_bindgen]
pub struct MotionFlight {
    flight: Flight,
    duration: f64,
    trim: Value,
    controls: Vec<String>,
}

/// integration steps per frame
const EVERY: usize = 2;

#[wasm_bindgen]
impl MotionFlight {
    #[wasm_bindgen(constructor)]
    pub fn new(text: &str) -> Result<MotionFlight, JsValue> {
        let mut a: Job = args(text)?;
        let Study::Flight { speed, duration, model, inputs, wind, air, .. } = a.study.clone() else { return Err(wrong()) };
        let s = setup(&mut a, air)?;
        let (trim, flight) = s.flight(speed, model, &inputs, &wind).map_err(|e| fail(&e))?;
        let infos = s.case.aero.controls();
        Ok(MotionFlight { trim: trim_json(&trim, infos), controls: infos.iter().map(|i| i.id.clone()).collect(), flight, duration })
    }

    pub fn step(&mut self) -> Reply {
        if self.flight.time() > self.duration {
            return Ok(JsValue::NULL);
        }
        let end = js_sys::Date::now() + SLICE;
        let mut frames: Vec<Frame> = Vec::new();
        while self.flight.time() <= self.duration && (frames.is_empty() || js_sys::Date::now() < end) {
            frames.push(self.flight.frame());
            for _ in 0..EVERY {
                self.flight.advance().map_err(|e| fail(&e))?;
            }
        }
        let mut out = to_value(&frames).unwrap();
        if let (Some(v), Some(last)) = (self.flight.vortices(), out.as_array_mut().and_then(|a| a.last_mut())) {
            last["wake"] = wake_json(v);
        }
        reply(out)
    }

    /// The trim it started from and the names of `controls` in the frames.
    pub fn result(&self) -> Reply {
        reply(json!({ "trim": self.trim, "controls": self.controls }))
    }
}

/// Parts are `{frames, wake}`.
#[wasm_bindgen]
pub struct MotionUnsteady {
    sweep: Sweep,
}

#[wasm_bindgen]
impl MotionUnsteady {
    #[wasm_bindgen(constructor)]
    pub fn new(text: &str) -> Result<MotionUnsteady, JsValue> {
        let mut a: Job = args(text)?;
        let Study::Motion { speed, alpha, pitch, plunge, wind, duration, air, .. } = a.study.clone() else { return Err(wrong()) };
        let s = setup(&mut a, air)?;
        Ok(MotionUnsteady { sweep: s.sweep(Path { speed, alpha, pitch, plunge, duration }, &wind) })
    }

    pub fn step(&mut self) -> Reply {
        let end = js_sys::Date::now() + SLICE;
        let mut frames: Vec<SweepFrame> = Vec::new();
        while frames.is_empty() || js_sys::Date::now() < end {
            match self.sweep.advance() {
                Some(f) => frames.push(f),
                None if frames.is_empty() => return Ok(JsValue::NULL),
                None => break,
            }
        }
        reply(json!({ "frames": frames, "wake": wake_json(&self.sweep.vortices) }))
    }
}
