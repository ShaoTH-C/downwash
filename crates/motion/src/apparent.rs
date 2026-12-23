use crate::Inertial;
use crate::vec::*;
use lift::{Geometry, V3, flight};
use num::linalg::Lu;
use std::f64::consts::PI;

pub type M6 = [[f64; 6]; 6];

const CUTS: usize = 8;

/// Every strip counts as a flat plate: Theodorsen, NACA Report 496.
pub fn apparent(geometry: &Geometry, cg: V3, density: f64) -> M6 {
    let mut out = [[0.0; 6]; 6];
    let mut put = |m: f64, push: V3, twist: V3| {
        let g = [push[0], push[1], push[2], twist[0], twist[1], twist[2]];
        (0..36).for_each(|k| out[k / 6][k % 6] += m * g[k / 6] * g[k % 6]);
    };
    for sheet in &geometry.sheets {
        for (panel, along) in sheet.along.iter().enumerate() {
            let width = (sheet.ribs[panel + 1].s - sheet.ribs[panel].s) / CUTS as f64;
            for k in 0..CUTS {
                let t = (k as f64 + 0.5) / CUTS as f64;
                let half = 0.5 * sheet.chord(panel, t);
                let mass = PI * density * half * half * width;
                let at = sheet.point(panel, t, 0.5, |_, _| 0.0);
                let sides: &[f64] = if sheet.mirrored { &[1.0, -1.0] } else { &[1.0] };
                for side in sides {
                    let seen = |v: V3| flight([v[0], side * v[1], v[2]]);
                    let n = cross(seen(sheet.aft), seen(*along));
                    let n = scale(n, 1.0 / norm(n));
                    put(mass, n, cross(sub(seen(at), flight(cg)), n));
                    put(mass * half * half / 8.0, [0.0; 3], seen(*along));
                }
            }
        }
    }
    out
}

pub fn hindered(body: &Inertial, apparent: &M6) -> M6 {
    let light = inverse(&body.inertia);
    let cell = |k: usize| {
        let (i, j) = (k / 6, k % 6);
        let share = if i < 3 { apparent[i][j] / body.mass } else { (0..3).map(|k| light[i - 3][k] * apparent[k + 3][j]).sum() };
        share + if i == j { 1.0 } else { 0.0 }
    };
    let lu = Lu::new((0..36).map(cell).collect(), 6).expect("masses are positive");
    let mut out = [[0.0; 6]; 6];
    for j in 0..6 {
        let mut b = [0.0; 6];
        b[j] = 1.0;
        lu.solve(&mut b);
        (0..6).for_each(|i| out[i][j] = b[i]);
    }
    out
}
