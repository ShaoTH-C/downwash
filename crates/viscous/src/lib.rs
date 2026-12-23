use foil::Shape;
use serde::{Deserialize, Serialize};

mod closures;
mod coupled;
mod dense;
mod dual;
mod inverse;
mod lookup;
#[cfg(test)]
mod naca;
mod network;
mod newton;
mod panels;
#[cfg(test)]
mod reference;
mod solver;
mod station;

pub use inverse::inverse;
pub use lookup::{PolarSet, Section, Source};
pub use solver::{Layer, Layers, NODES, Solver, Sweep};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Op {
    pub reynolds: f64,
    pub mach: f64,
    pub ncrit: f64,
    /// forced transition, chord fraction on the upper and the lower side, 1 is free
    pub trip: [f64; 2],
}

/// One point of a polar. `alpha` in degrees, as in every polar file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub alpha: f64,
    pub cl: f64,
    pub cd: f64,
    /// zero when the network answers, it knows only the sum
    pub cdp: f64,
    pub cm: f64,
    pub xtr: [f64; 2],
    pub ok: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Polar {
    pub reynolds: f64,
    pub mach: f64,
    pub ncrit: f64,
    pub estimated: bool,
    pub points: Vec<Point>,
}

pub fn estimate(shape: &Shape, op: &Op, alpha_deg: &[f64]) -> Vec<Point> {
    let fit = network::Fit::new(&shape.points);
    alpha_deg.iter().map(|&a| fit.at(op, a).0).collect()
}

pub fn confidence(shape: &Shape, op: &Op, alpha_deg: &[f64]) -> Vec<f64> {
    let fit = network::Fit::new(&shape.points);
    alpha_deg.iter().map(|&a| fit.at(op, a).1).collect()
}

/// Pressure on the outline, from the upper trailing edge around the nose.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pressure {
    pub cl: f64,
    pub cm: f64,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub cp: Vec<f64>,
}

pub fn inviscid(shape: &Shape, alpha_deg: f64) -> Option<Pressure> {
    let nodes: Vec<_> = shape.panels(NODES).into_iter().rev().collect();
    let body = panels::Body::new(nodes, None)?;
    let alpha = alpha_deg.to_radians();
    let gas = closures::Gas::new(&Op { reynolds: 1e6, mach: 0.0, ncrit: 9.0, trip: [1.0; 2] });
    let speed = body.speed(alpha);
    let (f, _) = coupled::pressure_forces(&body.nodes, &gas, &speed, alpha);
    let back = || body.nodes.iter().rev();
    Some(Pressure {
        cl: f.cl,
        cm: f.cm,
        x: back().map(|p| p[0]).collect(),
        y: back().map(|p| p[1]).collect(),
        cp: speed.iter().rev().map(|u| gas.cp(*u)[0]).collect(),
    })
}
