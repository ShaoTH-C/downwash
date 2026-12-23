use crate::lattice::Plane;
use num::linalg::Lu;
use std::f64::consts::PI;

type V2 = [f64; 2];

/// Inviscid flow about a section with a sharp trailing edge, for a chord of one.
pub(crate) struct Cut {
    pub plane: Plane,
    mid: Vec<V2>,
    step: Vec<V2>,
    speed: [Vec<f64>; 2],
}

impl Cut {
    /// `ring` runs from the trailing edge along the lower side to the nose and back on the upper side.
    pub fn new(ring: &[V2]) -> Cut {
        let n = ring.len() - 1;
        let step: Vec<V2> = ring.windows(2).map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1]]).collect();
        let mid: Vec<V2> = ring.windows(2).map(|w| [0.5 * (w[1][0] + w[0][0]), 0.5 * (w[1][1] + w[0][1])]).collect();
        let length: Vec<f64> = step.iter().map(|s| s[0].hypot(s[1])).collect();
        let normal: Vec<V2> = step.iter().zip(&length).map(|(s, l)| [-s[1] / l, s[0] / l]).collect();
        let tail = ring[0];
        // the potential at the trailing edge, carried on from the middles of the last two panels
        let more = [length[n - 1] / (length[n - 1] + length[n - 2]), length[0] / (length[0] + length[1])];
        let edge = [(n - 1, 1.0 + more[0]), (n - 2, -more[0]), (0, -1.0 - more[1]), (1, more[1])];
        let mut a = vec![0.0; n * n];
        let mut rhs = [vec![0.0; n], vec![0.0; n]];
        for i in 0..n {
            let p = mid[i];
            for j in 0..n {
                let (u, v) = ([ring[j][0] - p[0], ring[j][1] - p[1]], [ring[j + 1][0] - p[0], ring[j + 1][1] - p[1]]);
                let across = u[0] * normal[j][0] + u[1] * normal[j][1];
                let t = [step[j][0] / length[j], step[j][1] / length[j]];
                let (s0, s1) = (u[0] * t[0] + u[1] * t[1], v[0] * t[0] + v[1] * t[1]);
                let turn = if i == j { PI } else { (s1 * across - s0 * across).atan2(across * across + s0 * s1) };
                a[i * n + j] += turn;
                let part = |s: f64| if s == 0.0 { 0.0 } else { 0.5 * s * (s * s + across * across).ln() - s };
                let source = part(s1) - part(s0) + if i == j { 0.0 } else { across * turn };
                for k in 0..2 {
                    rhs[k][i] -= source * normal[j][k];
                }
            }
            let wake = (tail[1] - p[1]).atan2(tail[0] - p[0]);
            edge.iter().for_each(|&(j, k)| a[i * n + j] += wake * k);
        }
        let lu = Lu::new(a, n);
        let speed = rhs.each_mut().map(|b| {
            match &lu {
                Some(lu) => lu.solve(b),
                None => b.fill(0.0),
            }
            slope(b, &length)
        });
        let lift = |b: &[f64]| 2.0 * edge.iter().map(|&(j, k)| k * b[j]).sum::<f64>();
        let plane = Plane { slope: lift(&rhs[1]), lift: lift(&rhs[0]), moment: 0.0 };
        let along = |k: usize| (0..n).map(|i| speed[k][i] + step[i][k] / length[i]).collect();
        Cut { plane, speed: [along(0), along(1)], mid, step }
    }

    pub fn pressure(&self, alpha: f64) -> impl Iterator<Item = f64> + '_ {
        let (s, c) = alpha.sin_cos();
        self.speed[0].iter().zip(&self.speed[1]).map(move |(x, z)| 1.0 - (c * x + s * z).powi(2))
    }

    pub fn moment(&self, alpha: f64) -> f64 {
        self.pressure(alpha).zip(self.mid.iter().zip(&self.step)).map(|(cp, (m, d))| cp * ((m[0] - 0.25) * d[0] + m[1] * d[1])).sum()
    }
}

fn slope(v: &[f64], length: &[f64]) -> Vec<f64> {
    let n = v.len();
    let s: Vec<f64> = length.iter().scan(0.0, |at, l| Some(std::mem::replace(at, *at + l) + 0.5 * l)).collect();
    (0..n)
        .map(|i| {
            let k = i.clamp(1, n - 2);
            let w = weights([s[k - 1], s[k], s[k + 1]], s[i]);
            (0..3).map(|j| w[j] * v[k - 1 + j]).sum()
        })
        .collect()
}

pub(crate) fn weights(s: [f64; 3], x: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        (2.0 * x - s[j] - s[k]) / ((s[i] - s[j]) * (s[i] - s[k]))
    })
}
