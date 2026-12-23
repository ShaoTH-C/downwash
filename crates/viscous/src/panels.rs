//! Linear-vorticity panels with a stream function, the wake behind them and the influence of sources on the edge speed.
//! Nodes run from the lower trailing edge around the nose to the upper one, as in mfoil.

use std::f64::consts::PI;

use crate::dense::Lu;

pub type Vec2 = [f64; 2];

const TAU: f64 = 2.0 * PI;
const NEAR: f64 = 1e-9;

fn sub(a: Vec2, b: Vec2) -> Vec2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: Vec2, b: Vec2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit(a: Vec2) -> Vec2 {
    let l = a[0].hypot(a[1]);
    [a[0] / l, a[1] / l]
}

fn along(p: Vec2, t: Vec2, l: f64) -> Vec2 {
    [p[0] + l * t[0], p[1] + l * t[1]]
}

fn log(r2: f64) -> f64 {
    if r2 < NEAR * NEAR { 0.0 } else { 0.5 * r2.ln() }
}

#[derive(Clone, Copy)]
struct Panel {
    from: Vec2,
    t: Vec2,
    d: f64,
}

struct View {
    x: f64,
    z: f64,
    r1: f64,
    r2: f64,
    a1: f64,
    a2: f64,
}

impl Panel {
    fn new(a: Vec2, b: Vec2) -> Panel {
        let v = sub(b, a);
        let d = v[0].hypot(v[1]);
        Panel { from: a, t: [v[0] / d, v[1] / d], d }
    }

    fn view(&self, p: Vec2) -> View {
        let v = sub(p, self.from);
        let x = dot(v, self.t);
        let z = v[1] * self.t[0] - v[0] * self.t[1];
        let e = x - self.d;
        View { x, z, r1: x * x + z * z, r2: e * e + z * z, a1: z.atan2(x), a2: z.atan2(e) }
    }

    fn turn(&self, u: f64, w: f64) -> Vec2 {
        [u * self.t[0] - w * self.t[1], u * self.t[1] + w * self.t[0]]
    }

    fn vortex_stream(&self, p: Vec2) -> [f64; 2] {
        let v = self.view(p);
        let (l1, l2, d) = (log(v.r1), log(v.r2), self.d);
        let p1 = (v.z * (v.a2 - v.a1) - d + v.x * l1 - (v.x - d) * l2) / TAU;
        let p2 = v.x * p1 + (0.5 * v.r2 * l2 - 0.5 * v.r1 * l1 - v.r2 / 4.0 + v.r1 / 4.0) / TAU;
        [p1 - p2 / d, p2 / d]
    }

    fn vortex_velocity(&self, p: Vec2) -> [Vec2; 2] {
        let v = self.view(p);
        let l = 0.5 * (v.r1 / v.r2).ln();
        let (turn, d) = (v.a2 - v.a1, self.d);
        let u2 = -(v.z * l - v.x * turn) / (TAU * d);
        let w2 = -(v.x * l - d + v.z * turn) / (TAU * d);
        [self.turn(turn / TAU - u2, -l / TAU - w2), self.turn(u2, w2)]
    }

    fn cut(v: &View) -> [f64; 4] {
        if v.r2 < NEAR * NEAR {
            [log(v.r1), 0.0, 0.0, 0.0]
        } else if v.r1 < NEAR * NEAR {
            [0.0, log(v.r2), PI, PI]
        } else {
            [log(v.r1), log(v.r2), v.a1, v.a2]
        }
    }

    fn source_stream(&self, p: Vec2) -> f64 {
        let v = self.view(p);
        let [l1, l2, a1, a2] = Self::cut(&v);
        let s = (v.x * (a1 - a2) + self.d * a2 + v.z * (l1 - l2)) / TAU;
        if a1 + a2 > PI { s - 0.25 * self.d } else { s + 0.75 * self.d }
    }

    fn source_velocity(&self, p: Vec2) -> Vec2 {
        let v = self.view(p);
        let [l1, l2, a1, a2] = Self::cut(&v);
        self.turn((l1 - l2) / TAU, (a2 - a1) / TAU)
    }

    fn linear_source_stream(&self, p: Vec2) -> [f64; 2] {
        let mut v = self.view(p);
        for a in [&mut v.a1, &mut v.a2] {
            if *a < 0.0 {
                *a += TAU;
            }
        }
        let [l1, l2, a1, a2] = Self::cut(&v);
        let d = self.d;
        let p1 = (v.x * (a1 - a2) + a2 * d + v.z * (l1 - l2)) / TAU;
        let p2 = v.x * p1 + (0.5 * v.r2 * a2 - 0.5 * v.r1 * a1 - 0.5 * v.z * d) / TAU;
        [p1 - p2 / d, p2 / d]
    }

    fn linear_source_speed(&self, p: Vec2, dir: Vec2) -> [f64; 2] {
        let v = self.view(p);
        let l = 0.5 * (v.r1 / v.r2).ln();
        let (turn, d) = (v.a2 - v.a1, self.d);
        let u2 = (v.x * l - d + v.z * turn) / (TAU * d);
        let w2 = (v.x * turn - v.z * l) / (TAU * d);
        [dot(self.turn(l / TAU - u2, turn / TAU - w2), dir), dot(self.turn(u2, w2), dir)]
    }
}

/// The open trailing edge: a panel with a source and a vortex that close the flow.
#[derive(Clone, Copy)]
pub struct Tail {
    pub gap: f64,
    pub slope: f64,
    source: f64,
    vortex: f64,
    panel: Option<Panel>,
}

impl Tail {
    fn new(nodes: &[Vec2]) -> Tail {
        let n = nodes.len();
        let t1 = unit(sub(nodes[0], nodes[1]));
        let t2 = unit(sub(nodes[n - 1], nodes[n - 2]));
        let t = unit([t1[0] + t2[0], t1[1] + t2[1]]);
        let s = sub(nodes[n - 1], nodes[0]);
        let gap = t[0] * s[1] - t[1] * s[0];
        let slope = t1[0] * t2[1] - t2[0] * t1[1];
        if s[0].hypot(s[1]) < 1e-10 {
            return Tail { gap: 0.0, slope, source: 0.0, vortex: 0.0, panel: None };
        }
        let p = unit(s);
        Tail { gap, slope, source: 0.5 * (t[0] * p[1] - t[1] * p[0]).abs(), vortex: 0.5 * dot(t, p), panel: Some(Panel::new(nodes[n - 1], nodes[0])) }
    }

    /// Weight of the last node's vorticity in the stream function, the first node has the opposite one.
    fn stream(&self, p: Vec2) -> f64 {
        self.panel.map_or(0.0, |q| {
            let [a, b] = q.vortex_stream(p);
            self.source * q.source_stream(p) - self.vortex * (a + b)
        })
    }

    fn velocity(&self, p: Vec2) -> Vec2 {
        self.panel.map_or([0.0; 2], |q| {
            let ([a, b], s) = (q.vortex_velocity(p), q.source_velocity(p));
            std::array::from_fn(|k| self.source * s[k] - self.vortex * (a[k] + b[k]))
        })
    }
}

pub struct Body {
    pub nodes: Vec<Vec2>,
    pub arc: Vec<f64>,
    pub tail: Tail,
    /// vorticity per node, equal to the surface speed, for unit streams along x and y
    pub gamma: [Vec<f64>; 2],
    panels: Vec<Panel>,
    lu: Lu,
}

#[derive(Clone)]
pub struct Wake {
    pub nodes: Vec<Vec2>,
    pub tangents: Vec<Vec2>,
    pub arc: Vec<f64>,
    pub speed: [Vec<f64>; 2],
}

fn spaced(first: f64, length: f64, n: usize) -> Vec<f64> {
    let m = (n - 1) as f64;
    let d = length / first;
    let (a, b, c) = (m * (m - 1.0) * (m - 2.0) / 6.0, m * (m - 1.0) / 2.0, m - d);
    let mut r = 1.0 + (-b + (b * b - 4.0 * a * c).max(0.0).sqrt()) / (2.0 * a);
    for _ in 0..10 {
        let step = (r.powf(m) - 1.0 - d * (r - 1.0)) / (m * r.powf(m - 1.0) - d);
        if step.abs() < 1e-6 {
            break;
        }
        r -= step;
    }
    let mut x = 0.0;
    let mut out = vec![0.0];
    for i in 0..n - 1 {
        x += first * r.powi(i as i32);
        out.push(x);
    }
    out
}

/// Curvature at a node, positive to the left.
pub fn turning(nodes: &[Vec2], i: usize) -> f64 {
    if i == 0 || i + 1 == nodes.len() {
        return 0.0;
    }
    let (a, b) = (sub(nodes[i], nodes[i - 1]), sub(nodes[i + 1], nodes[i]));
    2.0 * (a[0] * b[1] - a[1] * b[0]).atan2(dot(a, b)) / (a[0].hypot(a[1]) + b[0].hypot(b[1]))
}

/// Arc length along the nodes, each chord lengthened by the curvature at its ends.
fn arc_length(nodes: &[Vec2]) -> Vec<f64> {
    let n = nodes.len();
    let mut s = 0.0;
    let mut out = vec![0.0];
    for i in 1..n {
        let e = sub(nodes[i], nodes[i - 1]);
        let d = e[0].hypot(e[1]);
        let k = 0.5 * (turning(nodes, i - 1) + turning(nodes, i));
        s += d * (1.0 + (k * d).powi(2) / 24.0);
        out.push(s);
    }
    out
}

impl Body {
    pub fn new(nodes: Vec<Vec2>, arc: Option<Vec<f64>>) -> Option<Body> {
        let n = nodes.len();
        let tail = Tail::new(&nodes);
        let panels: Vec<Panel> = nodes.windows(2).map(|w| Panel::new(w[0], w[1])).collect();
        let m = n + 1;
        let mut a = vec![0.0; m * m];
        for (i, &p) in nodes.iter().enumerate() {
            let row = &mut a[i * m..(i + 1) * m];
            for (j, q) in panels.iter().enumerate() {
                let [f, g] = q.vortex_stream(p);
                row[j] += f;
                row[j + 1] += g;
            }
            row[n] = -1.0;
            let t = tail.stream(p);
            row[0] -= t;
            row[n - 1] += t;
        }
        if tail.panel.is_none() {
            let row = &mut a[(n - 1) * m..n * m];
            row.fill(0.0);
            for (j, v) in [(0, 1.0), (1, -2.0), (2, 1.0), (n - 3, -1.0), (n - 2, 2.0), (n - 1, -1.0)] {
                row[j] = v;
            }
        }
        a[n * m] = 1.0;
        a[n * m + n - 1] = 1.0;
        let lu = Lu::new(a, m)?;
        let arc = arc.unwrap_or_else(|| arc_length(&nodes));
        let mut body = Body { arc, tail, gamma: [vec![], vec![]], panels, lu, nodes };
        let onset = body.nodes.iter().flat_map(|p| [p[1], -p[0]]).collect();
        let both = body.answers(onset, 2);
        body.gamma = [0, 1].map(|k| both.iter().skip(k).step_by(2).copied().collect());
        Some(body)
    }

    /// Speed along the outline, positive towards the upper trailing edge.
    pub fn speed(&self, alpha: f64) -> Vec<f64> {
        let (sin, cos) = alpha.sin_cos();
        self.gamma[0].iter().zip(&self.gamma[1]).map(|(x, y)| cos * x + sin * y).collect()
    }

    fn velocity_rows(&self, p: Vec2) -> [Vec<f64>; 2] {
        let n = self.nodes.len();
        let mut rows = [vec![0.0; n], vec![0.0; n]];
        for (j, q) in self.panels.iter().enumerate() {
            let [a, b] = q.vortex_velocity(p);
            for k in 0..2 {
                rows[k][j] += a[k];
                rows[k][j + 1] += b[k];
            }
        }
        let t = self.tail.velocity(p);
        for k in 0..2 {
            rows[k][0] -= t[k];
            rows[k][n - 1] += t[k];
        }
        rows
    }

    fn velocity(&self, p: Vec2) -> [Vec2; 2] {
        let mut v = [[1.0, 0.0], [0.0, 1.0]];
        let mut add = |j: usize, a: Vec2| {
            for (v, g) in v.iter_mut().zip(&self.gamma) {
                v[0] += a[0] * g[j];
                v[1] += a[1] * g[j];
            }
        };
        for (j, q) in self.panels.iter().enumerate() {
            let [a, b] = q.vortex_velocity(p);
            add(j, a);
            add(j + 1, b);
        }
        let t = self.tail.velocity(p);
        add(0, [-t[0], -t[1]]);
        add(self.nodes.len() - 1, t);
        v
    }

    pub fn wake(&self, alpha: f64) -> Wake {
        let n = self.nodes.len();
        let count = (n as f64 / 10.0 + 10.0).ceil() as usize;
        let (sin, cos) = alpha.sin_cos();
        let s = &self.arc;
        let steps = spaced(0.5 * (s[1] - s[0] + s[n - 1] - s[n - 2]), 1.0, count);
        let (low, high) = (self.nodes[0], self.nodes[n - 1]);
        let mid = [0.5 * (low[0] + high[0]), 0.5 * (low[1] + high[1])];
        let back = {
            let t1 = unit(sub(self.nodes[0], self.nodes[1]));
            let t2 = unit(sub(high, self.nodes[n - 2]));
            unit([t1[0] + t2[0], t1[1] + t2[1]])
        };
        // just behind the trailing edge, mfoil uses 1e-5 of the gap
        let across = [high[1] - low[1], low[0] - high[0]];
        let start = if self.tail.panel.is_none() { along(mid, back, 1e-8) } else { along(mid, across, 1e-5) };
        let stream = |v: [Vec2; 2]| unit([cos * v[0][0] + sin * v[1][0], cos * v[0][1] + sin * v[1][1]]);
        let mut nodes = vec![start];
        let mut tangents = vec![];
        let mut speed = [vec![], vec![]];
        let mut ahead = back;
        for i in 0..count {
            let p = nodes[i];
            let here = self.velocity(p);
            let sharp_start = i == 0 && self.tail.panel.is_none();
            let t = if sharp_start || i + 1 == count { ahead } else { stream(here) };
            for k in 0..2 {
                speed[k].push(dot(here[k], t));
            }
            tangents.push(t);
            if i + 1 < count {
                let step = steps[i + 1] - steps[i];
                ahead = stream(self.velocity(along(p, t, step)));
                nodes.push(along(p, [0.5 * (t[0] + ahead[0]), 0.5 * (t[1] + ahead[1])], step));
            }
        }
        for (speed, gamma) in speed.iter_mut().zip(&self.gamma) {
            speed[0] = gamma[n - 1];
        }
        Wake { nodes, tangents, arc: steps.iter().map(|x| s[n - 1] + x).collect(), speed }
    }

    /// Change of the vorticity at every node (rows) with a source on every panel (columns).
    pub fn foil_sources(&self) -> Vec<f64> {
        let n = self.nodes.len();
        let stream = self.nodes.iter().flat_map(|&p| self.panels.iter().map(move |q| q.source_stream(p))).collect();
        self.answers(stream, n - 1)
    }

    fn answers(&self, mut stream: Vec<f64>, m: usize) -> Vec<f64> {
        let n = self.nodes.len();
        stream.iter_mut().for_each(|v| *v = -*v);
        if self.tail.panel.is_none() {
            stream[(n - 1) * m..].fill(0.0);
        }
        stream.resize((n + 1) * m, 0.0);
        let mut out = self.lu.solve_columns(&stream, m);
        out.truncate(n * m);
        out
    }

    /// Change of the speed at every node of the outline and the wake (rows) with the source on every panel (columns).
    /// Sources are constant on the outline and linear between the middles of the wake panels.
    pub fn source_speed(&self, foil: &[f64], wake: &Wake) -> Vec<f64> {
        let (n, w) = (self.nodes.len(), wake.nodes.len());
        let cols = n + w - 2;
        let mut out = vec![0.0; (n + w) * cols];
        for i in 0..n {
            out[i * cols..i * cols + n - 1].copy_from_slice(&foil[i * (n - 1)..(i + 1) * (n - 1)]);
        }
        let mid: Vec<Vec2> = wake.nodes.windows(2).map(|p| [0.5 * (p[0][0] + p[1][0]), 0.5 * (p[0][1] + p[1][1])]).collect();
        let beyond = |p: Vec2, q: Vec2| [2.0 * p[0] - q[0], 2.0 * p[1] - q[1]];
        let halves: Vec<[Panel; 2]> = (0..w - 1)
            .map(|j| {
                let end = wake.nodes[j + 1];
                [Panel::new(wake.nodes[j], mid[j]), Panel::new(mid[j], if j == w - 2 { beyond(end, mid[j]) } else { end })]
            })
            .collect();

        let mut stream = vec![0.0; n * (w - 1)];
        for (&p, row) in self.nodes.iter().zip(stream.chunks_exact_mut(w - 1)) {
            for (j, [left, right]) in halves.iter().enumerate() {
                let ([a, b], [c, d]) = (left.linear_source_stream(p), right.linear_source_stream(p));
                row[j] += b + c + 0.5 * d;
                if j > 0 {
                    row[j] += 0.5 * a;
                    row[j - 1] += 0.5 * a;
                }
                row[if j < w - 2 { j + 1 } else { j }] += 0.5 * d;
            }
        }
        let by_wake = self.answers(stream, w - 1);
        for (row, from) in out.chunks_exact_mut(cols).zip(by_wake.chunks_exact(w - 1)) {
            row[n - 1..].copy_from_slice(from);
        }

        let last = Panel::new(mid[w - 2], beyond(wake.nodes[w - 1], mid[w - 2]));
        for i in 0..w {
            let (above, below) = out.split_at_mut((n + i) * cols);
            let row = &mut below[..cols];
            if i == 0 {
                row.copy_from_slice(&above[(n - 1) * cols..n * cols]);
                continue;
            }
            let (p, t) = (wake.nodes[i], wake.tangents[i]);
            for (j, q) in self.panels.iter().enumerate() {
                row[j] = dot(q.source_velocity(p), t);
            }
            let [vx, vy] = self.velocity_rows(p);
            for (j, (x, y)) in vx.iter().zip(&vy).enumerate() {
                let c = x * t[0] + y * t[1];
                for (r, a) in row.iter_mut().zip(&above[j * cols..(j + 1) * cols]) {
                    *r += c * a;
                }
            }
            let [a, b] = halves[0][0].linear_source_speed(p, t);
            row[n - 1] += b;
            row[0] += a;
            row[n - 2] += a;
            for j in 1..w - 1 {
                let k = n - 1 + j;
                if i == j {
                    let l = 0.25 / PI * (halves[j - 1][1].d / halves[j][0].d).ln();
                    row[k - 1] += l + 0.5 / PI;
                    row[k] += l - 0.5 / PI;
                } else {
                    let [a, b] = halves[j - 1][1].linear_source_speed(p, t);
                    let [c, d] = halves[j][0].linear_source_speed(p, t);
                    row[k - 1] += a + 0.5 * b;
                    row[k] += 0.5 * c + d;
                }
            }
            if i < w - 1 {
                row[cols - 1] += dot(last.source_velocity(p), t);
            }
        }
        out
    }
}
