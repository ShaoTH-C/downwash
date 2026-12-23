use crate::apparent::{M6, hindered};
use crate::vec::*;
use crate::{Aero, Case, Error, G, Pose, Table, Trim, Unsteady, wind::Weather};
use lift::{Condition, Loads, V3, flight};
use model::{Input, InputShape, Wind};
use num::ode::rk4;
use serde::Serialize;
use std::rc::Rc;

/// Earth axes here are the geometry axes of the aircraft standing level at the start: x against the first heading, y right, z up.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Frame {
    pub t: f64,
    pub position: V3,
    /// x y z w, turns geometry axes into earth axes
    pub attitude: [f64; 4],
    pub velocity: V3,
    /// p q r, degrees per second
    pub rates: V3,
    /// against the air at the centre of gravity, degrees
    pub alpha: f64,
    pub beta: f64,
    /// degrees
    pub controls: Vec<f64>,
    pub load: f64,
    #[serde(rename = "CL")]
    pub lift: f64,
    #[serde(rename = "CD")]
    pub drag: f64,
    pub stalled: f64,
}

/// north east down, velocity in body axes, attitude body to earth, rates, length of the path
pub type State = [f64; 14];

pub enum Source {
    Direct,
    Once(Box<Table>),
    Wake(Box<WakeSource>),
}

pub struct WakeSource {
    pub vortices: Unsteady,
    pub table: Table,
    pub inviscid: Rc<dyn Aero>,
    bias: [V3; 2],
}

impl WakeSource {
    pub fn new(vortices: Unsteady, table: Table, inviscid: Rc<dyn Aero>) -> WakeSource {
        WakeSource { vortices, table, inviscid, bias: [[0.0; 3]; 2] }
    }
}

pub struct Flight {
    source: Source,
    now: Option<Loads>,
    case: Case,
    inputs: Vec<Input>,
    weather: Weather,
    trimmed: Vec<f64>,
    inverse: M3,
    hindered: M6,
    pub step: f64,
    pub count: usize,
    pub state: State,
}

fn three(s: &State, k: usize) -> V3 {
    [s[k], s[k + 1], s[k + 2]]
}

fn attitude(s: &State) -> Quat {
    [s[6], s[7], s[8], s[9]]
}

pub fn deflection(i: &Input, t: f64) -> f64 {
    let x = (t - i.at) / i.duration.max(1e-9);
    if x < 0.0 {
        return 0.0;
    }
    let shape = match i.shape {
        InputShape::Step => 1.0,
        _ if x >= 1.0 => 0.0,
        InputShape::Pulse => 1.0,
        InputShape::Doublet => if x < 0.5 { 1.0 } else { -1.0 },
        InputShape::Sine => (std::f64::consts::TAU * x).sin(),
    };
    i.size.to_radians() * shape
}

impl Flight {
    pub fn new(case: &Case, trim: &Trim, inputs: &[Input], wind: &[Wind], step: f64, source: Source) -> Flight {
        let v = trim.point.speed;
        let (sin, cos) = trim.point.alpha.sin_cos();
        let pitch = (trim.path + trim.point.alpha) / 2.0;
        let mut state = [0.0; 14];
        state[3] = v * cos;
        state[5] = v * sin;
        state[6] = pitch.cos();
        state[8] = pitch.sin();
        Flight {
            source,
            now: None,
            case: case.clone(),
            inputs: inputs.to_vec(),
            weather: Weather::new(wind, case.reference.span),
            trimmed: trim.point.controls.clone(),
            inverse: inverse(&case.body.inertia),
            hindered: hindered(&case.body, &case.apparent),
            step,
            count: 0,
            state,
        }
    }

    pub fn lean(&mut self, bank: f64) {
        let [w, x, y, z] = attitude(&self.state);
        let (s, c) = (bank / 2.0).sin_cos();
        self.state[6..10].copy_from_slice(&[w * c - x * s, x * c + w * s, y * c + z * s, z * c - y * s]);
    }

    pub fn time(&self) -> f64 {
        self.count as f64 * self.step
    }

    pub fn controls(&self, t: f64) -> Vec<f64> {
        let infos = self.case.aero.controls();
        self.trimmed
            .iter()
            .zip(infos)
            .map(|(angle, info)| {
                let by: f64 = self.inputs.iter().filter(|i| i.control == info.role).map(|i| deflection(i, t)).sum();
                if by == 0.0 { *angle } else { (angle + by).clamp(info.limits[0], info.limits[1]) }
            })
            .collect()
    }

    fn air(&self, s: &State, d: V3) -> V3 {
        if self.weather.still() {
            return [0.0; 3];
        }
        let q = attitude(s);
        let v = three(s, 3);
        let gust = turn_back(q, self.weather.gust(s[0] + turn(q, d)[0]));
        add(gust, self.weather.rough(s[13] + dot(d, v) / norm(v).max(0.1), d[1]))
    }

    fn condition(&self, t: f64, s: &State) -> Condition {
        let v = three(s, 3);
        let speed = norm(v);
        Condition {
            alpha: v[2].atan2(v[0]),
            beta: if speed > 0.0 { (v[1] / speed).asin() } else { 0.0 },
            speed,
            omega: flight(three(s, 10)),
            controls: self.controls(t),
            about: self.case.body.cg,
            air: self.case.air,
        }
    }

    fn loads(&self, aero: &dyn Aero, t: f64, s: &State) -> Loads {
        let c = self.condition(t, s);
        aero.loads(&c, &|r| flight(self.air(s, flight(sub(r, c.about)))))
    }

    fn present(&mut self) -> Loads {
        if let Some(l) = self.now {
            return l;
        }
        let (t, s) = (self.time(), self.state);
        self.weather.reach(s[13]);
        let mut l = self.loads(&*self.case.aero, t, &s);
        let mut source = std::mem::replace(&mut self.source, Source::Direct);
        if let Source::Wake(w) = &mut source {
            let c = self.condition(t, &s);
            let q = attitude(&s);
            let to_earth = |v: V3| flight(turn(q, flight(v)));
            let pose = Pose {
                place: flight(three(&s, 0)),
                turn: transpose(&[to_earth([1.0, 0.0, 0.0]), to_earth([0.0, 1.0, 0.0]), to_earth([0.0, 0.0, 1.0])]),
                velocity: flight(three(&s, 3)),
                omega: c.omega,
                controls: c.controls.clone(),
            };
            let still = self.count == 0;
            if still {
                w.vortices.settle(&pose, self.step);
            }
            let wake = w.vortices.step(&pose, self.step, &|r| flight(self.air(&s, flight(sub(r, c.about)))));
            let rest = self.loads(&*w.inviscid, t, &s);
            let pressure = c.speed * c.speed;
            if still {
                w.bias = [sub(rest.force, wake.force), sub(rest.moment, wake.moment)].map(|v| scale(v, 1.0 / pressure));
            }
            l.force = add(add(wake.force, sub(l.force, rest.force)), scale(w.bias[0], pressure));
            l.moment = add(add(wake.moment, sub(l.moment, rest.moment)), scale(w.bias[1], pressure));
        }
        self.source = source;
        self.now = Some(l);
        l
    }

    fn rate(&self, t: f64, s: &State, anchor: Option<(&Table, Loads)>) -> State {
        let q = attitude(s);
        let (v, w) = (three(s, 3), three(s, 10));
        let body = &self.case.body;
        let l = match anchor {
            None => self.loads(&*self.case.aero, t, s),
            Some((table, rest)) => {
                let l = self.loads(table, t, s);
                Loads { force: add(l.force, rest.force), moment: add(l.moment, rest.moment), ..l }
            }
        };
        let pull = turn_back(q, [0.0, 0.0, G]);
        let a = sub(add(scale(flight(l.force), 1.0 / body.mass), pull), cross(w, v));
        let spinning = times(&self.inverse, sub(flight(l.moment), cross(w, times(&body.inertia, w))));
        let bare = [a[0], a[1], a[2], spinning[0], spinning[1], spinning[2]];
        let moved = self.hindered.map(|row| row.iter().zip(&bare).map(|(m, v)| m * v).sum::<f64>());
        let (ground, turned) = (turn(q, v), spin(q, w));
        let mut out = [0.0; 14];
        out[..3].copy_from_slice(&ground);
        out[3..6].copy_from_slice(&moved[..3]);
        out[6..10].copy_from_slice(&turned);
        out[10..13].copy_from_slice(&moved[3..]);
        out[13] = norm(v);
        out
    }

    pub fn advance(&mut self) -> Result<(), Error> {
        let now = if matches!(self.source, Source::Direct) { Loads { force: [0.0; 3], moment: [0.0; 3], stalled: 0.0 } } else { self.present() };
        self.weather.reach(self.state[13] + 10.0 + norm(three(&self.state, 3)) * self.step);
        let t = self.time();
        let table = match &self.source {
            Source::Direct => None,
            Source::Once(table) => Some(&**table),
            Source::Wake(w) => Some(&w.table),
        };
        let anchor = table.map(|table| {
            let l = self.loads(table, t, &self.state);
            (table, Loads { force: sub(now.force, l.force), moment: sub(now.moment, l.moment), ..now })
        });
        let mut next = rk4(t, &self.state, self.step, |t, s| self.rate(t, s, anchor));
        let length = attitude(&next).iter().map(|v| v * v).sum::<f64>().sqrt();
        next[6..10].iter_mut().for_each(|v| *v /= length);
        if next.iter().any(|v| !v.is_finite()) {
            return Err(Error::Diverged { t });
        }
        self.state = next;
        self.count += 1;
        self.now = None;
        Ok(())
    }

    pub fn frame(&mut self) -> Frame {
        let l = self.present();
        let (s, t) = (&self.state, self.time());
        let q = attitude(s);
        let force = flight(l.force);
        let v = sub(three(s, 3), self.air(s, [0.0; 3]));
        let speed = norm(v).max(1e-9);
        let alpha = v[2].atan2(v[0]);
        let f = scale(times(&stability(alpha), force), 1.0 / (0.5 * self.case.air.density * speed * speed * self.case.reference.area));
        Frame {
            t,
            position: flight(three(s, 0)),
            attitude: [-q[1], q[2], -q[3], q[0]],
            velocity: flight(turn(q, three(s, 3))),
            rates: three(s, 10).map(f64::to_degrees),
            alpha: alpha.to_degrees(),
            beta: (v[1] / speed).asin().to_degrees(),
            controls: self.controls(t).into_iter().map(f64::to_degrees).collect(),
            load: -force[2] / self.case.weight(),
            lift: -f[2],
            drag: -f[0],
            stalled: l.stalled,
        }
    }
}

impl Flight {
    pub fn vortices(&self) -> Option<&Unsteady> {
        match &self.source {
            Source::Wake(w) => Some(&w.vortices),
            _ => None,
        }
    }
}
