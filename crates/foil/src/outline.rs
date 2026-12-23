use num::spline::{Akima, Curve, End, root};

#[derive(Clone, Debug)]
pub struct Outline {
    pub curve: Curve,
    pub nose: f64,
    pub corners: Vec<f64>,
    split: usize,
    /// x falls all the way to the nose on the upper side, rises all the way on the lower one
    even: [bool; 2],
}

fn turning(p: &[[f64; 2]], i: usize) -> f64 {
    let (a, b) = ([p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]], [p[i + 1][0] - p[i][0], p[i + 1][1] - p[i][1]]);
    (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
}

fn corners(p: &[[f64; 2]], nose: usize) -> Vec<usize> {
    const TURN: f64 = 0.1;
    (2..p.len() - 2)
        .filter(|&i| {
            let t = turning(p, i).abs();
            t > TURN && (p[i][0] - p[nose][0]).hypot(p[i][1] - p[nose][1]) > 0.05 && t > 3.0 * turning(p, i - 1).abs().max(turning(p, i + 1).abs())
        })
        .collect()
}

impl Outline {
    pub fn new(points: &[[f64; 2]]) -> Outline {
        let last = points.len() - 1;
        let tail = [0.5 * (points[0][0] + points[last][0]), 0.5 * (points[0][1] + points[last][1])];
        let far = |p: &[f64; 2]| (p[0] - tail[0]).hypot(p[1] - tail[1]);
        let i = (1..last).max_by(|&a, &b| far(&points[a]).total_cmp(&far(&points[b]))).unwrap();
        let breaks = corners(points, i);
        let curve = Curve::new(points, &breaks, End::NotAKnot);
        let s = curve.s();
        let nose = root(s[i - 1], s[i + 1], |s| {
            let [p, d, e] = curve.at(s);
            let r = [p[0] - tail[0], p[1] - tail[1]];
            [r[0] * d[0] + r[1] * d[1], d[0] * d[0] + d[1] * d[1] + r[0] * e[0] + r[1] * e[1]]
        });
        let corners = breaks.iter().map(|&i| s[i]).collect();
        let split = curve.x.interval(nose);
        let xs = &curve.x.y;
        let even = [xs[..=split].is_sorted_by(|a, b| a >= b), xs[split + 1..].is_sorted()];
        Outline { nose, corners, split, even, curve }
    }

    pub fn upper(&self, x: f64) -> [f64; 2] {
        self.curve.point(self.find(x, true))
    }

    pub fn lower(&self, x: f64) -> [f64; 2] {
        self.curve.point(self.find(x, false))
    }

    fn side(&self, x: f64, upper: bool, hint: &mut f64) -> ([f64; 2], f64) {
        *hint = self.near(x, upper, *hint).unwrap_or_else(|| self.find(x, upper));
        let [p, d, _] = self.curve.at(*hint);
        (p, d[1] / d[0])
    }

    fn near(&self, x: f64, upper: bool, mut s: f64) -> Option<f64> {
        let (from, to) = if upper { (0.0, self.nose) } else { (self.nose, self.curve.end()) };
        if !self.even[!upper as usize] {
            return None;
        }
        for _ in 0..4 {
            if !(s > from && s < to) {
                return None;
            }
            let [v, d, _] = self.curve.x.at(s);
            let step = (v - x) / d;
            s -= step;
            // Newton squares the error, this was the last step that shows
            if step.abs() < 1e-7 {
                return Some(s);
            }
        }
        None
    }

    pub fn find(&self, x: f64, upper: bool) -> f64 {
        let (s, xs) = (self.curve.s(), &self.curve.x.y);
        let n = s.len();
        if x >= if upper { xs[0] } else { xs[n - 1] } {
            return if upper { 0.0 } else { s[n - 1] };
        }
        let split = self.split;
        let i = if upper {
            let side = &xs[1..=split];
            if self.even[0] { side.partition_point(|&v| v > x) } else { side.iter().position(|&v| v <= x).unwrap_or(split) }
        } else {
            let side = &xs[split + 1..n - 1];
            let below = if self.even[1] { side.partition_point(|&v| v <= x) } else { side.iter().rposition(|&v| v <= x).map_or(0, |k| k + 1) };
            split + below
        };
        let (mut a, mut b) = (s[i], s[i + 1]);
        if i == split {
            if upper { b = self.nose } else { a = self.nose }
            if x <= self.curve.point(self.nose)[0] {
                return self.nose;
            }
        }
        root(a, b, |t| {
            let [v, d, _] = self.curve.x.on(i, t);
            [v - x, d]
        })
    }

    pub fn distance(&self, p: [f64; 2]) -> f64 {
        let off = |s: f64| {
            let q = self.curve.point(s);
            (q[0] - p[0]).hypot(q[1] - p[1])
        };
        // a thin trailing edge has the other surface close by, so look for the chord, not for the node
        let (s, x, y) = (self.curve.s(), &self.curve.x.y, &self.curve.y.y);
        let chord = |i: usize| {
            let (d, r) = ([x[i + 1] - x[i], y[i + 1] - y[i]], [p[0] - x[i], p[1] - y[i]]);
            let t = ((r[0] * d[0] + r[1] * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
            (r[0] - t * d[0]).hypot(r[1] - t * d[1])
        };
        let i = (0..s.len() - 1).min_by(|&a, &b| chord(a).total_cmp(&chord(b))).unwrap();
        let (mut a, mut b) = (s[i.saturating_sub(1)], s[(i + 2).min(s.len() - 1)]);
        while b - a > 1e-7 {
            let (u, v) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if off(u) < off(v) { b = v } else { a = u }
        }
        off(0.5 * (a + b))
    }

    pub fn gap(&self) -> f64 {
        let (a, b) = (self.curve.point(0.0), self.curve.point(self.curve.end()));
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    pub fn trailing_angle(&self) -> f64 {
        let (a, b) = (self.curve.at(0.0)[1], self.curve.at(self.curve.end())[1]);
        // the upper side runs away from the trailing edge, the lower one towards it
        (a[0] * -b[1] + a[1] * b[0]).atan2(-(a[0] * b[0] + a[1] * b[1])).abs()
    }

    pub fn area(&self) -> f64 {
        let end = self.curve.end();
        let (a, b) = (self.curve.point(end), self.curve.point(0.0));
        let closing = a[0] * b[1] - a[1] * b[0];
        0.5 * (self.curve.integrate(0.0, end, |[p, d, _]| p[0] * d[1] - p[1] * d[0]) + closing)
    }
}

#[derive(Clone, Debug)]
pub struct MeanLine {
    pub camber: Akima,
    pub half: Akima,
}

const STATIONS: usize = 64;

impl MeanLine {
    pub fn new(o: &Outline, guess: Option<&MeanLine>) -> MeanLine {
        const N: usize = STATIONS;
        let nose = o.curve.point(o.nose)[0];
        let (a, b) = (o.curve.point(0.0), o.curve.point(o.curve.end()));
        let tail = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        let radius = (1.0 / o.curve.curvature(o.nose).abs()).clamp(0.002, 0.1);
        let from = nose + 0.3 * radius;
        let x: Vec<f64> = (0..N)
            .map(|k| {
                let u = k as f64 / (N - 1) as f64;
                from + (tail[0] - from) * (0.4 * u + 0.3 * (1.0 - (std::f64::consts::PI * u).cos()))
            })
            .collect();
        let stencil = |a: f64, b: f64, c: f64| {
            let (p, q) = (b - a, c - b);
            [-q / (p * (p + q)), (q - p) / (p * q), p / (q * (p + q))]
        };
        let j = x.partition_point(|&v| v < x[0] + 3.0 * radius).clamp(1, N / 2 - 1);
        let wide = {
            let (p, q) = (x[j] - x[0], x[2 * j] - x[0]);
            [-(p + q) / (p * q), q / (p * (q - p)), -p / (q * (q - p))]
        };

        let (mut y, mut half) = (vec![0.0; N], vec![0.0; N]);
        for k in 0..N {
            (y[k], half[k]) = if let Some(g) = guess {
                (g.camber.at(x[k])[0], g.half.at(x[k])[0])
            } else {
                let (u, v) = (o.upper(x[k])[1], o.lower(x[k])[1]);
                (0.5 * (u + v), 0.5 * (u - v))
            };
        }
        y[N - 1] = tail[1];
        half[N - 1] = 0.5 * o.gap();
        let (first, room) = (y.clone(), half.clone());
        let mut before = f64::MAX;
        let mut hints = [[f64::NAN; 2]; N];
        for _ in 0..8 {
            // y is the middle of the two surfaces along the normal, which depends on the slope: y + g y' = r, solved by Newton.
            // g is about the nose radius at the front, so errors there die out within a few radii going back.
            let (mut up, mut rhs) = ([0.0; N], [0.0; N]);
            let mut change = 0.0_f64;
            for k in 0..N - 1 {
                let (w, m) = if k == 0 {
                    (wide, wide[0] * y[0] + wide[1] * y[j] + wide[2] * y[2 * j])
                } else {
                    let w = stencil(x[k - 1], x[k], x[k + 1]);
                    (w, w[0] * y[k - 1] + w[1] * y[k] + w[2] * y[k + 1])
                };
                let l = (1.0 + m * m).sqrt();
                let d = half[k] * m / l;
                let ((u, du), (v, dv)) = (o.side(x[k] - d, true, &mut hints[k][0]), o.side(x[k] + d, false, &mut hints[k][1]));
                half[k] = 0.5 * ((u[1] - v[1]) + (v[0] - u[0]) * m) / l;
                let g = 0.5 * half[k] / l.powi(3) * (du - dv).clamp(-20.0, 20.0);
                let r = 0.5 * (u[1] + v[1]) + g * m;
                if k == 0 {
                    let g = g.clamp(0.0, 1.5 * radius);
                    let r = 0.5 * (u[1] + v[1]) + g * m;
                    rhs[0] = (r - g * (w[1] * y[j] + w[2] * y[2 * j])) / (1.0 + g * w[0]);
                } else {
                    let (lo, mid, hi) = (g * w[0], 1.0 + g * w[1], g * w[2]);
                    let piv = mid - lo * up[k - 1];
                    up[k] = hi / piv;
                    rhs[k] = (r - lo * rhs[k - 1]) / piv;
                }
            }
            let mut next = tail[1];
            let mut step = [0.0; N];
            for k in (0..N - 1).rev() {
                next = rhs[k] - up[k] * next;
                step[k] = next - y[k];
                change = change.max(step[k].abs());
            }
            // coarse and dented noses make it swing
            let damp = if change > 0.5 * before { 0.5 } else { 1.0 };
            before = change;
            for k in 0..N - 1 {
                let r = 0.8 * room[k].abs();
                y[k] = (y[k] + damp * step[k]).clamp(first[k] - r, first[k] + r);
            }
            if change < 1e-5 {
                break;
            }
        }
        MeanLine { camber: Akima::new(x.clone(), y), half: Akima::new(x, half) }
    }

    pub fn half_max(&self) -> [f64; 2] {
        largest(&self.half)
    }

    pub fn camber_max(&self) -> [f64; 2] {
        largest(&self.camber)
    }

    pub fn place(&self, p: [f64; 2]) -> [f64; 3] {
        let mut x = p[0];
        let mut left = 0.0;
        for _ in 0..12 {
            let [c, m] = self.camber.at(x);
            let l = (1.0 + m * m).sqrt();
            left = ((p[0] - x) + (p[1] - c) * m) / l;
            if left.abs() < 1e-13 {
                break;
            }
            x += left / l;
        }
        let [c, m] = self.camber.at(x);
        let l = (1.0 + m * m).sqrt();
        left = if left.abs() < 1e-13 { left } else { ((p[0] - x) + (p[1] - c) * m) / l };
        [x, ((p[1] - c) - (p[0] - x) * m) / l, left]
    }
}

pub fn lift(x: f64, [c, m]: [f64; 2], off: f64, along: f64) -> [f64; 2] {
    let l = (1.0 + m * m).sqrt();
    [x + (along - off * m) / l, c + (off + along * m) / l]
}

fn largest(f: &Akima) -> [f64; 2] {
    let n = f.t.len();
    let i = (0..n).max_by(|&a, &b| f.y[a].abs().total_cmp(&f.y[b].abs())).unwrap();
    let mut best = [f.y[i], f.t[i]];
    for k in i.saturating_sub(1)..(i + 1).min(n - 1) {
        // the cubic of the interval has its extremum where the slope, a parabola, is zero
        let (h, a, b) = (f.t[k + 1] - f.t[k], f.slope[k], f.slope[k + 1]);
        let d = (f.y[k + 1] - f.y[k]) / h;
        let (p, q) = (3.0 * d - 2.0 * a - b, 3.0 * (a + b - 2.0 * d));
        let w = (p * p - q * a).sqrt();
        for u in [-a / (p + w), -a / (p - w)] {
            if u > 0.0 && u < 1.0 {
                let t = f.t[k] + u * h;
                let v = f.at(t)[0];
                if v.abs() > best[0].abs() {
                    best = [v, t];
                }
            }
        }
    }
    best
}
