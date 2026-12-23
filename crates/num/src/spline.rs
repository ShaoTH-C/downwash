//! Cubic splines through points, for functions and for plane curves, and cubic B-splines.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Natural,
    NotAKnot,
}

/// Piecewise cubic. The second derivative is stored per interval, so it may jump at a break.
#[derive(Clone, Debug)]
pub struct Spline {
    pub t: Vec<f64>,
    pub y: Vec<f64>,
    bend: Vec<[f64; 2]>,
}

impl Spline {
    pub fn new(t: &[f64], y: &[f64], end: End) -> Spline {
        Spline::with_breaks(t, y, &[], end)
    }

    pub fn with_breaks(t: &[f64], y: &[f64], breaks: &[usize], end: End) -> Spline {
        assert!(t.len() == y.len() && t.len() >= 2);
        let mut bend = Vec::with_capacity(t.len() - 1);
        let mut from = 0;
        for &to in breaks.iter().chain([&(t.len() - 1)]) {
            let m = second_derivatives(&t[from..=to], &y[from..=to], end);
            bend.extend(m.windows(2).map(|w| [w[0], w[1]]));
            from = to;
        }
        Spline { t: t.to_vec(), y: y.to_vec(), bend }
    }

    pub fn interval(&self, t: f64) -> usize {
        self.t.partition_point(|&k| k <= t).clamp(1, self.t.len() - 1) - 1
    }

    pub fn at(&self, t: f64) -> [f64; 3] {
        self.on(self.interval(t), t)
    }

    pub fn on(&self, i: usize, t: f64) -> [f64; 3] {
        let h = self.t[i + 1] - self.t[i];
        let (a, b) = ((self.t[i + 1] - t) / h, (t - self.t[i]) / h);
        let [p, q] = self.bend[i];
        [
            a * self.y[i] + b * self.y[i + 1] + ((a * a * a - a) * p + (b * b * b - b) * q) * h * h / 6.0,
            (self.y[i + 1] - self.y[i]) / h + ((1.0 - 3.0 * a * a) * p + (3.0 * b * b - 1.0) * q) * h / 6.0,
            a * p + b * q,
        ]
    }
}

fn second_derivatives(t: &[f64], y: &[f64], end: End) -> Vec<f64> {
    let n = t.len();
    let mut m = vec![0.0; n];
    if n < 3 {
        return m;
    }
    let h: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
    let d: Vec<f64> = (0..n - 1).map(|i| (y[i + 1] - y[i]) / h[i]).collect();
    let nak = end == End::NotAKnot;
    if nak && n == 3 {
        return vec![2.0 * (d[1] - d[0]) / (h[0] + h[1]); 3];
    }
    let mut upper = vec![0.0; n];
    for i in 1..n - 1 {
        let (mut lo, mut mid, mut up) = (h[i - 1], 2.0 * (h[i - 1] + h[i]), h[i]);
        if nak && i == 1 {
            let r = h[0] / h[1];
            mid += h[0] * (1.0 + r);
            up -= h[0] * r;
            lo = 0.0;
        }
        if nak && i == n - 2 {
            let r = h[i] / h[i - 1];
            mid += h[i] * (1.0 + r);
            lo -= h[i] * r;
            up = 0.0;
        }
        let w = mid - lo * upper[i - 1];
        upper[i] = up / w;
        m[i] = (6.0 * (d[i] - d[i - 1]) - lo * m[i - 1]) / w;
    }
    m[n - 1] = 0.0;
    for i in (1..n - 1).rev() {
        m[i] -= upper[i] * m[i + 1];
    }
    if nak {
        m[0] = m[1] + h[0] / h[1] * (m[1] - m[2]);
        m[n - 1] = m[n - 2] + h[n - 2] / h[n - 3] * (m[n - 2] - m[n - 3]);
    }
    m
}

#[derive(Clone, Debug)]
pub struct Curve {
    pub x: Spline,
    pub y: Spline,
}

impl Curve {
    pub fn new(points: &[[f64; 2]], breaks: &[usize], end: End) -> Curve {
        let mut s = Vec::with_capacity(points.len());
        let mut at = 0.0;
        s.push(at);
        for w in points.windows(2) {
            at += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            s.push(at);
        }
        let x: Vec<f64> = points.iter().map(|p| p[0]).collect();
        let y: Vec<f64> = points.iter().map(|p| p[1]).collect();
        Curve { x: Spline::with_breaks(&s, &x, breaks, end), y: Spline::with_breaks(&s, &y, breaks, end) }
    }

    pub fn s(&self) -> &[f64] {
        &self.x.t
    }

    pub fn end(&self) -> f64 {
        *self.x.t.last().unwrap()
    }

    pub fn point(&self, s: f64) -> [f64; 2] {
        let i = self.x.interval(s);
        [self.x.on(i, s)[0], self.y.on(i, s)[0]]
    }

    pub fn at(&self, s: f64) -> [[f64; 2]; 3] {
        self.on(self.x.interval(s), s)
    }

    pub fn on(&self, i: usize, s: f64) -> [[f64; 2]; 3] {
        let (x, y) = (self.x.on(i, s), self.y.on(i, s));
        [[x[0], y[0]], [x[1], y[1]], [x[2], y[2]]]
    }

    /// Positive where the curve turns left.
    pub fn curvature(&self, s: f64) -> f64 {
        let [_, d, e] = self.at(s);
        (d[0] * e[1] - d[1] * e[0]) / d[0].hypot(d[1]).powi(3)
    }

    pub fn length(&self, a: f64, b: f64) -> f64 {
        self.integrate(a, b, |[_, d, _]| d[0].hypot(d[1]))
    }

    pub fn integrate(&self, a: f64, b: f64, f: impl Fn([[f64; 2]; 3]) -> f64) -> f64 {
        const NODE: f64 = 0.774_596_669_241_483_4;
        let mut sum = 0.0;
        for i in self.x.interval(a)..=self.x.interval(b) {
            let (lo, hi) = (self.s()[i].max(a), self.s()[i + 1].min(b));
            let (mid, half) = (0.5 * (lo + hi), 0.5 * (hi - lo));
            sum += half / 9.0
                * (5.0 * (f(self.on(i, mid - NODE * half)) + f(self.on(i, mid + NODE * half))) + 8.0 * f(self.on(i, mid)));
        }
        sum
    }
}

pub fn root(mut a: f64, mut b: f64, f: impl Fn(f64) -> [f64; 2]) -> f64 {
    let (fa, fb) = (f(a)[0], f(b)[0]);
    let rising = fa <= fb;
    let mut t = a + (b - a) * (fa / (fa - fb)).clamp(0.05, 0.95);
    for _ in 0..60 {
        let [v, d] = f(t);
        if v == 0.0 {
            return t;
        }
        if (v > 0.0) == rising {
            b = t;
        } else {
            a = t;
        }
        let mut next = t - v / d;
        if !(next > a && next < b) {
            next = 0.5 * (a + b);
        }
        if (next - t).abs() < 1e-9 * (b - a) || (next - t).abs() < 1e-15 {
            return next;
        }
        t = next;
    }
    t
}

/// Local cubic after Akima (J. ACM 17, 1970), a kink disturbs only its neighbours.
#[derive(Clone, Debug)]
pub struct Akima {
    pub t: Vec<f64>,
    pub y: Vec<f64>,
    pub slope: Vec<f64>,
}

impl Akima {
    pub fn new(t: Vec<f64>, y: Vec<f64>) -> Akima {
        let n = t.len();
        assert!(n >= 3 && y.len() == n);
        let mut d = vec![0.0; n + 3];
        for i in 0..n - 1 {
            d[i + 2] = (y[i + 1] - y[i]) / (t[i + 1] - t[i]);
        }
        d[1] = 2.0 * d[2] - d[3];
        d[0] = 2.0 * d[1] - d[2];
        d[n + 1] = 2.0 * d[n] - d[n - 1];
        d[n + 2] = 2.0 * d[n + 1] - d[n];
        let slope = (0..n)
            .map(|i| {
                // weights of the modified form, they stay calm on straight stretches
                let a = (d[i + 3] - d[i + 2]).abs() + 0.5 * (d[i + 3] + d[i + 2]).abs();
                let b = (d[i + 1] - d[i]).abs() + 0.5 * (d[i + 1] + d[i]).abs();
                if a + b == 0.0 { 0.0 } else { (a * d[i + 1] + b * d[i + 2]) / (a + b) }
            })
            .collect();
        Akima { t, y, slope }
    }

    pub fn at(&self, t: f64) -> [f64; 2] {
        let n = self.t.len();
        if t <= self.t[0] {
            return [self.y[0] + self.slope[0] * (t - self.t[0]), self.slope[0]];
        }
        if t >= self.t[n - 1] {
            return [self.y[n - 1] + self.slope[n - 1] * (t - self.t[n - 1]), self.slope[n - 1]];
        }
        let i = self.t.partition_point(|&k| k <= t) - 1;
        let h = self.t[i + 1] - self.t[i];
        let u = (t - self.t[i]) / h;
        let d = (self.y[i + 1] - self.y[i]) / h;
        let (a, b) = (self.slope[i], self.slope[i + 1]);
        let (c2, c3) = (3.0 * d - 2.0 * a - b, a + b - 2.0 * d);
        [self.y[i] + h * u * (a + u * (c2 + u * c3)), a + u * (2.0 * c2 + 3.0 * c3 * u)]
    }
}

/// Knot `i` of 0..=spans, somewhat closer together towards the end, where sections have their second difficult place.
pub fn knot(i: usize, spans: usize) -> f64 {
    let t = i as f64 / spans as f64;
    const W: f64 = 0.6;
    (1.0 - W) * t + W * (0.5 * std::f64::consts::PI * t).sin()
}

/// The four cubic B-splines that are not zero at `u` in 0..1, for `n` control points with clamped ends:
#[allow(clippy::needless_range_loop)]
pub fn basis(n: usize, u: f64) -> (usize, [f64; 4], [f64; 4]) {
    let spans = n - 3;
    let k = 3 + (1..spans).take_while(|&i| knot(i, spans) <= u).count();
    let knot = |i: usize| knot(i.saturating_sub(3).min(spans), spans);
    let mut v = [1.0, 0.0, 0.0, 0.0];
    let mut quadratic = v;
    for degree in 1..4 {
        quadratic = v;
        let mut carry = 0.0;
        for r in 0..degree {
            let (hi, lo) = (knot(k + r + 1), knot(k + 1 + r - degree));
            let w = v[r] / (hi - lo);
            v[r] = carry + (hi - u) * w;
            carry = (u - lo) * w;
        }
        v[degree] = carry;
    }
    let mut d = [0.0; 4];
    for r in 0..3 {
        let w = 3.0 * quadratic[r] / (knot(k + r + 1) - knot(k + r - 2));
        d[r] -= w;
        d[r + 1] += w;
    }
    (k - 3, v, d)
}

pub fn bspline(control: &[[f64; 2]], u: f64) -> [[f64; 2]; 2] {
    let (first, v, d) = basis(control.len(), u);
    let mut out = [[0.0; 2]; 2];
    for r in 0..4 {
        for k in 0..2 {
            out[0][k] += v[r] * control[first + r][k];
            out[1][k] += d[r] * control[first + r][k];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_a_knot_reproduces_a_cubic() {
        let f = |t: f64| 1.0 - 2.0 * t + 0.5 * t * t - 3.0 * t * t * t;
        let t = [0.0, 0.1, 0.35, 0.5, 0.9, 1.4];
        let s = Spline::new(&t, &t.map(f), End::NotAKnot);
        for u in [0.05, 0.3, 0.77, 1.3] {
            let [v, d, e] = s.at(u);
            assert!((v - f(u)).abs() < 1e-13);
            assert!((d - (-2.0 + u - 9.0 * u * u)).abs() < 1e-12);
            assert!((e - (1.0 - 18.0 * u)).abs() < 1e-11);
        }
    }

    #[test]
    fn natural_ends_are_straight() {
        let s = Spline::new(&[0.0, 1.0, 2.0, 3.0], &[0.0, 1.0, 0.0, 2.0], End::Natural);
        assert_eq!(s.at(0.0)[2], 0.0);
        assert!(s.at(3.0)[2].abs() < 1e-14);
        assert!((s.on(0, 1.0)[1] - s.on(1, 1.0)[1]).abs() < 1e-14);
    }

    #[test]
    fn circle_has_its_length_and_curvature() {
        let p: Vec<[f64; 2]> = (0..=60).map(|i| (i as f64 / 60.0 * std::f64::consts::PI).sin_cos()).map(|(s, c)| [2.0 * c, 2.0 * s]).collect();
        let c = Curve::new(&p, &[], End::NotAKnot);
        assert!((c.length(0.0, c.end()) - 2.0 * std::f64::consts::PI).abs() < 1e-5);
        assert!((c.curvature(0.5 * c.end()) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_break_keeps_the_corner_out_of_the_sides() {
        let p = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 1.0], [2.0, 2.0]];
        let c = Curve::new(&p, &[2], End::NotAKnot);
        assert_eq!(c.point(1.5), [1.5, 0.0]);
        assert_eq!(c.point(2.5), [2.0, 0.5]);
    }

    #[test]
    fn basis_sums_to_one_and_ends_on_the_control_points() {
        for n in [4, 5, 9] {
            for u in [0.0, 0.2, 0.5, 0.99, 1.0] {
                let (_, v, d) = basis(n, u);
                assert!((v.iter().sum::<f64>() - 1.0).abs() < 1e-14);
                assert!(d.iter().sum::<f64>().abs() < 1e-12);
            }
        }
        let c = [[0.0, 0.0], [0.0, 1.0], [2.0, 1.0], [3.0, 0.5], [4.0, 0.0]];
        assert_eq!(bspline(&c, 0.0)[0], c[0]);
        assert_eq!(bspline(&c, 1.0)[0], c[4]);
        let (a, b) = (bspline(&c, 0.3 - 1e-6)[0], bspline(&c, 0.3 + 1e-6)[0]);
        assert!(((b[0] - a[0]) / 2e-6 - bspline(&c, 0.3)[1][0]).abs() < 1e-6);
    }
}
