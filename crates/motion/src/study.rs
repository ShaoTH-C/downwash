use crate::{Case, Error, Flight, Input, Options, Source, Steady, Table, Trim, Unsteady, WakeSource, Wind, apparent, linearise, trim_speed, weigh};
use crate::vec::*;
use crate::{Pose, Weather};
use lift::{Geometry, Lattice, V3, flight, geometry};
use model::{Air, Aircraft, FlightModel, Foil, Wave};
use serde::Serialize;
use std::f64::consts::TAU;
use std::rc::Rc;
use viscous::PolarSet;

pub struct Setup {
    pub geometry: Rc<Geometry>,
    pub lattice: Rc<Lattice>,
    pub case: Case,
}

impl Setup {
    pub fn new(aircraft: &Aircraft, foils: &[Foil], air: Air, polars: Option<Rc<PolarSet>>) -> Result<Setup, Error> {
        let geometry = Rc::new(geometry(aircraft, foils)?);
        let lattice = Rc::new(Lattice::new(&geometry));
        Setup::with(aircraft, geometry, lattice, air, polars)
    }

    pub fn with(aircraft: &Aircraft, geometry: Rc<Geometry>, lattice: Rc<Lattice>, air: Air, polars: Option<Rc<PolarSet>>) -> Result<Setup, Error> {
        let body = weigh(aircraft, &geometry)?;
        let case = Case {
            body,
            apparent: apparent(&geometry, body.cg, air.density),
            reference: geometry.reference,
            air,
            settings: lattice.settings().to_vec(),
            aero: Rc::new(Steady { lattice: lattice.clone(), polars }),
        };
        Ok(Setup { geometry, lattice, case })
    }

    pub fn flight(&self, speed: f64, model: FlightModel, inputs: &[Input], wind: &[Wind]) -> Result<(Trim, Flight), Error> {
        let trim = trim_speed(&self.case, speed)?;
        let table = Table::new(&self.case, linearise(&self.case, &trim).derivatives);
        let mut case = self.case.clone();
        let source = match model {
            FlightModel::Linear => {
                case.aero = Rc::new(table);
                Source::Direct
            }
            FlightModel::Lattice => Source::Once(Box::new(table)),
            FlightModel::Wake => {
                case.apparent = [[0.0; 6]; 6];
                let vortices = Unsteady::new(&self.geometry, self.case.body.cg, self.case.air, Options::default());
                let inviscid = Rc::new(Steady { lattice: self.lattice.clone(), polars: None });
                Source::Wake(Box::new(WakeSource::new(vortices, table, inviscid)))
            }
        };
        let step = if model == FlightModel::Wake { 2.0 * STEP } else { STEP };
        let mut flight = Flight::new(&case, &trim, inputs, wind, step, source);
        if model != FlightModel::Linear {
            flight.lean(LEAN);
        }
        Ok((trim, flight))
    }
}

/// seconds
const STEP: f64 = 0.005;
/// First bank angle, radians. A perfectly symmetric glider would never drop a wing in a stall.
const LEAN: f64 = 1e-3;

pub struct Path {
    pub speed: f64,
    /// degrees
    pub alpha: f64,
    pub pitch: Option<Wave>,
    pub plunge: Option<Wave>,
    pub duration: f64,
}

pub struct Sweep {
    pub path: Path,
    pub vortices: Unsteady,
    pub step: f64,
    pub count: usize,
    case: Case,
    weather: Weather,
}

#[derive(Clone, Debug, Serialize)]
pub struct SweepFrame {
    pub t: f64,
    /// degrees
    pub alpha: f64,
    pub height: f64,
    pub position: V3,
    pub attitude: [f64; 4],
    #[serde(rename = "CL")]
    pub lift: f64,
    #[serde(rename = "CD")]
    pub drag: f64,
    #[serde(rename = "Cm")]
    pub pitch: f64,
}

impl Setup {
    pub fn sweep(&self, path: Path, wind: &[Wind]) -> Sweep {
        let mut o = Options { chordwise: 8, ..Options::default() };
        let r = &self.case.reference;
        let fastest = [&path.pitch, &path.plunge].into_iter().flatten().map(|w| w.frequency).fold(0.0, f64::max);
        let panel = r.mac / (o.chordwise as f64 * path.speed);
        let step = (1.0 / (48.0 * fastest.max(1e-9))).clamp(panel, 3.0 * panel);
        o.rows = ((3.0 * r.span / (path.speed * step)) as usize).clamp(20, 80);
        let vortices = Unsteady::new(&self.geometry, self.case.body.cg, self.case.air, o);
        Sweep { vortices, step, count: 0, case: self.case.clone(), weather: Weather::new(wind, r.span), path }
    }
}

impl Sweep {
    pub fn advance(&mut self) -> Option<SweepFrame> {
        let t = self.count as f64 * self.step;
        if t > self.path.duration {
            return None;
        }
        let u = self.path.speed;
        let wave = |w: &Option<Wave>| {
            let Some(w) = w else { return [0.0; 2] };
            let k = TAU * w.frequency;
            [w.amplitude * (k * t).sin(), w.amplitude * k * (k * t).cos()]
        };
        let [swing, rate] = wave(&self.path.pitch).map(f64::to_radians);
        let [height, climb] = wave(&self.path.plunge);
        let angle = self.path.alpha.to_radians() + swing;
        let (s, c) = angle.sin_cos();
        let turn = [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]];
        let back = transpose(&turn);
        let about = self.case.body.cg;
        let pose = Pose {
            place: [-u * t, 0.0, height],
            turn,
            velocity: times(&back, [-u, 0.0, climb]),
            omega: [0.0, rate, 0.0],
            controls: self.case.settings.clone(),
        };
        if self.count == 0 {
            self.vortices.settle(&pose, self.step);
        }
        self.weather.reach(u * t + 10.0);
        let weather = &self.weather;
        let l = self.vortices.step(&pose, self.step, &|r| {
            let d = times(&turn, sub(r, about));
            let ahead = u * t - d[0];
            times(&back, flight(add(weather.gust(ahead), weather.rough(ahead, d[1]))))
        });
        self.count += 1;
        let r = &self.case.reference;
        let force = scale(times(&turn, l.force), 1.0 / (0.5 * self.case.air.density * u * u * r.area));
        Some(SweepFrame {
            t,
            alpha: angle.to_degrees(),
            height,
            position: pose.place,
            attitude: [0.0, (angle / 2.0).sin(), 0.0, (angle / 2.0).cos()],
            lift: force[2],
            drag: force[0],
            pitch: l.moment[1] / (0.5 * self.case.air.density * u * u * r.area * r.mac),
        })
    }
}
