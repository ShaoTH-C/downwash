use crate::vector::*;
use crate::{Condition, Error, Geometry, Lattice, Loads, Panels, Skin, Solution, V3, geometry};
use model::{Air, Aircraft, ControlRole, Foil, Method, PolarMode, Range};
use serde::Serialize;
use viscous::PolarSet;

/// m/s2
const GRAVITY: f64 = 9.80665;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Note {
    NoLift,
    NoMass,
    NoElevator,
    ElevatorLimit,
    NotConverged,
}

pub struct Point {
    pub condition: Condition,
    pub solution: Solution,
    pub skin: Option<Skin>,
    pub note: Option<Note>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Need {
    pub foil: String,
    pub reynolds: f64,
    /// degrees
    pub alpha: Range,
}

pub struct Case {
    pub geometry: Geometry,
    pub lattice: Lattice,
    pub panels: Option<Panels>,
    pub mass: f64,
    /// centre of gravity, the quarter chord of the mean chord while nothing weighs anything
    pub cg: V3,
}

impl Case {
    pub fn new(aircraft: &Aircraft, foils: &[Foil]) -> Result<Case, Error> {
        Case::with(aircraft, foils, Method::Lattice)
    }

    pub fn with(aircraft: &Aircraft, foils: &[Foil], method: Method) -> Result<Case, Error> {
        let geometry = geometry(aircraft, foils)?;
        let panels = (method == Method::Panels).then(|| Panels::new(&geometry));
        let lattice = Lattice::new(&geometry);
        let structure = aircraft.surfaces.iter().map(|s| s.mass).chain(aircraft.bodies.iter().map(|b| b.mass));
        let solids = geometry.solids();
        let items: Vec<(f64, V3)> =
            structure.zip(&solids).map(|(m, s)| (m, s.centre)).chain(aircraft.masses.iter().map(|m| (m.mass, m.position))).collect();
        let mass: f64 = items.iter().map(|i| i.0).sum();
        let measured = aircraft.measured.clone().unwrap_or_default();
        let at = if mass > 0.0 { items.iter().fold([0.0; 3], |s, i| mad(s, i.1, i.0 / mass)) } else { geometry.reference.at };
        Ok(Case { lattice, panels, mass: measured.mass.unwrap_or(mass), cg: measured.cg.unwrap_or(at), geometry })
    }

    pub fn polars(&self, ncrit: f64) -> PolarSet {
        let mut set = PolarSet::new(ncrit);
        for rib in self.geometry.sheets.iter().flat_map(|s| &s.ribs) {
            set.register(&rib.profile.shape);
        }
        set
    }

    pub fn condition(&self, alpha: f64, beta: f64, speed: f64, air: Air) -> Condition {
        Condition { beta, air, about: self.cg, ..Condition::new(&self.lattice, alpha, speed) }
    }

    /// `alpha` and `beta` in radians. `speed` is where the search starts when the mode finds its own.
    pub fn point(&self, mode: PolarMode, alpha: f64, beta: f64, speed: f64, air: Air, polars: Option<&PolarSet>) -> Point {
        let mut c = self.condition(alpha, beta, speed, air);
        let mut note = None;
        if mode != PolarMode::Speed && self.mass <= 0.0 {
            note = Some(Note::NoMass);
        }
        if note.is_none() && mode == PolarMode::Trim {
            note = self.trim(&mut c, polars);
        }
        if note.is_none() && mode != PolarMode::Speed {
            note = self.level(&mut c, polars);
            if note.is_none() && mode == PolarMode::Trim {
                note = self.trim(&mut c, polars).or_else(|| self.level(&mut c, polars));
            }
        }
        let (solution, skin) = match &self.panels {
            Some(p) => {
                let (solution, skin) = p.solve(&c, polars);
                (solution, Some(skin))
            }
            None => (self.lattice.solve(&c, polars), None),
        };
        if note.is_none() && !solution.settled {
            note = Some(Note::NotConverged);
        }
        Point { condition: c, solution, skin, note }
    }

    fn loads(&self, c: &Condition, polars: Option<&PolarSet>) -> Loads {
        match &self.panels {
            Some(p) => p.solve(c, polars).0.loads,
            None => self.lattice.loads(c, polars),
        }
    }

    fn lift(&self, c: &Condition, polars: Option<&PolarSet>) -> f64 {
        let (sin, cos) = c.alpha.sin_cos();
        dot(self.loads(c, polars).force, [-sin, 0.0, cos])
    }

    fn level(&self, c: &mut Condition, polars: Option<&PolarSet>) -> Option<Note> {
        let weight = self.mass * GRAVITY;
        for _ in 0..if polars.is_some() { 12 } else { 1 } {
            let lift = self.lift(c, polars);
            // slower than a tenth of a percent of the lift at this speed is no flight
            if lift <= 1e-6 * weight {
                return Some(Note::NoLift);
            }
            let next = c.speed * (weight / lift).sqrt();
            let done = (next / c.speed - 1.0).abs() < 1e-5;
            c.speed = next;
            if done {
                break;
            }
        }
        None
    }

    fn trim(&self, c: &mut Condition, polars: Option<&PolarSet>) -> Option<Note> {
        let info = self.lattice.controls();
        let which: Vec<usize> = (0..info.len()).filter(|&i| info[i].role == ControlRole::Elevator).collect();
        let Some(&first) = which.first() else { return Some(Note::NoElevator) };
        let limits = info[first].limits;
        let moment = |angle: f64, c: &mut Condition| {
            which.iter().for_each(|&i| c.controls[i] = angle);
            self.loads(c, polars).moment[1]
        };
        let scale = 0.5 * c.air.density * c.speed * c.speed * self.geometry.reference.area * self.geometry.reference.mac;
        let mut a = c.controls[first];
        let mut ma = moment(a, c);
        let mut b = a + 0.02;
        for _ in 0..20 {
            let mb = moment(b, c);
            if mb.abs() < 1e-7 * scale || (mb - ma).abs() < 1e-12 * scale {
                break;
            }
            let next = (b - mb * (b - a) / (mb - ma)).clamp(limits[0], limits[1]);
            (a, ma) = (b, mb);
            if next == b {
                break;
            }
            b = next;
        }
        (moment(b, c).abs() > 1e-4 * scale).then_some(Note::ElevatorLimit)
    }

    /// Reynolds numbers on a fixed ladder, so that two studies ask for the same polars.
    pub fn needs(&self, mode: PolarMode, alpha: Range, beta: f64, speed: f64, air: Air, ncrit: f64) -> Vec<Need> {
        let set = self.polars(ncrit);
        let mut seen: Vec<(u64, String, [f64; 4])> = Vec::new();
        for rib in self.geometry.sheets.iter().flat_map(|s| &s.ribs) {
            if !seen.iter().any(|s| s.0 == rib.profile.key) {
                seen.push((rib.profile.key, rib.foil.clone(), [f64::MAX, f64::MIN, f64::MAX, f64::MIN]));
            }
        }
        for k in 0..=6 {
            let a = alpha.from + (alpha.to - alpha.from) * k as f64 / 6.0;
            let p = self.point(mode, a.to_radians(), beta, speed, air, Some(&set));
            if matches!(p.note, Some(Note::NoLift | Note::NoMass | Note::NoElevator)) {
                continue;
            }
            let s = &p.solution.strips;
            for ((keys, &re), &angle) in s.foils.iter().zip(&s.reynolds).zip(&s.alpha) {
                for (_, _, r) in seen.iter_mut().filter(|n| keys.contains(&n.0)) {
                    let (re, angle) = (re as f64, (angle as f64).to_degrees());
                    *r = [r[0].min(re), r[1].max(re), r[2].min(angle), r[3].max(angle)];
                }
            }
        }
        let mut out = Vec::new();
        for (_, foil, [low, high, from, to]) in seen {
            if low > high {
                continue;
            }
            let rung = |re: f64| (re / 1e5).ln() / LADDER.ln();
            let alpha = Range { from: (from - 1.0).floor().max(-15.0), to: (to + 1.0).ceil().clamp(-14.0, 20.0), step: 0.5 };
            for k in rung(low).floor() as i32..=rung(high).ceil() as i32 {
                let re = 1e5 * LADDER.powi(k);
                let digit = 10f64.powf(re.log10().floor() - 1.0);
                out.push(Need { foil: foil.clone(), reynolds: (re / digit).round() * digit, alpha });
            }
        }
        out
    }
}

const LADDER: f64 = 1.5;
