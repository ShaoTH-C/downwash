//! The project document. `app/src/model/types.ts` has the same types, `fixtures/` keeps the two in step.

use serde::{Deserialize, Serialize};

pub type Id = String;
pub type Vec3 = [f64; 3];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub foils: Vec<Foil>,
    pub aircraft: Vec<Aircraft>,
    #[serde(default)]
    pub studies: Vec<Study>,
}

/// Chord 1, nose at (0, 0), trailing edge at x = 1. Points run from the upper trailing edge around the nose to the lower one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Foil {
    pub id: Id,
    pub name: String,
    pub base: FoilBase,
    #[serde(default)]
    pub edits: Vec<FoilEdit>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FoilBase {
    Naca {
        code: String,
    },
    Points {
        points: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
    /// cubic B-spline control points, nose to trailing edge
    Spline {
        upper: Vec<[f64; 2]>,
        lower: Vec<[f64; 2]>,
    },
    Blend {
        a: Id,
        b: Id,
        t: f64,
    },
}

/// Applied in order on top of the base. Lengths are fractions of the chord, angles degrees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FoilEdit {
    Thickness {
        max: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<f64>,
    },
    Camber {
        max: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<f64>,
    },
    NoseRadius {
        factor: f64,
        blend: f64,
    },
    TrailingGap {
        gap: f64,
        blend: f64,
    },
    /// y: 0 on the lower surface, 1 on the upper; positive angle moves the flap down
    Flap {
        x: f64,
        y: f64,
        angle: f64,
    },
    NoseFlap {
        x: f64,
        y: f64,
        angle: f64,
    },
    Smooth {
        amount: f64,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Aircraft {
    pub id: Id,
    pub name: String,
    pub surfaces: Vec<Surface>,
    #[serde(default)]
    pub bodies: Vec<Body>,
    #[serde(default)]
    pub masses: Vec<Mass>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<Measured>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Measured {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cg: Option<Vec3>,
    /// Ixx, Iyy, Izz, Ixz about the centre of gravity, body axes, kg m2
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inertia: Option<[f64; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SurfaceRole {
    Wing,
    Tail,
    Fin,
}

/// A lifting surface from its root outwards. A fin is one with a dihedral of 90 degrees and no mirror image.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Surface {
    pub id: Id,
    pub name: String,
    pub role: SurfaceRole,
    pub position: Vec3,
    /// degrees, nose up, about the root leading edge
    pub incidence: f64,
    pub mirrored: bool,
    pub stations: Vec<Station>,
    #[serde(default)]
    pub controls: Vec<Control>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<Mesh>,
    #[serde(default)]
    pub mass: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Station {
    /// along the surface, so it does not shrink with dihedral
    pub y: f64,
    pub chord: f64,
    pub offset: f64,
    /// of the panel that starts here, degrees
    pub dihedral: f64,
    /// degrees, nose up, about the quarter chord
    pub twist: f64,
    pub foil: Id,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mesh {
    pub chordwise: u32,
    pub spanwise: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ControlRole {
    Flap,
    Aileron,
    Elevator,
    Rudder,
}

/// An elevon is two of these on the same part of the span, one elevator and one aileron. Their angles add up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub id: Id,
    pub role: ControlRole,
    pub from: f64,
    pub to: f64,
    pub hinge: f64,
    /// degrees
    pub deflection: f64,
    pub limits: [f64; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Body {
    pub id: Id,
    pub name: String,
    pub position: Vec3,
    pub sections: Vec<BodySection>,
    #[serde(default)]
    pub mass: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BodySection {
    pub x: f64,
    pub z: f64,
    pub width: f64,
    pub height: f64,
    /// superellipse exponent: 2 is an ellipse, large values are a box
    pub square: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mass {
    pub id: Id,
    pub name: String,
    pub mass: f64,
    pub position: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Air {
    /// kg/m3
    pub density: f64,
    /// kinematic, m2/s
    pub viscosity: f64,
}

impl Default for Air {
    fn default() -> Self {
        Air { density: 1.225, viscosity: 1.4607e-5 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Study {
    Section { id: Id, name: String, foil: Id, reynolds: Vec<f64>, mach: f64, ncrit: f64, trip: [f64; 2], alpha: Range },
    Polar { id: Id, name: String, aircraft: Id, mode: PolarMode, speed: f64, alpha: Range, beta: f64, method: Method, viscous: bool, ncrit: f64, air: Air },
    Modes { id: Id, name: String, aircraft: Id, speed: f64, air: Air },
    Flight { id: Id, name: String, aircraft: Id, speed: f64, duration: f64, model: FlightModel, inputs: Vec<Input>, wind: Vec<Wind>, air: Air },
    Motion { id: Id, name: String, aircraft: Id, speed: f64, alpha: f64, pitch: Option<Wave>, plunge: Option<Wave>, wind: Vec<Wind>, duration: f64, air: Air },
    Tunnel { id: Id, name: String, subject: Subject, speed: f64, alpha: f64, beta: f64, quality: u32, half: bool, pitch: Option<Wave>, wind: Vec<Wind>, air: Air },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Range {
    pub from: f64,
    pub to: f64,
    pub step: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PolarMode {
    Speed,
    Level,
    Trim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Lattice,
    Panels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FlightModel {
    Linear,
    Lattice,
    Wake,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    pub control: ControlRole,
    pub shape: InputShape,
    pub at: f64,
    pub duration: f64,
    /// degrees
    pub size: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InputShape {
    Step,
    Pulse,
    Doublet,
    Sine,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Wind {
    /// one minus cosine, `length` metres long, met `at` metres ahead of the start
    Gust { direction: Direction, size: f64, length: f64, at: f64 },
    /// Dryden spectrum, `size` is the root mean square
    Turbulence { size: f64, scale: f64, seed: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Up,
    Side,
    Head,
}

/// amplitude in degrees or metres, frequency in Hz
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wave {
    pub amplitude: f64,
    pub frequency: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Subject {
    Aircraft { id: Id },
    Section { id: Id, chord: f64 },
}
