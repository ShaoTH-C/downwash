use std::sync::OnceLock;

use crate::{Op, Point};

const INPUTS: usize = 25;
const WEIGHTS: usize = 8;
const UNKNOWNS: usize = 2 * WEIGHTS + 2;

struct Layer {
    rows: usize,
    weights: Vec<f32>,
    bias: Vec<f32>,
}

struct Network {
    layers: Vec<Layer>,
    mean: Vec<f32>,
    precision: Vec<f32>,
}

fn network() -> &'static Network {
    static NETWORK: OnceLock<Network> = OnceLock::new();
    NETWORK.get_or_init(|| {
        let mut words = include_bytes!("../data/network.bin").chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]);
        let count = u32::from_le_bytes(words.next().unwrap()) as usize;
        let sizes: Vec<u32> = words.by_ref().take(2 * count).map(u32::from_le_bytes).collect();
        let mut floats = words.map(f32::from_le_bytes);
        let mut take = |n: usize| -> Vec<f32> { floats.by_ref().take(n).collect() };
        let layers = sizes
            .as_chunks::<2>().0.iter()
            .map(|s| {
                let rows = s[0] as usize;
                Layer { rows, weights: take(rows * s[1] as usize), bias: take(rows) }
            })
            .collect();
        Network { layers, mean: take(INPUTS), precision: take(INPUTS * INPUTS) }
    })
}

impl Network {
    fn run(&self, input: &[f32; INPUTS]) -> [f32; 6] {
        let mut x = input.to_vec();
        for (k, layer) in self.layers.iter().enumerate() {
            let n = layer.rows;
            let mut y = layer.bias.clone();
            for (w, v) in layer.weights.chunks(4 * n).zip(x.chunks(4)) {
                if let [a, b, c, d] = *v {
                    let (w0, w1) = w.split_at(2 * n);
                    let ((wa, wb), (wc, wd)) = (w0.split_at(n), w1.split_at(n));
                    for (i, y) in y.iter_mut().enumerate() {
                        *y += wa[i] * a + wb[i] * b + wc[i] * c + wd[i] * d;
                    }
                } else {
                    for (w, v) in w.chunks(n).zip(v) {
                        for (y, w) in y.iter_mut().zip(w) {
                            *y += w * v;
                        }
                    }
                }
            }
            if k + 1 < self.layers.len() {
                for y in &mut y {
                    *y /= 1.0 + (-*y).exp();
                }
            }
            x = y;
        }
        let mut out: [f32; 6] = x.try_into().unwrap();
        let d: Vec<f32> = input.iter().zip(&self.mean).map(|(a, b)| a - b).collect();
        let distance: f32 = self.precision.chunks(INPUTS).zip(&d).map(|(row, di)| di * row.iter().zip(&d).map(|(p, dj)| p * dj).sum::<f32>()).sum();
        out[0] -= distance / (2.0 * INPUTS as f32);
        out
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Fit {
    upper: [f64; WEIGHTS],
    lower: [f64; WEIGHTS],
    nose: f64,
    gap: f64,
    turn: f64,
    scale: f64,
    quarter: [f64; 2],
}

fn least_squares(rows: &[[f64; UNKNOWNS]], b: &[f64], n: usize) -> [f64; UNKNOWNS] {
    // the extra rows keep outlines with very few points solvable
    let mut a: Vec<[f64; UNKNOWNS + 1]> = Vec::with_capacity(rows.len() + n);
    for (r, y) in rows.iter().zip(b) {
        let mut line = [0.0; UNKNOWNS + 1];
        line[..n].copy_from_slice(&r[..n]);
        line[UNKNOWNS] = *y;
        a.push(line);
    }
    for j in 0..n {
        let mut line = [0.0; UNKNOWNS + 1];
        line[j] = 1e-8;
        a.push(line);
    }
    for j in 0..n {
        let norm = a[j..].iter().map(|r| r[j] * r[j]).sum::<f64>().sqrt();
        let alpha = if a[j][j] > 0.0 { -norm } else { norm };
        let mut v: Vec<f64> = a[j..].iter().map(|r| r[j]).collect();
        v[0] -= alpha;
        let vv: f64 = v.iter().map(|x| x * x).sum();
        for c in (j..n).chain([UNKNOWNS]) {
            let f = 2.0 * v.iter().zip(&a[j..]).map(|(v, r)| v * r[c]).sum::<f64>() / vv;
            for (v, r) in v.iter().zip(&mut a[j..]) {
                r[c] -= f * v;
            }
        }
    }
    let mut x = [0.0; UNKNOWNS];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|j| a[i][j] * x[j]).sum();
        x[i] = (a[i][UNKNOWNS] - s) / a[i][i];
    }
    x
}

impl Fit {
    pub(crate) fn new(points: &[[f64; 2]]) -> Fit {
        let (first, last) = (points[0], points[points.len() - 1]);
        let tail = [(first[0] + last[0]) / 2.0, (first[1] + last[1]) / 2.0];
        let mut nose = first;
        let mut chord = 0.0;
        for p in points {
            let d = (p[0] - tail[0]).hypot(p[1] - tail[1]);
            if d > chord {
                (nose, chord) = (*p, d);
            }
        }
        let scale = 1.0 / chord;
        let turn = -(tail[1] - nose[1]).atan2(tail[0] - nose[0]);
        let (sin, cos) = turn.sin_cos();
        let normal: Vec<[f64; 2]> = points
            .iter()
            .map(|p| {
                let (x, y) = ((p[0] - nose[0]) * scale, (p[1] - nose[1]) * scale);
                [(x * cos - y * sin).max(0.0), x * sin + y * cos]
            })
            .collect();

        let mut front = 0;
        for (i, p) in normal.iter().enumerate() {
            if p[0] < normal[front][0] {
                front = i;
            }
        }
        const BINOMIAL: [f64; WEIGHTS] = [1.0, 7.0, 21.0, 35.0, 35.0, 21.0, 7.0, 1.0];
        let rows: Vec<[f64; UNKNOWNS]> = normal
            .iter()
            .enumerate()
            .map(|(i, &[x, _])| {
                let mut row = [0.0; UNKNOWNS];
                let start = if i <= front { WEIGHTS } else { 0 };
                for (k, c) in BINOMIAL.iter().enumerate() {
                    row[start + k] = x.sqrt() * (1.0 - x) * c * x.powi(k as i32) * (1.0 - x).powi((WEIGHTS - 1 - k) as i32);
                }
                row[2 * WEIGHTS] = x * (1.0 - x).max(0.0).powf(WEIGHTS as f64 + 0.5);
                row[2 * WEIGHTS + 1] = if i <= front { x / 2.0 } else { -x / 2.0 };
                row
            })
            .collect();
        let y: Vec<f64> = normal.iter().map(|p| p[1]).collect();
        let mut w = least_squares(&rows, &y, UNKNOWNS);
        if w[UNKNOWNS - 1] < 0.0 {
            w = least_squares(&rows, &y, UNKNOWNS - 1);
        }
        Fit {
            lower: w[..WEIGHTS].try_into().unwrap(),
            upper: w[WEIGHTS..2 * WEIGHTS].try_into().unwrap(),
            nose: w[2 * WEIGHTS],
            gap: w[2 * WEIGHTS + 1],
            turn,
            scale,
            quarter: [nose[0] + 0.25 * chord * cos - 0.25, nose[1] - 0.25 * chord * sin],
        }
    }

    pub(crate) fn at(&self, op: &Op, alpha_deg: f64) -> (Point, f64) {
        let alpha = alpha_deg.to_radians() + self.turn;
        let mut x = [0f32; INPUTS];
        for k in 0..WEIGHTS {
            x[k] = self.upper[k] as f32;
            x[WEIGHTS + k] = self.lower[k] as f32;
        }
        let rest = [
            self.nose,
            self.gap * 50.0,
            (2.0 * alpha).sin(),
            alpha.cos(),
            alpha.sin().powi(2),
            ((op.reynolds / self.scale).ln() - 12.5) / 3.5,
            (op.ncrit - 9.0) / 4.5,
            op.trip[0],
            op.trip[1],
        ];
        for (x, r) in x[2 * WEIGHTS..].iter_mut().zip(rest) {
            *x = r as f32;
        }
        let mut m = x;
        for k in 0..WEIGHTS {
            m[k] = -x[WEIGHTS + k];
            m[WEIGHTS + k] = -x[k];
        }
        m[16] = -x[16];
        m[18] = -x[18];
        m.swap(23, 24);

        let (a, b) = (network().run(&x), network().run(&m));
        let mix = |a: f32, b: f32| (a as f64 + b as f64) / 2.0;
        let trust = 1.0 / (1.0 + (-mix(a[0], b[0])).exp());
        let cl = mix(a[1], -b[1]) / 2.0;
        let cd = ((mix(a[2], b[2]) - 2.0) * 2.0).exp();
        let cm = mix(a[3], -b[3]) / 20.0 - cl * self.quarter[0] + cd * self.quarter[1];
        let xtr = [mix(a[4], b[5]).clamp(0.0, 1.0), mix(a[5], b[4]).clamp(0.0, 1.0)];
        (Point { alpha: alpha_deg, cl, cd, cdp: 0.0, cm, xtr, ok: true }, trust)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        points: Option<Vec<[f64; 2]>>,
        reynolds: f64,
        ncrit: f64,
        trip: [f64; 2],
        alpha: Vec<f64>,
        rows: Vec<[f64; 6]>,
    }

    #[test]
    fn same_as_the_python_package() {
        let cases: Vec<Case> = serde_json::from_str(include_str!("../tests/network.json")).unwrap();
        let mut fit = Fit::new(cases[0].points.as_ref().unwrap());
        let mut worst = [0.0f64; 6];
        for c in &cases {
            if let Some(points) = &c.points {
                fit = Fit::new(points);
            }
            let op = Op { reynolds: c.reynolds, mach: 0.0, ncrit: c.ncrit, trip: c.trip };
            for (alpha, want) in c.alpha.iter().zip(&c.rows) {
                let (p, trust) = fit.at(&op, *alpha);
                let got = [p.cl, p.cd, p.cm, p.xtr[0], p.xtr[1], trust];
                // cl, cm and the transition pass through zero, so they are measured against their usual size
                for (k, scale) in [1.0, want[1], 0.1, 1.0, 1.0, 1.0].into_iter().enumerate() {
                    let e = (got[k] - want[k]).abs() / scale;
                    assert!(e < 1e-4, "{} Re {} alpha {alpha} column {k}: {} {}", c.name, c.reynolds, got[k], want[k]);
                    worst[k] = worst[k].max(e);
                }
            }
        }
        println!("{} points, worst cl cd cm xtr xtr trust: {worst:?}", 9 * cases.len());
    }
}
