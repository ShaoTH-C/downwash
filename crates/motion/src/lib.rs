//! Flight axes in here: x forward, y right, z down. `lift::flight` converts.

use lift::{Condition, ControlInfo, Lattice, Loads, Reference, V3};
use model::{Air, ControlRole};
pub use model::{Input, Wind};
use serde::Serialize;
use std::rc::Rc;
use viscous::PolarSet;

mod apparent;
mod balance;
mod flight;
mod levels;
mod linear;
mod study;
mod table;
mod trim;
mod unsteady;
mod wind;
pub mod vec;

pub use apparent::{M6, apparent};
pub use balance::{Margin, margin, weigh};
pub use flight::{Flight, Frame, Source, State, WakeSource, deflection};
pub use levels::level;
pub use linear::{Derivatives, Linear, Mode, Name, linearise, locus};
pub use study::{Path, Setup, Sweep, SweepFrame};
pub use table::Table;
pub use trim::{Trim, trim_at, trim_speed};
pub use unsteady::{Options, Pose, Unsteady};
pub use wind::{Turbulence, Weather};

pub const G: f64 = 9.80665;

pub trait Aero {
    /// `wind`: velocity of the air at a point of the aircraft, geometry axes
    fn loads(&self, c: &Condition, wind: &dyn Fn(V3) -> V3) -> Loads;
    fn controls(&self) -> &[ControlInfo];
}

pub struct Steady {
    pub lattice: Rc<Lattice>,
    pub polars: Option<Rc<PolarSet>>,
}

impl Aero for Steady {
    fn loads(&self, c: &Condition, wind: &dyn Fn(V3) -> V3) -> Loads {
        self.lattice.loads_in(c, wind, self.polars.as_deref())
    }

    fn controls(&self) -> &[ControlInfo] {
        self.lattice.controls()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "code", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Error {
    NoMass,
    /// `needed` in degrees, `moment` in N m: what is missing with the elevator at its limit
    ElevatorLimit { needed: f64, limit: f64, moment: f64 },
    NotEnoughLift { share: f64, speed: Option<f64> },
    NoTrim,
    Diverged { t: f64 },
    #[serde(untagged)]
    Geometry(lift::Error),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inertial {
    pub mass: f64,
    /// geometry axes
    pub cg: V3,
    /// tensor about the centre of gravity, flight axes
    pub inertia: vec::M3,
}

#[derive(Clone)]
pub struct Case {
    pub aero: Rc<dyn Aero>,
    pub body: Inertial,
    /// apparent mass of the air, zero where the loads have it already
    pub apparent: M6,
    pub reference: Reference,
    pub air: Air,
    /// control angles of the document, radians
    pub settings: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub speed: f64,
    pub alpha: f64,
    pub beta: f64,
    pub rates: V3,
    pub controls: Vec<f64>,
}

impl Case {
    pub fn loads(&self, p: &Point) -> [V3; 2] {
        let l = self.aero.loads(&self.condition(p), &|_| [0.0; 3]);
        [lift::flight(l.force), lift::flight(l.moment)]
    }

    pub fn condition(&self, p: &Point) -> Condition {
        Condition {
            alpha: p.alpha,
            beta: p.beta,
            speed: p.speed,
            omega: lift::flight(p.rates),
            controls: p.controls.clone(),
            about: self.body.cg,
            air: self.air,
        }
    }

    pub fn straight(&self, speed: f64, alpha: f64) -> Point {
        Point { speed, alpha, beta: 0.0, rates: [0.0; 3], controls: self.settings.clone() }
    }

    pub fn has(&self, role: ControlRole) -> bool {
        self.aero.controls().iter().any(|c| c.role == role)
    }

    pub fn moved(&self, role: ControlRole, by: f64) -> Vec<f64> {
        let mut out = self.settings.clone();
        for (angle, c) in out.iter_mut().zip(self.aero.controls()) {
            if c.role == role {
                *angle += by;
            }
        }
        out
    }

    pub fn weight(&self) -> f64 {
        self.body.mass * G
    }
}

impl From<lift::Error> for Error {
    fn from(e: lift::Error) -> Error {
        Error::Geometry(e)
    }
}
