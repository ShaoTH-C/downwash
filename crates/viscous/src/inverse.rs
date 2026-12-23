use foil::Shape;

use crate::dense::Lu;
use crate::panels::{Body, Vec2, turning};
use crate::solver::NODES;

/// Smooth shapes the outline may be moved by: cubic B-splines over the node numbers, which are bunched where the curvature is.
const SPLINES: usize = 30;

fn splines(n: usize) -> Vec<[f64; SPLINES]> {
    let mut out = vec![[0.0; SPLINES]; n];
    let width = (n - 1) as f64 / (SPLINES + 1) as f64;
    for (i, row) in out.iter_mut().enumerate() {
        for (k, v) in row.iter_mut().enumerate() {
            let t = (i as f64 / width - (k + 1) as f64).abs();
            *v = if t < 1.0 { (4.0 - 6.0 * t * t + 3.0 * t.powi(3)) / 6.0 } else { (2.0 - t).max(0.0).powi(3) / 6.0 };
        }
        let ends = (i as f64 / width).min((n - 1 - i) as f64 / width).min(1.0);
        row.iter_mut().for_each(|v| *v *= ends);
    }
    out
}

fn outward(nodes: &[Vec2], i: usize) -> Vec2 {
    let (a, b) = (nodes[i.saturating_sub(1)], nodes[(i + 1).min(nodes.len() - 1)]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let d = dx.hypot(dy);
    [-dy / d, dx / d]
}

pub fn inverse(shape: &Shape, alpha_deg: f64, cp: &[f64]) -> Option<Shape> {
    if cp.len() != NODES || !cp.iter().all(|v| v.is_finite()) {
        return None;
    }
    let mut nodes: Vec<Vec2> = shape.panels(NODES).into_iter().rev().collect();
    let target: Vec<f64> = cp.iter().rev().copied().collect();
    bend(&mut nodes, alpha_deg.to_radians(), &target)?;
    nodes.reverse();
    Some(Shape::new(nodes))
}

/// Gauss and Newton on the heights of the splines. A layer of thickness d around the outline moves the speed on it like
/// sources of strength d(u d)/ds, less what the speed changes across the layer.
fn bend(nodes: &mut [Vec2], alpha: f64, target: &[f64]) -> Option<()> {
    const ROUNDS: usize = 8;
    const MOST: f64 = 0.01;
    const STIFF: f64 = 1e-5;
    let n = nodes.len();
    let basis = splines(n);
    for _ in 0..ROUNDS {
        let body = Body::new(nodes.to_vec(), None)?;
        let speed = body.speed(alpha);
        let sources = body.foil_sources();
        let step: Vec<f64> = body.arc.windows(2).map(|w| w[1] - w[0]).collect();
        let mut strength = vec![[0.0; SPLINES]; n - 1];
        for (j, row) in strength.iter_mut().enumerate() {
            for (k, v) in row.iter_mut().enumerate() {
                *v = (speed[j + 1] * basis[j + 1][k] - speed[j] * basis[j][k]) / step[j];
            }
        }
        let mut a = vec![0.0; SPLINES * SPLINES];
        let mut b = vec![0.0; SPLINES];
        for i in 0..n {
            let mut row = [0.0; SPLINES];
            for (s, from) in sources[i * (n - 1)..(i + 1) * (n - 1)].iter().zip(&strength) {
                row.iter_mut().zip(from).for_each(|(r, f)| *r += s * f);
            }
            let across = -turning(nodes, i) * speed[i];
            for (k, r) in row.iter_mut().enumerate() {
                *r = -2.0 * speed[i] * (*r - across * basis[i][k]);
            }
            let weight = 0.5 * (step[i.saturating_sub(1)] + step[i.min(n - 2)]);
            let miss = target[i] - (1.0 - speed[i] * speed[i]);
            for (k, r) in row.iter().enumerate() {
                b[k] += weight * r * miss;
                a[k * SPLINES..(k + 1) * SPLINES].iter_mut().zip(&row).for_each(|(a, q)| *a += weight * r * q);
            }
        }
        let most = (0..SPLINES).map(|k| a[k * SPLINES + k]).fold(0.0, f64::max);
        (0..SPLINES).for_each(|k| a[k * SPLINES + k] += STIFF * most);
        let heights = Lu::new(a, SPLINES)?.solve(&b);
        let shift: Vec<f64> = basis.iter().map(|row| row.iter().zip(&heights).map(|(b, h)| b * h).sum()).collect();
        let big = shift.iter().fold(0.0f64, |m, s| m.max(s.abs()));
        let part = if big > MOST { MOST / big } else { 1.0 };
        let normals: Vec<Vec2> = (0..n).map(|i| outward(nodes, i)).collect();
        for ((p, d), s) in nodes.iter_mut().zip(normals).zip(&shift) {
            *p = [p[0] + part * s * d[0], p[1] + part * s * d[1]];
        }
        if big < 1e-6 {
            break;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inviscid;

    #[test]
    fn finds_the_shape_that_made_the_pressure() {
        let shape = Shape::new(crate::naca::four("2412", 100));
        let old = shape.panels(NODES);
        let wanted: Vec<Vec2> = (0..NODES)
            .map(|i| {
                let bump = 0.006 * (-((i as f64 - 60.0) / 14.0).powi(2)).exp() - 0.003 * (-((i as f64 - 140.0) / 12.0).powi(2)).exp();
                let d = outward(&old, i);
                // the other way round than inside
                [old[i][0] - bump * d[0], old[i][1] - bump * d[1]]
            })
            .collect();
        let body = Body::new(wanted.iter().rev().copied().collect(), None).unwrap();
        let cp: Vec<f64> = body.speed(2f64.to_radians()).iter().rev().map(|u| 1.0 - u * u).collect();
        let before = inviscid(&shape, 2.0).unwrap().cp;
        let found = inverse(&shape, 2.0, &cp).unwrap();
        let away = |p: &[Vec2]| p.iter().zip(&wanted).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).fold(0.0, f64::max);
        println!("largest distance {:.5} before, {:.6} after; pressure off by {:.3} before", away(&old), away(&found.points), before.iter().zip(&cp).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max));
        assert!(away(&found.points) < 0.1 * away(&old));
        assert!(inverse(&shape, 2.0, &cp[1..]).is_none());
    }

    #[test]
    fn leaves_a_shape_that_fits() {
        let shape = Shape::new(crate::naca::four("4412", 100));
        let same = inverse(&shape, 4.0, &inviscid(&shape, 4.0).unwrap().cp).unwrap();
        assert!(same.points.iter().zip(shape.panels(NODES)).all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6));
    }
}
