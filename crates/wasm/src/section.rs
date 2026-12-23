use foil::Shape;
use model::Range;
use serde::Deserialize;
use serde_json::{Value, json, to_value};
use viscous::{Layer, Op, Point, Polar, Solver, Sweep};
use wasm_bindgen::prelude::*;

use crate::{Reply, args, f64s, fail, reply};

#[derive(Deserialize)]
struct Estimate {
    points: Vec<[f64; 2]>,
    reynolds: Vec<f64>,
    alpha: Vec<f64>,
    ncrit: f64,
    trip: [f64; 2],
}

#[wasm_bindgen]
pub fn section_estimate(text: &str) -> Reply {
    let a: Estimate = args(text)?;
    let shape = Shape::new(a.points);
    let polars: Vec<Polar> = a
        .reynolds
        .iter()
        .map(|&reynolds| {
            let op = Op { reynolds, mach: 0.0, ncrit: a.ncrit, trip: a.trip };
            Polar { reynolds, mach: 0.0, ncrit: a.ncrit, estimated: true, points: viscous::estimate(&shape, &op, &a.alpha) }
        })
        .collect();
    reply(to_value(polars).unwrap())
}

#[derive(Deserialize)]
struct Sweeping {
    points: Vec<[f64; 2]>,
    #[serde(flatten)]
    op: Op,
    alpha: Range,
}

/// Points as they are found, which is not in the order of the angles. The result has them in order.
#[wasm_bindgen]
pub struct SectionPolar {
    op: Op,
    sweep: Sweep,
    points: Vec<Point>,
}

#[wasm_bindgen]
impl SectionPolar {
    #[wasm_bindgen(constructor)]
    pub fn new(text: &str) -> Result<SectionPolar, JsValue> {
        const MOST: f64 = 1000.0;
        let Sweeping { points, op, alpha: Range { from, to, step } } = args(text)?;
        let count = ((to - from) / step + 1e-6).floor();
        if !(0.0..MOST).contains(&count) {
            return Err(fail(&json!({ "code": "range" })));
        }
        let alpha: Vec<f64> = (0..=count as usize).map(|i| from + i as f64 * step).collect();
        Ok(SectionPolar { op, sweep: Sweep::new(&Shape::new(points), &op, &alpha), points: vec![] })
    }

    pub fn step(&mut self) -> Result<Option<js_sys::Array>, JsValue> {
        let Some(p) = self.sweep.next() else { return Ok(None) };
        self.points.push(p);
        Ok(Some(reply(to_value(p).unwrap())?.into()))
    }

    pub fn result(&mut self) -> Reply {
        let mut points = std::mem::take(&mut self.points);
        points.sort_by(|a, b| a.alpha.total_cmp(&b.alpha));
        let Op { reynolds, mach, ncrit, .. } = self.op;
        reply(to_value(Polar { reynolds, mach, ncrit, estimated: false, points }).unwrap())
    }
}

#[derive(Deserialize)]
struct At {
    points: Vec<[f64; 2]>,
    #[serde(flatten)]
    op: Op,
    alpha: Option<f64>,
    cl: Option<f64>,
}

fn arrays(l: &Layer) -> Value {
    json!({
        "x": f64s(&l.x), "y": f64s(&l.y), "cp": f64s(&l.cp), "cpInviscid": f64s(&l.cp_inviscid),
        "delta": f64s(&l.delta), "theta": f64s(&l.theta), "h": f64s(&l.shape), "cf": f64s(&l.cf), "n": f64s(&l.n),
    })
}

/// One point with everything along both surfaces and the wake. `x` and `cp` run from the upper trailing edge around the nose.
#[wasm_bindgen]
pub fn section_point(text: &str) -> Reply {
    let a: At = args(text)?;
    let shape = Shape::new(a.points);
    let lost = || fail(&json!({ "code": "noSolution" }));
    let mut solver = Solver::new(&shape, &a.op).ok_or_else(lost)?;
    let point = match (a.alpha, a.cl) {
        (Some(alpha), _) => solver.reach(alpha),
        (None, Some(cl)) => solver.at_cl(cl),
        _ => return Err(fail(&json!({ "code": "arguments", "detail": "alpha or cl" }))),
    };
    let point = point.ok_or_else(lost)?;
    let l = solver.layers().ok_or_else(lost)?;
    let around = |f: fn(&Layer) -> &Vec<f64>| -> Vec<f64> { f(&l.upper).iter().rev().chain(f(&l.lower)).copied().collect() };
    let mut v = to_value(point).unwrap();
    v["x"] = f64s(&around(|l| &l.x));
    v["cp"] = f64s(&around(|l| &l.cp));
    v["cpInviscid"] = f64s(&around(|l| &l.cp_inviscid));
    v["upper"] = arrays(&l.upper);
    v["lower"] = arrays(&l.lower);
    v["wake"] = arrays(&l.wake);
    reply(v)
}

#[derive(Deserialize)]
struct Wanted {
    points: Vec<[f64; 2]>,
    alpha: f64,
    cp: Vec<f64>,
}

/// `cp` at the places of `cpInviscid` of `section.point`, some of it dragged elsewhere.
#[wasm_bindgen]
pub fn section_inverse(text: &str) -> Reply {
    let a: Wanted = args(text)?;
    let shape = viscous::inverse(&Shape::new(a.points), a.alpha, &a.cp).ok_or_else(|| fail(&json!({ "code": "noSolution" })))?;
    reply(json!({ "points": shape.points }))
}
