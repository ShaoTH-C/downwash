use crate::Shape;
use crate::outline::Outline;
use num::linalg::Lu;
use num::spline::{Curve, basis, bspline, knot, root};
use std::f64::consts::PI;

/// Control points of one section, nose to trailing edge. Both sides share the first one and leave it straight up and down.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub upper: Vec<[f64; 2]>,
    pub lower: Vec<[f64; 2]>,
}

const SPANS: usize = 80;

pub fn points(upper: &[[f64; 2]], lower: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let u = |k: usize| (0.5 * PI * k as f64 / SPANS as f64).sin();
    let side = |c: &'_ [[f64; 2]], k: usize| bspline(c, u(k))[0];
    (0..=SPANS).rev().map(|k| side(upper, k)).chain((1..=SPANS).map(|k| side(lower, k))).collect()
}

pub fn fit(shape: &Shape, controls: usize) -> Fit {
    let o = shape.outline();
    let n = controls.clamp(5, 40);
    let front = foremost(o);
    // both sides get the same curvature at the nose. Coordinates in a file are often too coarse to read it off,
    // so others compete when it does not fit well.
    let bend = o.curve.curvature(front).abs();
    let with = |k: i32| {
        let b = bend * 1.2_f64.powi(k);
        let (upper, lower) = (side(&o.curve, front, 0.0, n, b), side(&o.curve, front, o.curve.end(), n, b));
        (upper.0.max(lower.0), Fit { upper: upper.1, lower: lower.1 })
    };
    let first = with(0);
    if first.0 < 1e-4 {
        return first.1;
    }
    let others = (-4..=4).filter(|&k| k != 0).map(|k| (with(k), 1.0 + 0.1 * k.abs() as f64)).map(|((e, f), w)| (e * w, f));
    others.fold(first, |a, b| if b.0 < a.0 { b } else { a }).1
}

fn foremost(o: &Outline) -> f64 {
    let (s, x) = (o.curve.s(), &o.curve.x.y);
    let i = (1..s.len() - 1).min_by(|&a, &b| x[a].total_cmp(&x[b])).unwrap();
    root(s[i - 1], s[i + 1], |t| {
        let [_, d, e] = o.curve.x.at(t);
        [d, e]
    })
}

fn side(curve: &Curve, from: f64, to: f64, n: usize, bend: f64) -> (f64, Vec<[f64; 2]>) {
    const SAMPLES: usize = 120;
    let target: Vec<[f64; 2]> =
        (0..=SAMPLES).map(|k| curve.point(from + (to - from) * 0.5 * (1.0 - (PI * k as f64 / SAMPLES as f64).cos()))).collect();
    let mut u: Vec<f64> = (0..=SAMPLES).map(|k| (0.5 * PI * k as f64 / SAMPLES as f64).sin()).collect();
    let [nose, tail] = [target[0], target[SAMPLES]];

    let ratio = 1.5 * knot(2, n - 3) / knot(1, n - 3);
    // free: y of point 1, y of point 2, both of the others up to the last but one
    let m = 2 * n - 6;
    let slot = |i: usize, axis: usize| if i < 3 { i - 1 } else { 2 * (i - 2) + axis };
    let mut c: Vec<[f64; 2]> = (0..n).map(|i| (i as f64 / (n - 1) as f64).powi(2)).map(|t| [nose[0] + t * (tail[0] - nose[0]), nose[1] + t * (tail[1] - nose[1])]).collect();
    // x = u^2, y = u sqrt(2 / bend) near the nose
    c[1] = [nose[0], nose[1] + (2.0 / bend).sqrt() * knot(1, n - 3) / 3.0 * (target[SAMPLES / 4][1] - nose[1]).signum()];
    let mut along = 1.0_f64;
    let (mut best, mut before) = ((f64::MAX, c.clone()), f64::MAX);
    for _ in 0..50 {
        let (mut a, mut b) = (vec![0.0; m * m], vec![0.0; m]);
        // x of point 2 follows from the curvature, x2 = ratio bend h^2, taken linear in h
        let h = c[1][1] - nose[1];
        let (hold, per) = (nose[0] - ratio * bend * h * (h + 2.0 * nose[1]), 2.0 * ratio * bend * h);
        for k in 1..SAMPLES {
            let (at, v, _) = basis(n, u[k]);
            let d = bspline(&c, u[k])[1];
            let l = d[0].hypot(d[1]);
            let d = [d[0] / l, d[1] / l];
            for w in [[-d[1], d[0]], [along * d[0], along * d[1]]] {
                let mut row = [(0, 0.0); 9];
                let mut used = 0;
                let mut rest = w[0] * target[k][0] + w[1] * target[k][1];
                for (r, v) in v.iter().enumerate() {
                    let i = at + r;
                    for axis in 0..2 {
                        let g = v * w[axis];
                        if i == 0 || i == n - 1 || (i == 1 && axis == 0) {
                            rest -= g * c[i][axis];
                            continue;
                        }
                        if i == 2 && axis == 0 {
                            rest -= g * hold;
                            row[used] = (0, g * per);
                        } else {
                            row[used] = (slot(i, axis), g);
                        }
                        used += 1;
                    }
                }
                for &(i, p) in &row[..used] {
                    b[i] += p * rest;
                    for &(j, q) in &row[..used] {
                        a[i * m + j] += p * q;
                    }
                }
            }
        }
        for i in 0..m {
            a[i * m + i] += 1e-12;
        }
        let Some(lu) = Lu::new(a, m) else { break };
        lu.solve(&mut b);
        c[1] = [nose[0], b[0]];
        c[2] = [nose[0] + ratio * bend * (b[0] - nose[1]).powi(2), b[1]];
        for i in 3..n - 1 {
            c[i] = [b[slot(i, 0)], b[slot(i, 1)]];
        }
        let mut worst = 0.0_f64;
        for k in 1..SAMPLES {
            for _ in 0..3 {
                let [p, d] = bspline(&c, u[k]);
                let r = [target[k][0] - p[0], target[k][1] - p[1]];
                u[k] = (u[k] + (r[0] * d[0] + r[1] * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
            }
            let p = bspline(&c, u[k])[0];
            worst = worst.max((target[k][0] - p[0]).hypot(target[k][1] - p[1]));
        }
        if worst < best.0 {
            best = (worst, c.clone());
        }
        if (before - worst).abs() < 1e-3 * worst && along < 0.1 {
            break;
        }
        along = if worst < before { along * 0.5 } else { along * 4.0 }.clamp(0.02, 1.0);
        before = worst;
    }
    best
}
