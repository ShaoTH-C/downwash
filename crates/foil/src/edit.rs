use crate::outline::{MeanLine, lift};
use crate::{Error, Shape, fit, naca};
use model::{Foil, FoilBase, FoilEdit};
use num::spline::{Akima, Curve};

pub fn build<'a>(foil: &'a Foil, all: &'a [Foil], open: &mut Vec<&'a str>) -> Result<Shape, Error> {
    if open.contains(&foil.id.as_str()) {
        return Err(Error::Cycle { id: foil.id.clone() });
    }
    let mut shape = Shape::new(match &foil.base {
        FoilBase::Naca { code } => naca::naca(code)?,
        FoilBase::Points { points, .. } => {
            if points.len() < 5 {
                return Err(Error::TooFewPoints { count: points.len() });
            }
            if points.iter().flatten().any(|v| !v.is_finite()) {
                return Err(Error::NotASection);
            }
            let mut distinct = points.clone();
            distinct.dedup();
            if distinct.len() < 5 {
                return Err(Error::NotASection);
            }
            distinct
        }
        FoilBase::Spline { upper, lower } => {
            let count = upper.len().min(lower.len());
            if count < 4 {
                return Err(Error::TooFewPoints { count });
            }
            fit::points(upper, lower)
        }
        FoilBase::Blend { a, b, t } => {
            open.push(&foil.id);
            let mut side = |id: &str| {
                let f = all.iter().find(|f| f.id == id).ok_or_else(|| Error::UnknownFoil { id: id.to_string() })?;
                build(f, all, open)
            };
            let (a, b) = (side(a)?, side(b)?);
            open.pop();
            blend(&a, &b, *t)
        }
    });
    for e in &foil.edits {
        shape = apply(&shape, e);
    }
    Ok(shape)
}

fn apply(s: &Shape, e: &FoilEdit) -> Shape {
    match *e {
        FoilEdit::Thickness { max, at } => {
            let [half, was] = s.mean().half_max();
            let (k, move_x) = (0.5 * max.max(1e-3) / half, Shift::new(was, at));
            reshape(s, |m, x, off| {
                let x = move_x.to(x);
                (x, m.camber.at(x), k * off)
            })
        }
        FoilEdit::Camber { max, at } => {
            let [height, was] = s.mean().camber_max();
            if height.abs() < 1e-5 {
                let line = naca::four(max, at.unwrap_or(0.4).clamp(0.05, 0.95));
                return reshape(s, |m, x, off| {
                    let ([c, d], [e, f]) = (m.camber.at(x), line(x.max(0.0)));
                    (x, [c + e + f * x.min(0.0), d + f], off)
                });
            }
            let (k, shift) = (max / height, Shift::new(was, at));
            reshape(s, |m, x, off| {
                let [from, slope] = shift.back(x);
                let [c, d] = m.camber.at(from);
                (x, [k * c, k * d * slope], off)
            })
        }
        FoilEdit::NoseRadius { factor, blend } => {
            let k = factor.max(0.0).sqrt() - 1.0;
            reshape(s, |m, x, off| (x, m.camber.at(x), off * (1.0 + k * (-x.max(0.0) / blend.max(1e-3)).exp())))
        }
        FoilEdit::TrailingGap { gap, blend } => {
            let blend = blend.clamp(1e-3, 1.0);
            let grow = 0.5 * (gap.max(0.0) - s.outline().gap());
            reshape(s, |m, x, off| {
                let u = ((x - 1.0) / blend + 1.0).max(0.0);
                (x, m.camber.at(x), off + off.signum() * grow * u * u)
            })
        }
        FoilEdit::Flap { x, y, angle } => flap(s, x, y, angle.to_radians(), false),
        FoilEdit::NoseFlap { x, y, angle } => flap(s, x, y, angle.to_radians(), true),
        FoilEdit::Smooth { amount } => smooth(s, amount.clamp(0.0, 1.0)),
    }
}

/// Moves `from` to `to` and leaves both ends of the chord alone. A quotient of linear functions, so the nose stays round.
struct Shift(f64);

impl Shift {
    fn new(from: f64, to: Option<f64>) -> Shift {
        let Some(to) = to else { return Shift(1.0) };
        let (from, to) = (from.clamp(0.01, 0.99), to.clamp(0.05, 0.95));
        Shift(from * (1.0 - to) / (to * (1.0 - from)))
    }

    fn to(&self, x: f64) -> f64 {
        x / (x + self.0 * (1.0 - x))
    }

    fn back(&self, x: f64) -> [f64; 2] {
        let d = 1.0 - x + self.0 * x;
        [self.0 * x / d, self.0 / (d * d)]
    }
}

fn reshape(s: &Shape, f: impl Fn(&MeanLine, f64, f64) -> (f64, [f64; 2], f64)) -> Shape {
    let m = s.mean();
    let points = s.points.iter().enumerate().map(|(i, &p)| {
        let [x, off, along] = m.place(p);
        // an edge closed to a point still has an upper and a lower side
        let off = if i == 0 { off.max(1e-300) } else if i + 1 == s.points.len() { off.min(-1e-300) } else { off };
        let (x, line, off) = f(m, x, off);
        lift(x, line, off, along)
    });
    let nodes = m.camber.t.iter().zip(&m.half.y).map(|(&x, &t)| f(m, x, t));
    let (mut x, mut camber, mut half) = (vec![], vec![], vec![]);
    for (at, line, t) in nodes {
        x.push(at);
        camber.push(line[0]);
        half.push(t);
    }
    let guess = MeanLine { camber: Akima::new(x.clone(), camber), half: Akima::new(x, half) };
    Shape { guess: Some(Box::new(guess)), ..Shape::new(points.collect()) }
}

fn blend(a: &Shape, b: &Shape, t: f64) -> Vec<[f64; 2]> {
    let (p, q) = (a.outline(), b.outline());
    let ends = [p.curve.end(), q.curve.end()];
    a.points.iter().zip(p.curve.s()).map(|(pa, &s)| {
        let at = if s <= p.nose { s / p.nose * q.nose } else { q.nose + (s - p.nose) / (ends[0] - p.nose) * (ends[1] - q.nose) };
        let pb = q.curve.point(at);
        [pa[0] + t * (pb[0] - pa[0]), pa[1] + t * (pb[1] - pa[1])]
    })
    .collect()
}

/// Smoothing spline with a penalty on the third derivative of y over the angle of x = (1 - cos a) / 2, in which a round nose is a straight line.
fn smooth(s: &Shape, amount: f64) -> Shape {
    if amount == 0.0 {
        return s.clone();
    }
    const SPREAD: f64 = 0.1;
    let o = s.outline();
    let (p, n) = (&s.points, s.points.len());
    let (nose, tail) = (o.curve.point(o.nose)[0], 0.5 * (p[0][0] + p[n - 1][0]));
    let mut a: Vec<f64> = p
        .iter()
        .zip(o.curve.s())
        .map(|(p, &at)| (1.0 - 2.0 * (p[0] - nose) / (tail - nose)).clamp(-1.0, 1.0).acos() * if at < o.nose { -1.0 } else { 1.0 })
        .collect();
    for i in 1..n {
        a[i] = a[i].max(a[i - 1] + 4e-3);
    }
    let mut band = vec![[0.0; 4]; n];
    let mut y = vec![0.0; n];
    for i in 0..n {
        let pinned = i == 0 || i == n - 1 || o.corners.contains(&o.curve.s()[i]);
        let w = 0.5 * (a[(i + 1).min(n - 1)] - a[i.saturating_sub(1)]) * if pinned { 1e6 } else { 1.0 };
        band[i][0] = w;
        y[i] = w * p[i][1];
    }
    let stiff = (SPREAD * amount).powi(6);
    for i in 0..n - 3 {
        if (i + 1..i + 3).any(|k| o.corners.contains(&o.curve.s()[k])) {
            continue;
        }
        let d: [f64; 4] = std::array::from_fn(|j| 6.0 / (0..4).filter(|&k| k != j).map(|k| a[i + j] - a[i + k]).product::<f64>());
        let w = stiff * (a[i + 3] - a[i]) / 3.0;
        for j in 0..4 {
            for k in 0..=j {
                band[i + j][j - k] += w * d[j] * d[k];
            }
        }
    }
    solve_band(&mut band, &mut y);
    Shape::new(p.iter().zip(y).map(|(p, y)| [p[0], y]).collect())
}

/// Cholesky of a symmetric matrix with three side diagonals, `a[i][k]` is the entry (i, i - k).
fn solve_band(a: &mut [[f64; 4]], b: &mut [f64]) {
    let n = b.len();
    for i in 0..n {
        for k in (0..=i.min(3)).rev() {
            let mut v = a[i][k];
            for q in k + 1..=i.min(3) {
                v -= a[i][q] * a[i - k][q - k];
            }
            a[i][k] = if k == 0 { v.sqrt() } else { v / a[i - k][0] };
        }
        for q in 1..=i.min(3) {
            b[i] -= a[i][q] * b[i - q];
        }
        b[i] /= a[i][0];
    }
    for i in (0..n).rev() {
        for q in 1..=3.min(n - 1 - i) {
            b[i] -= a[i + q][q] * b[i + q];
        }
        b[i] /= a[i][0];
    }
}

fn turn(p: [f64; 2], about: [f64; 2], a: f64) -> [f64; 2] {
    let (sin, cos) = a.sin_cos();
    let d = [p[0] - about[0], p[1] - about[1]];
    [about[0] + cos * d[0] - sin * d[1], about[1] + sin * d[0] + cos * d[1]]
}

struct Joint {
    fixed: f64,
    fill: Vec<[f64; 2]>,
    turned: f64,
}

pub fn flap(s: &Shape, x: f64, y: f64, angle: f64, nose: bool) -> Shape {
    if angle == 0.0 {
        return s.clone();
    }
    let o = s.outline();
    let x = x.clamp(0.01, 0.99);
    let (u, l) = (o.find(x, true), o.find(x, false));
    let (pu, pl) = (o.curve.point(u), o.curve.point(l));
    let hinge = [x, pl[1] + y.clamp(0.0, 1.0) * (pu[1] - pl[1])];
    let by = if nose { angle } else { -angle };
    let upper = joint(&o.curve, u, hinge, by, if nose { 1.0 } else { -1.0 }, [0.0, o.nose]);
    let lower = joint(&o.curve, l, hinge, by, if nose { -1.0 } else { 1.0 }, [o.nose, o.curve.end()]);

    let ss = o.curve.s();
    let moved = |p: [f64; 2]| turn(p, hinge, by);
    let part = |a: f64, b: f64| ss.iter().zip(&s.points).filter(move |(t, _)| **t > a + 1e-9 && **t < b - 1e-9).map(|(_, p)| *p);
    let (inner, outer) = ([upper.turned, lower.turned], [upper.fixed, lower.fixed]);
    let mut p = Vec::with_capacity(s.points.len() + 24);
    let far = 1e9;
    if nose {
        p.extend(part(-far, outer[0]));
        p.push(o.curve.point(outer[0]));
        p.extend(upper.fill);
        p.push(moved(o.curve.point(inner[0])));
        p.extend(part(inner[0], inner[1]).map(moved));
        p.push(moved(o.curve.point(inner[1])));
        p.extend(lower.fill.into_iter().rev());
        p.push(o.curve.point(outer[1]));
        p.extend(part(outer[1], far));
    } else {
        p.extend(part(-far, inner[0]).map(moved));
        p.push(moved(o.curve.point(inner[0])));
        p.extend(upper.fill.into_iter().rev());
        p.push(o.curve.point(outer[0]));
        p.extend(part(outer[0], outer[1]));
        p.push(o.curve.point(outer[1]));
        p.extend(lower.fill);
        p.push(moved(o.curve.point(inner[1])));
        p.extend(part(inner[1], far).map(moved));
    }
    p.dedup_by(|b, a| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-7);
    Shape::new(p)
}

fn joint(c: &Curve, start: f64, hinge: [f64; 2], by: f64, away: f64, [lo, hi]: [f64; 2]) -> Joint {
    let mut foot = start;
    for _ in 0..30 {
        let [p, d, e] = c.at(foot);
        let r = [p[0] - hinge[0], p[1] - hinge[1]];
        let g = r[0] * d[0] + r[1] * d[1];
        let h = d[0] * d[0] + d[1] * d[1] + r[0] * e[0] + r[1] * e[1];
        let step = -g / if h > 0.1 { h } else { 1.0 };
        foot = (foot + step.clamp(-0.02, 0.02)).clamp(lo, hi);
        if step.abs() < 1e-14 {
            break;
        }
    }
    let [q, d, _] = c.at(foot);
    let r = [q[0] - hinge[0], q[1] - hinge[1]];
    let radius = r[0].hypot(r[1]);
    let plain = Joint { fixed: foot, fill: vec![], turned: foot };
    if radius < 1e-5 {
        return plain;
    }
    let moved = turn(q, hinge, by);
    let opens = ((moved[0] - q[0]) * d[0] + (moved[1] - q[1]) * d[1]) * away > 0.0;
    if opens {
        let n = (by.abs() / 0.07).ceil() as usize;
        return Joint { fill: (1..n).map(|k| turn(q, hinge, by * k as f64 / n as f64)).collect(), ..plain };
    }
    // the turned part dips into the fixed one, both end where they cross
    let reach = radius * (0.5 * by).tan().abs();
    let (mut a, mut b) = (foot - away * reach, foot + away * reach);
    for _ in 0..40 {
        let ([p, dp, _], [q, dq, _]) = (c.at(a), c.at(b));
        let (q, dq) = (turn(q, hinge, by), turn(dq, [0.0; 2], by));
        let f = [p[0] - q[0], p[1] - q[1]];
        let det = dq[0] * dp[1] - dp[0] * dq[1];
        let (da, db) = ((f[0] * dq[1] - f[1] * dq[0]) / det, (f[0] * dp[1] - f[1] * dp[0]) / det);
        if !(da.is_finite() && db.is_finite()) {
            return plain;
        }
        a = (a + da.clamp(-0.05, 0.05)).clamp(lo, hi);
        b = (b + db.clamp(-0.05, 0.05)).clamp(lo, hi);
        if da.abs() + db.abs() < 1e-13 {
            return if (foot - a) * away > 0.0 && (b - foot) * away > 0.0 { Joint { fixed: a, fill: vec![], turned: b } } else { plain };
        }
    }
    plain
}
