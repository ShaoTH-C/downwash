use model::Foil;
use serde::Serialize;
use std::sync::OnceLock;

mod edit;
mod fit;
pub mod naca;
mod outline;
mod panels;
mod read;
mod write;

pub use fit::{Fit, fit};
use outline::{MeanLine, Outline};
pub use read::{Read, read};
pub use write::{Layout, write};

/// Chord 1, nose at the origin, trailing edge at x = 1, from the upper trailing edge around the nose to the lower one.
#[derive(Clone, Debug)]
pub struct Shape {
    pub points: Vec<[f64; 2]>,
    outline: OnceLock<Outline>,
    mean: OnceLock<MeanLine>,
    guess: Option<Box<MeanLine>>,
}

impl PartialEq for Shape {
    fn eq(&self, other: &Shape) -> bool {
        self.points == other.points
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "code", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Error {
    UnknownFoil { id: String },
    Cycle { id: String },
    UnknownNaca { naca: String },
    NoThickness,
    Empty,
    BadLine { line: usize, text: String },
    TooFewPoints { count: usize },
    NotASection,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measures {
    pub thickness: [f64; 2],
    pub camber: [f64; 2],
    pub nose_radius: f64,
    pub gap: f64,
    /// between the two surfaces at the trailing edge, radians
    pub trailing_angle: f64,
    pub area: f64,
}

pub fn build(foil: &Foil, all: &[Foil]) -> Result<Shape, Error> {
    edit::build(foil, all, &mut Vec::new())
}

impl Shape {
    pub fn new(mut points: Vec<[f64; 2]>) -> Shape {
        points.dedup_by(|b, a| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-9);
        assert!(points.len() >= 5);
        Shape { points, outline: OnceLock::new(), mean: OnceLock::new(), guess: None }
    }

    pub fn from_controls(f: &Fit) -> Shape {
        Shape::new(fit::points(&f.upper, &f.lower))
    }

    pub fn distance(&self, other: &Shape) -> f64 {
        self.points.iter().map(|&p| other.outline().distance(p)).fold(0.0, f64::max)
    }

    fn outline(&self) -> &Outline {
        self.outline.get_or_init(|| Outline::new(&self.points))
    }

    fn mean(&self) -> &MeanLine {
        self.mean.get_or_init(|| MeanLine::new(self.outline(), self.guess.as_deref()))
    }

    pub fn key(&self) -> u64 {
        // FNV-1a
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        for v in self.points.iter().flatten() {
            for b in ((v * 1e9).round() as i64).to_le_bytes() {
                h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
            }
        }
        h
    }

    pub fn upper(&self, x: f64) -> f64 {
        self.outline().upper(x)[1]
    }

    pub fn lower(&self, x: f64) -> f64 {
        self.outline().lower(x)[1]
    }

    /// Mean line of the NACA kind: the thickness stands at right angles to it.
    pub fn camber(&self, x: f64) -> f64 {
        self.mean().camber.at(x)[0]
    }

    pub fn camber_slope(&self, x: f64) -> f64 {
        self.mean().camber.at(x)[1]
    }

    pub fn thickness(&self, x: f64) -> f64 {
        2.0 * self.mean().half.at(x)[0].max(0.0)
    }

    pub fn mean_line(&self) -> Vec<[f64; 2]> {
        let c = &self.mean().camber;
        c.t.iter().zip(&c.y).map(|(&x, &y)| [x, y]).collect()
    }

    pub fn measures(&self) -> Measures {
        let o = self.outline();
        let level = self.levelled();
        let m = level.as_ref().unwrap_or(self).mean();
        let [half, at] = m.half_max();
        let c = m.camber_max();
        Measures {
            thickness: [2.0 * half, at],
            camber: if c[0].abs() < 1e-5 { [0.0; 2] } else { c },
            nose_radius: 1.0 / o.curve.curvature(o.nose).abs(),
            gap: o.gap(),
            trailing_angle: o.trailing_angle(),
            area: o.area(),
        }
    }

    fn levelled(&self) -> Option<Shape> {
        let (a, b) = (self.points[0], self.points[self.points.len() - 1]);
        let tail = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        let nose = if self.points.iter().any(|p| p[0].hypot(p[1]) < 1e-3) { [0.0; 2] } else { self.outline().curve.point(self.outline().nose) };
        let off = (tail[0] - 1.0).abs() + tail[1].abs() + nose[0].abs() + nose[1].abs();
        // published ordinates have their ends a little off the axis
        (off > 5e-3).then(|| {
            let mut p = self.points.clone();
            read::onto_axis(&mut p, nose, tail);
            Shape::new(p)
        })
    }

    pub fn panels(&self, n: usize) -> Vec<[f64; 2]> {
        panels::panels(self.outline(), n)
    }

    /// Hinge at chord fraction `x`, `y` between the surfaces (0 lower, 1 upper), `angle` in radians, trailing edge down positive.
    pub fn flapped(&self, x: f64, y: f64, angle: f64) -> Shape {
        edit::flap(self, x, y, angle, false)
    }

    pub fn drooped(&self, x: f64, y: f64, angle: f64) -> Shape {
        edit::flap(self, x, y, angle, true)
    }
}
