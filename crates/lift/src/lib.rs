//! Everything here is in geometry axes: x aft, y to the right tip, z up, origin of the document, metres, radians.
//! Flight dynamics axes are these turned half a turn about y, see `flight`.

use model::{Air, ControlRole};
use serde::Serialize;

mod geometry;
pub mod kernel;
mod cut;
mod hull;
mod lattice;
mod mesh;
mod panels;
mod study;
pub mod vector;

pub use geometry::{Flap, Geometry, Profile, Rib, Sheet, geometry};
pub use lattice::Lattice;
pub use mesh::sections;
pub use panels::{Panels, Skin};
pub use study::{Case, Need, Note, Point};

pub type V3 = [f64; 3];

/// Geometry axes to flight axes (x forward, y right, z down) and back. Works for forces, moments and rates alike.
pub fn flight(v: V3) -> V3 {
    [-v[0], v[1], -v[2]]
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum Error {
    NoWing,
    BadSurface { id: String },
    #[serde(untagged)]
    Foil(foil::Error),
}

impl From<foil::Error> for Error {
    fn from(e: foil::Error) -> Error {
        Error::Foil(e)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Reference {
    /// projected area and span of the main wing, both sides
    pub area: f64,
    pub span: f64,
    pub mac: f64,
    /// quarter chord of the mean aerodynamic chord, on the centre line
    pub at: V3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PartKind {
    Surface,
    Body,
    Control,
}

/// A closed triangle mesh, counter-clockwise seen from outside. A control is cut out of its surface and is a part of its own.
pub struct Part {
    pub id: String,
    pub kind: PartKind,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
    /// The control turns right-handed about `hinge[0] -> hinge[1]` by the sum of `moves`: factor times the angle of that control.
    pub hinge: Option<[V3; 2]>,
    pub moves: Vec<(String, f64)>,
}

pub struct Solid {
    pub id: String,
    pub volume: f64,
    pub area: f64,
    pub centre: V3,
    /// second moments about the centre for a mass of one: xx yy zz xy xz yz
    pub inertia: [f64; 6],
}

pub struct ControlInfo {
    pub id: String,
    pub role: ControlRole,
    pub limits: [f64; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub alpha: f64,
    pub beta: f64,
    pub speed: f64,
    pub omega: V3,
    /// one angle per entry of `Lattice::controls`, replacing the one in the document
    pub controls: Vec<f64>,
    /// moments are taken about this point, and `omega` turns about it
    pub about: V3,
    pub air: Air,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loads {
    /// newtons
    pub force: V3,
    /// newton metres about `Condition::about`
    pub moment: V3,
    pub stalled: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Coefficients {
    #[serde(rename = "CL")]
    pub lift: f64,
    #[serde(rename = "CD")]
    pub drag: f64,
    #[serde(rename = "CDi")]
    pub induced: f64,
    #[serde(rename = "CDnear")]
    pub near: f64,
    #[serde(rename = "CDv")]
    pub viscous: f64,
    #[serde(rename = "CY")]
    pub side: f64,
    #[serde(rename = "Cl")]
    pub roll: f64,
    #[serde(rename = "Cm")]
    pub pitch: f64,
    #[serde(rename = "Cn")]
    pub yaw: f64,
    pub e: f64,
}

/// One value per strip, from the left tip to the right tip, surface after surface.
#[derive(Clone, Debug, Default)]
pub struct Strips {
    pub surface: Vec<u8>,
    pub y: Vec<f32>,
    pub at: Vec<f32>,
    pub chord: Vec<f32>,
    pub width: Vec<f32>,
    pub cl: Vec<f32>,
    pub cd: Vec<f32>,
    pub cm: Vec<f32>,
    pub alpha_i: Vec<f32>,
    pub reynolds: Vec<f32>,
    /// effective angle of the section, radians like `alpha_i`
    pub alpha: Vec<f32>,
    pub stalled: Vec<u8>,
    pub foils: Vec<[u64; 2]>,
}

pub struct Solution {
    pub loads: Loads,
    pub coefficients: Coefficients,
    pub strips: Strips,
    pub corners: Vec<f32>,
    pub dcp: Vec<f32>,
    pub settled: bool,
}

impl Condition {
    pub fn new(lattice: &Lattice, alpha: f64, speed: f64) -> Condition {
        Condition {
            alpha,
            beta: 0.0,
            speed,
            omega: [0.0; 3],
            controls: lattice.settings().to_vec(),
            about: lattice.reference().at,
            air: Air::default(),
        }
    }

    pub fn stream(&self) -> V3 {
        let (sa, ca) = self.alpha.sin_cos();
        let (sb, cb) = self.beta.sin_cos();
        [self.speed * ca * cb, -self.speed * sb, self.speed * sa * cb]
    }
}
