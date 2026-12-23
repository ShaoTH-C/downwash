use crate::{Case, Error, Point};
use lift::V3;
use model::ControlRole::Elevator;

#[derive(Clone, Debug, PartialEq)]
pub struct Trim {
    pub point: Point,
    /// flight path angle, negative going down
    pub path: f64,
    /// added to the elevator of the document, None without an elevator
    pub elevator: Option<f64>,
    pub force: V3,
    pub moment: V3,
}

const TOL: f64 = 1e-9;

impl Case {
    fn glide(&self, speed: f64, alpha: f64, elevator: f64) -> Trim {
        let point = Point { speed, alpha, beta: 0.0, rates: [0.0; 3], controls: self.moved(Elevator, elevator) };
        let [force, moment] = self.loads(&point);
        let pitch = force[0].atan2(-force[2]);
        Trim { path: pitch - alpha, point, elevator: self.has(Elevator).then_some(elevator), force, moment }
    }

    fn miss(&self, t: &Trim) -> [f64; 2] {
        let w = self.weight();
        [t.force[0].hypot(t.force[2]) * -t.force[2].signum() / w - 1.0, t.moment[1] / (w * self.reference.mac)]
    }

    fn carries(&self, speed: f64) -> f64 {
        (-3..=12).map(|i| self.miss(&self.glide(speed, (2.0 * i as f64).to_radians(), 0.0))[0] + 1.0).fold(0.0, f64::max)
    }

    fn too_slow(&self, speed: f64, share: f64) -> Error {
        let mut lowest = speed / share.sqrt();
        for _ in 0..3 {
            lowest /= self.carries(lowest).sqrt();
        }
        Error::NotEnoughLift { share, speed: Some(lowest).filter(|v| v.is_finite()) }
    }

    fn within_limits(&self, t: Trim) -> Result<Trim, Error> {
        for (info, angle) in self.aero.controls().iter().zip(&t.point.controls) {
            if info.role == Elevator && (*angle < info.limits[0] - 1e-9 || *angle > info.limits[1] + 1e-9) {
                let limit = if *angle > info.limits[1] { info.limits[1] } else { info.limits[0] };
                let by = t.elevator.unwrap_or(0.0) + limit - angle;
                let moment = -self.glide(t.point.speed, t.point.alpha, by).moment[1];
                return Err(Error::ElevatorLimit { needed: angle.to_degrees(), limit: limit.to_degrees(), moment });
            }
        }
        Ok(t)
    }
}

fn newton(mut x: [f64; 2], step: [f64; 2], most: [f64; 2], f: impl Fn([f64; 2]) -> [f64; 2]) -> Option<[f64; 2]> {
    let size = |r: [f64; 2]| r[0].hypot(r[1]);
    let mut r = f(x);
    for _ in 0..30 {
        if size(r) < TOL {
            return Some(x);
        }
        let column = |k: usize| {
            let (mut a, mut b) = (x, x);
            a[k] -= step[k];
            b[k] += step[k];
            let (a, b) = (f(a), f(b));
            [(b[0] - a[0]) / (2.0 * step[k]), (b[1] - a[1]) / (2.0 * step[k])]
        };
        let (a, b) = (column(0), column(1));
        let det = a[0] * b[1] - b[0] * a[1];
        if det.abs() < 1e-12 || !det.is_finite() {
            return None;
        }
        let d = [(b[0] * r[1] - b[1] * r[0]) / det, (a[1] * r[0] - a[0] * r[1]) / det];
        let mut cut = (0..2).map(|k| most[k] / d[k].abs()).fold(1.0, f64::min);
        loop {
            let next = [x[0] + cut * d[0], x[1] + cut * d[1]];
            let now = f(next);
            if size(now) < size(r) || cut < 0.02 {
                if size(now) >= size(r) && size(r) < 1e-5 {
                    return Some(x);
                }
                x = next;
                r = now;
                break;
            }
            cut *= 0.5;
        }
    }
    (size(r) < 1e-5).then_some(x)
}

pub fn trim_speed(case: &Case, speed: f64) -> Result<Trim, Error> {
    if case.body.mass <= 0.0 {
        return Err(Error::NoMass);
    }
    if !case.has(Elevator) {
        let f = |x: [f64; 2]| case.miss(&case.glide(speed * x[1].exp(), x[0], 0.0));
        return newton([0.05, 0.0], [0.004, 0.01], [0.05, 0.3], f)
            .map(|x| case.glide(speed * x[1].exp(), x[0], 0.0))
            .filter(|t| t.point.alpha.abs() < 0.5)
            .ok_or(Error::NoTrim);
    }
    let f = |x: [f64; 2]| case.miss(&case.glide(speed, x[0], x[1]));
    let step = [0.004, 0.01];
    let found = newton([0.05, 0.0], step, [0.08, 0.2], f).filter(|x| x[0].abs() < 0.35 && f([x[0] + 0.004, x[1]])[0] > f(*x)[0]);
    if let Some(x) = found {
        return case.within_limits(case.glide(speed, x[0], x[1]));
    }

    let share = case.carries(speed);
    if share < 1.0 {
        return Err(case.too_slow(speed, share));
    }

    let balanced = |alpha: f64| {
        let m = |e: f64| case.miss(&case.glide(speed, alpha, e))[1];
        let (a, b) = (m(-0.1), m(0.1));
        let mut e = -0.1 - a * 0.2 / (b - a);
        for _ in 0..3 {
            let slope = (m(e + 0.01) - m(e - 0.01)) / 0.02;
            e -= m(e) / slope;
        }
        e
    };
    let mut best = f64::NEG_INFINITY;
    let mut last = None;
    for i in 0..=30 {
        let alpha = (-6.0 + i as f64).to_radians();
        let e = balanced(alpha);
        if !e.is_finite() {
            last = None;
            continue;
        }
        let lift = f([alpha, e])[0];
        if let Some((from, start, below)) = last
            && below < 0.0
            && lift >= 0.0
        {
            let t = below / (below - lift);
            let x = newton([from + t * (alpha - from), start + t * (e - start)], step, [0.02, 0.1], f).ok_or(Error::NoTrim)?;
            return case.within_limits(case.glide(speed, x[0], x[1]));
        }
        best = best.max(lift + 1.0);
        last = Some((alpha, e, lift));
    }
    if best > 0.0 && best < 1.0 { Err(case.too_slow(speed, best)) } else { Err(Error::NoTrim) }
}

pub fn trim_at(case: &Case, alpha: f64, guess: f64) -> Result<Trim, Error> {
    if case.body.mass <= 0.0 {
        return Err(Error::NoMass);
    }
    let here = |x: [f64; 2]| case.glide(guess * x[1].exp(), alpha, x[0]);
    if !case.has(Elevator) {
        let mut speed = guess;
        for _ in 0..20 {
            let lift = case.miss(&case.glide(speed, alpha, 0.0))[0] + 1.0;
            if lift <= 0.0 {
                return Err(Error::NotEnoughLift { share: lift, speed: None });
            }
            speed /= lift.sqrt();
        }
        return Ok(case.glide(speed, alpha, 0.0));
    }
    if case.miss(&here([0.0, 0.0]))[0] <= -1.0 {
        return Err(Error::NotEnoughLift { share: case.miss(&here([0.0, 0.0]))[0] + 1.0, speed: None });
    }
    let x = newton([0.0, 0.0], [0.01, 0.01], [0.2, 0.5], |x| case.miss(&here(x))).ok_or(Error::NoTrim)?;
    case.within_limits(here(x))
}
