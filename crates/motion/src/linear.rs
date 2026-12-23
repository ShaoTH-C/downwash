use crate::apparent::hindered;
use crate::vec::*;
use crate::{Case, Error, G, Point, Trim, trim_speed};
use num::eigen::{C, eigen};
use num::ode::rk4;
use serde::Serialize;

/// Dimensionless derivatives at one point. The rows are CL, CD, CY, Cl, Cm, Cn: lift and drag in wind axes, moments in the stability axes of the point.
#[derive(Clone, Debug, PartialEq)]
pub struct Derivatives {
    pub speed: f64,
    pub alpha: f64,
    pub settings: Vec<f64>,
    pub base: [f64; 6],
    /// by relative speed, alpha, beta
    pub motion: [[f64; 3]; 6],
    /// by pb/2V, qc/2V, rb/2V
    pub rates: [[f64; 3]; 6],
    /// per control, per radian
    pub controls: Vec<[f64; 6]>,
    /// CL and Cm by the rate of alpha times c/2V. The steady lattice knows nothing of it.
    pub lag: [f64; 2],
}

#[derive(Clone, Debug)]
pub struct Linear {
    pub derivatives: Derivatives,
    /// state u w q theta
    pub along: [[f64; 4]; 4],
    /// state v p r phi
    pub across: [[f64; 4]; 4],
    pub along_input: Vec<[f64; 4]>,
    pub across_input: Vec<[f64; 4]>,
    pub path: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Name {
    ShortPeriod,
    Phugoid,
    Roll,
    DutchRoll,
    Spiral,
    Other,
}

#[derive(Clone, Debug)]
pub struct Mode {
    pub name: Name,
    pub value: C,
    pub wn: f64,
    pub zeta: f64,
    pub period: f64,
    /// time to half, negative: time to double
    pub half: f64,
    /// u v w over the speed, p q r in 1/s, phi theta. The largest angle or speed ratio is 1.
    pub shape: [C; 8],
}

impl Case {
    fn coefficients(&self, p: &Point, fixed: &M3) -> [f64; 6] {
        let [force, moment] = self.loads(p);
        let q = 0.5 * self.air.density * p.speed * p.speed * self.reference.area;
        let f = times(&stability(p.alpha), force);
        let m = times(fixed, moment);
        let r = &self.reference;
        [-f[2] / q, -f[0] / q, f[1] / q, m[0] / (q * r.span), m[1] / (q * r.mac), m[2] / (q * r.span)]
    }

    pub fn derivatives(&self, at: &Point) -> Derivatives {
        let fixed = stability(at.alpha);
        let slope = |h: f64, change: &dyn Fn(&mut Point, f64)| -> [f64; 6] {
            let at = |s: f64| {
                let mut p = at.clone();
                change(&mut p, s * h);
                self.coefficients(&p, &fixed)
            };
            let (a, b) = (at(-1.0), at(1.0));
            std::array::from_fn(|i| (b[i] - a[i]) / (2.0 * h))
        };
        let columns = |c: [[f64; 6]; 3]| std::array::from_fn(|i| [c[0][i], c[1][i], c[2][i]]);
        let back = transpose(&fixed);
        let turn = |k: usize| {
            let length = if k == 1 { self.reference.mac } else { self.reference.span };
            slope(0.01, &|p, h| {
                let mut w = [0.0; 3];
                w[k] = h * 2.0 * at.speed / length;
                p.rates = add(p.rates, times(&back, w));
            })
        };
        Derivatives {
            speed: at.speed,
            alpha: at.alpha,
            settings: at.controls.clone(),
            base: self.coefficients(at, &fixed),
            motion: columns([
                slope(0.01, &|p, h| p.speed *= 1.0 + h),
                slope(0.5f64.to_radians(), &|p, h| p.alpha += h),
                slope(0.5f64.to_radians(), &|p, h| p.beta += h),
            ]),
            rates: columns([turn(0), turn(1), turn(2)]),
            controls: (0..at.controls.len()).map(|k| slope(1f64.to_radians(), &|p, h| p.controls[k] += h)).collect(),
            lag: [0.0; 2],
        }
    }
}

pub fn linearise(case: &Case, trim: &Trim) -> Linear {
    Linear::new(case, case.derivatives(&trim.point), trim.path)
}

impl Linear {
    pub fn new(case: &Case, d: Derivatives, path: f64) -> Linear {
        let v = d.speed;
        let m = case.body.mass;
        let (c, b) = (case.reference.mac, case.reference.span);
        let q = 0.5 * case.air.density * v * v * case.reference.area;
        let axes = stability(d.alpha);
        let i = product(&product(&axes, &case.body.inertia), &transpose(&axes));
        let (sin, cos) = path.sin_cos();
        let [cl, cd, cy, roll, pitch, yaw] = [0, 1, 2, 3, 4, 5];

        let x = [-(2.0 * d.base[cd] + d.motion[cd][0]) / v, (d.base[cl] - d.motion[cd][1]) / v, -d.rates[cd][1] * c / (2.0 * v)];
        let z = [-(2.0 * d.base[cl] + d.motion[cl][0]) / v, -(d.motion[cl][1] + d.base[cd]) / v, -d.rates[cl][1] * c / (2.0 * v)];
        let t = [(2.0 * d.base[pitch] + d.motion[pitch][0]) / v, d.motion[pitch][1] / v, d.rates[pitch][1] * c / (2.0 * v)];
        let heave = m + q * c / (2.0 * v * v) * d.lag[0];
        let late = q * c * c / (2.0 * v * v) * d.lag[1];
        let surge = [q * x[0] / m, q * x[1] / m, q * x[2] / m, -G * cos];
        let sink = [q * z[0] / heave, q * z[1] / heave, (q * z[2] + m * v) / heave, -m * G * sin / heave];
        let nod: [f64; 4] = std::array::from_fn(|k| (if k < 3 { q * c * t[k] } else { 0.0 } + late * sink[k]) / i[1][1]);

        // products of inertia with y stay out: they would tie the two halves together
        let det = i[0][0] * i[2][2] - i[0][2] * i[0][2];
        let spin = |l: f64, n: f64| [(i[2][2] * l - i[0][2] * n) / det, (i[0][0] * n - i[0][2] * l) / det];
        let by = |row: usize| [d.motion[row][2] / v, d.rates[row][0] * b / (2.0 * v), d.rates[row][2] * b / (2.0 * v)];
        let (y, l, n) = (by(cy), by(roll), by(yaw));
        let pr: [[f64; 2]; 3] = std::array::from_fn(|k| spin(q * b * l[k], q * b * n[k]));

        let mut out = Linear {
            along: [surge, sink, nod, [0.0, 0.0, 1.0, 0.0]],
            across: [
                [q * y[0] / m, q * y[1] / m, q * y[2] / m - v, G * cos],
                [pr[0][0], pr[1][0], pr[2][0], 0.0],
                [pr[0][1], pr[1][1], pr[2][1], 0.0],
                [0.0, 1.0, path.tan(), 0.0],
            ],
            along_input: d
                .controls
                .iter()
                .map(|k| {
                    let w = -q * k[cl] / heave;
                    [-q * k[cd] / m, w, (q * c * k[pitch] + late * w) / i[1][1], 0.0]
                })
                .collect(),
            across_input: d
                .controls
                .iter()
                .map(|k| {
                    let [p, r] = spin(q * b * k[roll], q * b * k[yaw]);
                    [q * k[cy] / m, p, r, 0.0]
                })
                .collect(),
            derivatives: d,
            path,
        };
        let body = hindered(&case.body, &case.apparent);
        let turned = |i: usize, j: usize| -> f64 {
            let block = std::array::from_fn(|a| std::array::from_fn(|b| body[i / 3 * 3 + a][j / 3 * 3 + b]));
            product(&product(&axes, &block), &transpose(&axes))[i % 3][j % 3]
        };
        for (matrix, inputs, place) in [(&mut out.along, &mut out.along_input, [0, 2, 4]), (&mut out.across, &mut out.across_input, [1, 3, 5])] {
            let h: M3 = place.map(|i| place.map(|j| turned(i, j)));
            let bare = *matrix;
            for (i, row) in h.iter().enumerate() {
                matrix[i] = std::array::from_fn(|j| (0..3).map(|k| row[k] * bare[k][j]).sum());
            }
            for u in inputs.iter_mut() {
                let v = times(&h, [u[0], u[1], u[2]]);
                u[..3].copy_from_slice(&v);
            }
        }
        out
    }

    pub fn modes(&self) -> Vec<Mode> {
        let v = self.derivatives.speed;
        let half = |a: &[[f64; 4]; 4], place: [usize; 4]| -> Vec<Mode> {
            let Some(found) = eigen(a.as_flattened(), 4) else { return vec![] };
            found
                .into_iter()
                .filter(|e| e.value.im >= 0.0)
                .map(|e| {
                    let mut shape = [C::new(0.0, 0.0); 8];
                    for (k, value) in place.iter().zip(&e.vector) {
                        shape[*k] = if *k < 3 { value / v } else { *value };
                    }
                    let lead = [0, 1, 2, 6, 7].map(|k| shape[k]).into_iter().max_by(|a, b| a.norm().total_cmp(&b.norm())).unwrap();
                    let (re, wn) = (e.value.re, e.value.norm());
                    Mode {
                        name: Name::Other,
                        value: e.value,
                        wn,
                        zeta: if wn > 0.0 { -re / wn } else { 0.0 },
                        period: std::f64::consts::TAU / e.value.im,
                        half: -std::f64::consts::LN_2 / re,
                        shape: shape.map(|s| s / lead),
                    }
                })
                .collect()
        };
        let mut along = half(&self.along, [0, 2, 4, 7]);
        name_along(&mut along);
        let mut across = half(&self.across, [1, 3, 5, 6]);
        name_across(&mut across);
        along.append(&mut across);
        along
    }

    pub fn response(&self, duration: f64, step: f64, start: [f64; 8], input: impl Fn(f64) -> Vec<f64>) -> Vec<[f64; 8]> {
        let mut y = start;
        let mut out = vec![y];
        for n in 0..(duration / step).round() as usize {
            y = rk4(n as f64 * step, &y, step, |t, y| {
                let u = input(t);
                std::array::from_fn(|i| {
                    let (a, b, from) = if i < 4 { (&self.along, &self.along_input, 0) } else { (&self.across, &self.across_input, 4) };
                    let i = i % 4;
                    (0..4).map(|j| a[i][j] * y[from + j]).sum::<f64>() + b.iter().zip(&u).map(|(b, u)| b[i] * u).sum::<f64>()
                })
            });
            out.push(y);
        }
        out
    }
}

fn pair_up(modes: &mut [Mode], found: &[usize], name: Name) {
    let &[a, b] = found else { return };
    let (p, q) = (modes[a].value.re, modes[b].value.re);
    if p >= 0.0 || q >= 0.0 {
        return;
    }
    let wn = (p * q).sqrt();
    for k in [a, b] {
        modes[k].name = name;
        modes[k].wn = wn;
        modes[k].zeta = -(p + q) / (2.0 * wn);
    }
}

// The short period swings in angle of attack at almost constant speed, the phugoid the other way round.
fn name_along(modes: &mut [Mode]) {
    let fast = |m: &Mode| m.shape[2].norm() > m.shape[0].norm();
    let pick = |modes: &[Mode], pairs: bool, quick: bool| -> Vec<usize> {
        (0..modes.len()).filter(|&k| (modes[k].value.im > 0.0) == pairs && fast(&modes[k]) == quick).collect()
    };
    for (quick, name) in [(true, Name::ShortPeriod), (false, Name::Phugoid)] {
        let swings = pick(modes, true, quick);
        match swings[..] {
            [one] => modes[one].name = name,
            [] => {
                let real = pick(modes, false, quick);
                pair_up(modes, &real, name);
            }
            _ => {}
        }
    }
}

// In a Dutch roll the yaw rate is the rate of sideslip, in a slow roll-spiral swing it turns the flight path instead.
fn name_across(modes: &mut [Mode]) {
    for m in modes {
        let [beta, p, r] = [1, 3, 5].map(|k| m.shape[k].norm());
        m.name = if m.value.im > 0.0 {
            if m.wn * beta > 0.3 * r { Name::DutchRoll } else { Name::Other }
        } else if p > r {
            Name::Roll
        } else {
            Name::Spiral
        };
    }
}

pub fn locus(case: &Case, speeds: &[f64]) -> Vec<(f64, Result<Vec<Mode>, Error>)> {
    speeds.iter().map(|&v| (v, trim_speed(case, v).map(|t| linearise(case, &t).modes()))).collect()
}
