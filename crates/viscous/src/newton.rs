//! The linear system of one Newton step.
//!
//! Every boundary layer equation touches two neighbours, only the speed depends on all nodes. Momentum and lag equations give momentum
//! thickness and shear stress in terms of displacement thickness and speed, station by station. What is left is one shape equation per node,
//! and with the speed written in terms of the mass defect a dense system of the size of the node count.

use crate::dense::{Lu, dot};
use crate::station::State;

pub type Block = [[f64; 4]; 3];

pub struct Equation {
    pub r: [f64; 3],
    pub blocks: Vec<(usize, Block)>,
    pub shift: [f64; 3],
}

pub struct Speeds<'a> {
    pub u: &'a [State],
    pub stag: [usize; 2],
    pub stag_slope: [f64; 2],
    pub mass_speed: &'a [f64],
    pub miss: &'a [f64],
    pub by_alpha: &'a [f64],
    pub lift: Option<(Vec<f64>, f64, f64)>,
}

pub fn gauss<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> Option<[f64; N]> {
    for k in 0..N {
        let p = (k..N).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        if a[p][k] == 0.0 || !a[p][k].is_finite() {
            return None;
        }
        a.swap(k, p);
        b.swap(k, p);
        for i in k + 1..N {
            let f = a[i][k] / a[k][k];
            let pivot = a[k];
            a[i].iter_mut().zip(pivot).skip(k).for_each(|(x, y)| *x -= f * y);
            b[i] -= f * b[k];
        }
    }
    let mut x = [0.0; N];
    for i in (0..N).rev() {
        x[i] = (b[i] - (i + 1..N).map(|j| a[i][j] * x[j]).sum::<f64>()) / a[i][i];
    }
    Some(x)
}

/// Linear in the mass defect of every node, then the angle, then a constant.
type Form = Vec<f64>;

fn add(to: &mut [f64], f: f64, from: &[f64]) {
    if f != 0.0 {
        for (a, b) in to.iter_mut().zip(from) {
            *a += f * b;
        }
    }
}

fn mix<const K: usize>(to: &mut [f64], f: [f64; K], from: [&[f64]; K]) {
    let n = to.len();
    let from = from.map(|row| &row[..n]);
    for i in 0..n {
        let mut sum = 0.0;
        for k in 0..K {
            sum += f[k] * from[k][i];
        }
        to[i] += sum;
    }
}

fn eliminate(lines: &mut [(Vec<f64>, Form)], m: usize) -> Option<()> {
    for k in 0..m {
        let size = |r: &[f64]| r[k].abs() / r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let p = (k..m).max_by(|&i, &j| size(&lines[i].0).total_cmp(&size(&lines[j].0)))?;
        if lines[p].0[k] == 0.0 || !lines[p].0[k].is_finite() {
            return None;
        }
        lines.swap(k, p);
        let (mut a, mut row) = std::mem::take(&mut lines[k]);
        let d = 1.0 / a[k];
        a.iter_mut().chain(&mut row).for_each(|v| *v *= d);
        for (i, (b, form)) in lines.iter_mut().enumerate() {
            if i != k {
                let f = -b[k];
                add(b, f, &a);
                add(form, f, &row);
            }
        }
        lines[k] = (a, row);
    }
    Some(())
}

pub fn solve(s: &Speeds, equations: &[Equation]) -> Option<(Vec<State>, f64)> {
    let n = s.u.len();
    let m = n + usize::from(s.lift.is_some());
    let speed: Vec<Form> = (0..n)
        .map(|i| {
            let mut f = s.mass_speed[i * n..(i + 1) * n].to_vec();
            f.extend([s.by_alpha[i], s.miss[i]]);
            f
        })
        .collect();
    let mut shift = vec![0.0; n + 2];
    for (&j, d) in s.stag.iter().zip(s.stag_slope) {
        add(&mut shift, d, &speed[j]);
    }

    // momentum thickness and shear stress of every node
    let mut known: Vec<Option<[Form; 2]>> = vec![None; n];
    let mut a = Vec::with_capacity(m * m);
    let mut b = Vec::with_capacity(m);
    let mut put = |row: &[f64]| {
        let size = row[..m].iter().fold(0.0f64, |m, v| m.max(v.abs())).max(f64::MIN_POSITIVE);
        a.extend(row[..m].iter().map(|v| v / size));
        b.push(-row[n + 1] / size);
    };
    let mut group: Vec<&Equation> = vec![];
    for e in equations {
        group.push(e);
        let mut fresh: Vec<usize> = group.iter().flat_map(|e| &e.blocks).map(|b| b.0).filter(|&j| known[j].is_none()).collect();
        fresh.sort_unstable();
        fresh.dedup();
        if fresh.len() > group.len() {
            continue;
        }
        let unknowns = 2 * fresh.len();
        let mut lines = vec![];
        // the shape equations last
        for k in [0, 2, 1] {
            for e in &group {
                let mut line = vec![0.0; unknowns];
                let mut row = vec![0.0; n + 2];
                row[n + 1] = -e.r[k];
                add(&mut row, -e.shift[k], &shift);
                for (j, block) in &e.blocks {
                    let (b, u) = (block[k], &s.u[*j]);
                    row[*j] -= b[1] / u[3];
                    let by_speed = b[1] * u[1] / u[3] - b[3];
                    if let Some([th, sa]) = &known[*j] {
                        mix(&mut row, [by_speed, -b[0], -b[2]], [&speed[*j], th, sa]);
                    } else {
                        add(&mut row, by_speed, &speed[*j]);
                        let at = 2 * fresh.iter().position(|f| f == j)?;
                        line[at] += b[0];
                        line[at + 1] += b[2];
                    }
                }
                lines.push((line, row));
            }
        }
        group.clear();
        eliminate(&mut lines, unknowns)?;
        let mut rows = lines.into_iter().map(|l| l.1);
        for j in fresh {
            known[j] = Some([rows.next()?, rows.next()?]);
        }
        rows.for_each(|r| put(&r));
    }
    if let Some((by_speed, by_alpha, missing)) = &s.lift {
        let mut row = vec![0.0; n + 2];
        row[n] = *by_alpha;
        row[n + 1] = -missing;
        by_speed.iter().zip(&speed).for_each(|(q, f)| add(&mut row, *q, f));
        put(&row);
    }
    if !b.iter().all(|v| v.is_finite()) {
        return None;
    }
    let mut b = Lu::new(a, m)?.solve(&b);

    let turn = if m > n { b[n] } else { 0.0 };
    b.truncate(n);
    b.extend([turn, 1.0]);
    let step: Option<Vec<State>> = known
        .iter()
        .enumerate()
        .map(|(j, k)| {
            let [th, sa] = k.as_ref()?;
            let ue = dot(&speed[j], &b);
            Some([dot(th, &b), (b[j] - s.u[j][1] * ue) / s.u[j][3], dot(sa, &b), ue])
        })
        .collect();
    let step = step?;
    step.iter().flatten().all(|v| v.is_finite()).then_some((step, turn))
}
