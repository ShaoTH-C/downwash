use lift::{Geometry, V3, geometry};
use model::{Air, Aircraft, Foil, FoilBase, Mesh, Station, Surface, SurfaceRole};
use motion::vec::*;
use motion::{Options, Pose, Unsteady};
use std::f64::consts::PI;

pub const U: f64 = 10.0;
pub const AIR: Air = Air { density: 1.0, viscosity: 1.5e-5 };

/// Flat rectangular wing, chord 1.
pub fn wing(aspect: f64, chordwise: u32, spanwise: u32) -> Geometry {
    let foil = Foil { id: "f".into(), name: String::new(), base: FoilBase::Naca { code: "0012".into() }, edits: vec![] };
    let station = |y: f64| Station { y, chord: 1.0, offset: 0.0, dihedral: 0.0, twist: 0.0, foil: "f".into() };
    let surface = Surface {
        id: "w".into(),
        name: String::new(),
        role: SurfaceRole::Wing,
        position: [0.0; 3],
        incidence: 0.0,
        mirrored: true,
        stations: vec![station(0.0), station(aspect / 2.0)],
        controls: vec![],
        mesh: Some(Mesh { chordwise, spanwise }),
        mass: 0.0,
    };
    geometry(&Aircraft { surfaces: vec![surface], ..Default::default() }, &[foil]).unwrap()
}

pub fn pose(t: f64, angle: f64, rate: f64, height: f64, climb: f64) -> Pose {
    let (s, c) = angle.sin_cos();
    let turn = [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]];
    Pose {
        place: [-U * t, 0.0, height],
        turn,
        velocity: times(&transpose(&turn), [-U, 0.0, climb]),
        omega: [0.0, rate, 0.0],
        controls: vec![],
    }
}

/// Lift coefficient over time. `path` gives angle, its rate, height, climb.
#[allow(clippy::too_many_arguments)]
pub fn run(g: &Geometry, o: Options, about: V3, start: bool, dt: f64, steps: usize, path: impl Fn(f64) -> [f64; 4], wind: impl Fn(V3) -> V3) -> Vec<f64> {
    let mut u = Unsteady::new(g, about, AIR, o);
    let at = |i: usize| {
        let t = i as f64 * dt;
        let [a, r, h, v] = path(t);
        pose(t, a, r, h, v)
    };
    if start {
        u.settle(&at(0), dt);
    }
    (0..steps)
        .map(|i| {
            let p = at(i);
            let l = u.step(&p, dt, &|r| times(&transpose(&p.turn), wind(add(p.place, times(&p.turn, sub(r, about))))));
            times(&p.turn, l.force)[2] / (0.5 * U * U * g.reference.area)
        })
        .collect()
}

pub fn still(_: V3) -> V3 {
    [0.0; 3]
}

pub const FROZEN: Options = Options { chordwise: 8, spanwise: 8, rows: 200, free: false };

fn bessel(x: f64) -> [f64; 4] {
    // power series, good up to x = 3
    let (mut j0, mut j1, mut y0, mut y1) = (0.0, 0.0, 0.0, 0.0);
    let (mut a, mut b) = (1.0, x / 2.0);
    let mut h = 0.0;
    for k in 0..30 {
        let n = k as f64;
        j0 += a;
        j1 += b;
        y0 -= a * h;
        y1 -= b * (h + h + 1.0 / (n + 1.0)) / 2.0;
        h += 1.0 / (n + 1.0);
        a *= -x * x / 4.0 / ((n + 1.0) * (n + 1.0));
        b *= -x * x / 4.0 / ((n + 1.0) * (n + 2.0));
    }
    let l = (x / 2.0).ln() + std::f64::consts::EULER_GAMMA;
    [j0, j1, 2.0 / PI * (l * j0 + y0), 2.0 / PI * (l * j1 + y1) - 2.0 / (PI * x)]
}

fn mul(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

pub fn theodorsen(k: f64) -> [f64; 2] {
    let [j0, j1, y0, y1] = bessel(k);
    let (p, q) = (j1 + y0, y1 - j0);
    let d = p * p + q * q;
    [(j1 * p + y1 * q) / d, -(y1 * y0 + j1 * j0) / d]
}

/// Lift slope of the settled flow, per radian.
pub fn slope(g: &Geometry) -> f64 {
    run(g, FROZEN, [0.0; 3], true, 0.01, 1, |_| [0.01, 0.0, 0.0, 0.0], still)[0] / 0.01
}

/// Lift over its final value, at the given numbers of chords after a sudden start.
pub fn start(aspect: f64, m: u32, n: u32, chords: &[f64]) -> Vec<f64> {
    let g = wing(aspect, m, n);
    let a = 0.05;
    let steps = (chords.last().unwrap() * m as f64) as usize + 1;
    let cl = run(&g, Options { rows: steps, ..FROZEN }, [0.0; 3], false, 1.0 / m as f64 / U, steps, |_| [a, 0.0, 0.0, 0.0], still);
    let end = run(&g, FROZEN, [0.0; 3], true, 0.01, 1, |_| [a, 0.0, 0.0, 0.0], still)[0];
    chords.iter().map(|c| cl[(c * m as f64) as usize] / end).collect()
}

/// The same after the nose meets a sharp-edged gust.
pub fn gust(aspect: f64, m: u32, n: u32, chords: &[f64]) -> Vec<f64> {
    let g = wing(aspect, m, n);
    let steps = (chords.last().unwrap() * m as f64) as usize + 1;
    // the edge passes one control point per step
    let edge = -0.01 / m as f64;
    let up = move |p: V3| [0.0, 0.0, if p[0] < edge { 0.01 * U } else { 0.0 }];
    let cl = run(&g, Options { rows: steps, ..FROZEN }, [0.0; 3], true, 1.0 / m as f64 / U, steps, |_| [0.0; 4], up);
    let end = 0.01 * slope(&g);
    chords.iter().map(|c| cl[(c * m as f64) as usize] / end).collect()
}

/// Complex lift coefficient per radian, or per chord of plunge, at the reduced frequency `k` about the quarter chord.
pub fn swing(g: &Geometry, m: u32, k: f64, pitching: bool) -> [f64; 2] {
    let w = 2.0 * k * U;
    let per = ((2.0 * PI / w) * (m as f64 * U)).max(40.0).round() as usize;
    let dt = 2.0 * PI / w / per as f64;
    let size = 0.01;
    let path = |t: f64| {
        let (s, c) = (w * t).sin_cos();
        if pitching { [size * s, size * w * c, 0.0, 0.0] } else { [0.0, 0.0, size * s, size * w * c] }
    };
    let steps = per * 5 / 2;
    let o = Options { rows: (30 * m as usize).max(per), ..FROZEN };
    let cl = run(g, o, [0.25, 0.0, 0.0], true, dt, steps, path, still);
    let mut sum = [0.0; 2];
    for (i, v) in cl.iter().enumerate().skip(steps - per) {
        let (s, c) = (w * i as f64 * dt).sin_cos();
        sum[0] += v * s * 2.0 / per as f64 / size;
        sum[1] += v * c * 2.0 / per as f64 / size;
    }
    sum
}

/// Theodorsen, NACA TR 496 (1935), for `swing`.
pub fn theory(k: f64, pitching: bool) -> [f64; 2] {
    let ck = theodorsen(k);
    // half chord 1/2, axis half of that ahead of the middle, w / U = 2 k
    if pitching {
        let q = mul(ck, [1.0, k]);
        [-PI * k * k / 2.0 + 2.0 * PI * q[0], PI * k + 2.0 * PI * q[1]]
    } else {
        let q = mul(ck, [0.0, -2.0 * k]);
        [2.0 * PI * k * k + 2.0 * PI * q[0], 2.0 * PI * q[1]]
    }
}

/// Amplitude ratio and phase in degrees.
pub fn against(got: [f64; 2], want: [f64; 2]) -> [f64; 2] {
    let r = got[0].hypot(got[1]) / want[0].hypot(want[1]);
    [r, (got[1].atan2(got[0]) - want[1].atan2(want[0])).to_degrees()]
}

/// R. T. Jones, NACA TR 681 (1940): elliptic wings of aspect ratio 6 and 3.
pub fn jones(s: f64) -> [f64; 2] {
    [1.0 - 0.361 * (-0.381 * s).exp(), 1.0 - 0.283 * (-0.54 * s).exp()]
}

/// chords travelled, Wagner's function, Kuessner's function: bench/motion_reference.py
pub const STEPS: [[f64; 3]; 7] = [
    [0.25, 0.5557, 0.3058],
    [0.5, 0.6006, 0.4167],
    [1.0, 0.6693, 0.5508],
    [2.0, 0.7580, 0.6945],
    [3.0, 0.8126, 0.7731],
    [4.0, 0.8491, 0.8226],
    [8.0, 0.9201, 0.9118],
];
