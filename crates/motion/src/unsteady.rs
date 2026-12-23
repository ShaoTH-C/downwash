use crate::vec::*;
use lift::{Geometry, Loads, Profile, Sheet, V3, vector::unit};
use model::{Air, SurfaceRole};
use num::linalg::Lu;
use std::f64::consts::PI;

/// Vortex rings on a grid of nodes. Row by row from the nose back, columns from the left tip to the right one.
/// A positive ring lifts: its front edge runs to the right.
#[derive(Clone, Default)]
struct Grid {
    columns: usize,
    x: Vec<f64>,
    y: Vec<f64>,
    z: Vec<f64>,
    ring: Vec<f64>,
    across: Vec<f32>,
    along: Vec<f32>,
}

#[derive(Default)]
struct Scratch {
    x: Vec<f32>,
    y: Vec<f32>,
    z: Vec<f32>,
    r: Vec<f32>,
}

impl Grid {
    fn rows(&self) -> usize {
        self.x.len() / self.columns
    }

    fn node(&self, i: usize) -> V3 {
        [self.x[i], self.y[i], self.z[i]]
    }

    fn set(&mut self, i: usize, p: V3) {
        (self.x[i], self.y[i], self.z[i]) = (p[0], p[1], p[2]);
    }

    fn push(&mut self, p: V3) {
        self.x.push(p[0]);
        self.y.push(p[1]);
        self.z.push(p[2]);
    }

    fn ring_corners(&self, row: usize, j: usize) -> [V3; 4] {
        let i = row * self.columns + j;
        [i, i + 1, i + self.columns + 1, i + self.columns].map(|i| self.node(i))
    }

    fn settle(&mut self) {
        let (rows, c) = (self.rows(), self.columns);
        let n = c - 1;
        self.across.resize(rows * c, 0.0);
        self.along.resize(rows * c, 0.0);
        for k in 0..rows {
            for j in 0..c {
                let here = if k + 1 < rows && j < n { self.ring[k * n + j] } else { 0.0 };
                let ahead = if k > 0 && j < n { self.ring[(k - 1) * n + j] } else { 0.0 };
                let left = if k + 1 < rows && j > 0 { self.ring[k * n + j - 1] } else { 0.0 };
                self.across[k * c + j] = (here - ahead) as f32;
                self.along[k * c + j] = (left - here) as f32;
            }
        }
    }

    fn thinned(&self) -> Grid {
        let (c, n, last) = (self.columns, self.columns - 1, self.rows() - 1);
        let rows: Vec<usize> = (0..=last).filter(|&k| k <= NEAR || k + 1 >= last || (k - NEAR).is_multiple_of(4)).collect();
        let mut out = Grid { columns: c, ..Default::default() };
        for &k in &rows {
            (0..c).for_each(|j| out.push(self.node(k * c + j)));
        }
        for w in rows.windows(2) {
            let mean = |j: usize| (w[0]..w[1]).map(|k| self.ring[k * n + j]).sum::<f64>() / (w[1] - w[0]) as f64;
            out.ring.extend((0..n).map(mean));
        }
        out.settle();
        out
    }

    /// Velocity at `p`. `core` is a squared length.
    fn velocity(&self, p: V3, core: f64, w: &mut Scratch) -> V3 {
        let n = self.x.len();
        let c = self.columns;
        if n < 2 * c {
            return [0.0; 3];
        }
        for (d, (s, p)) in [(&mut w.x, (&self.x, p[0])), (&mut w.y, (&self.y, p[1])), (&mut w.z, (&self.z, p[2]))] {
            d.clear();
            d.extend(s.iter().map(|v| (p - v) as f32));
        }
        let core = core as f32;
        w.r.clear();
        w.r.extend(w.x.iter().zip(&w.y).zip(&w.z).map(|((x, y), z)| (x * x + y * y + z * z + core).sqrt()));
        let mut sum = [0.0; 3];
        run(w, core, &self.across, 1, n - 1, &mut sum);
        run(w, core, &self.along, c, n - c, &mut sum);
        sum.map(|v| v as f64 / (4.0 * PI))
    }
}

const NEAR: usize = 16;
const LANES: usize = 8;

/// Segments from node i to node i + step. Single precision is enough here, the distances were taken in double.
fn run(w: &Scratch, core: f32, strength: &[f32], step: usize, count: usize, sum: &mut [f32; 3]) {
    let mut lanes = [[0.0f32; LANES]; 3];
    let mut i = 0;
    while i < count {
        let n = (count - i).min(LANES);
        let get = |v: &[f32], from: usize| -> [f32; LANES] {
            match v.get(from..from + LANES) {
                Some(v) if n == LANES => v.try_into().unwrap(),
                _ => std::array::from_fn(|l| if l < n { v[from + l] } else { 1.0 }),
            }
        };
        let [xa, ya, za, ra] = [&w.x, &w.y, &w.z, &w.r].map(|v| get(v, i));
        let [xb, yb, zb, rb] = [&w.x, &w.y, &w.z, &w.r].map(|v| get(v, i + step));
        let mut g = get(strength, i);
        g[n..].fill(0.0);
        for l in 0..LANES {
            let cx = ya[l] * zb[l] - za[l] * yb[l];
            let cy = za[l] * xb[l] - xa[l] * zb[l];
            let cz = xa[l] * yb[l] - ya[l] * xb[l];
            let rr = ra[l] * rb[l];
            let dot = xa[l] * xb[l] + ya[l] * yb[l] + za[l] * zb[l];
            let t = rr + dot.abs();
            // rr + dot cancels beside a long segment, there it is (rr^2 - dot^2) / (rr - dot)
            let gap = cx * cx + cy * cy + cz * cz + core * (ra[l] * ra[l] + rb[l] * rb[l] - core);
            let (top, bottom) = if dot > 0.0 { (1.0, t) } else { (t, gap) };
            let k = g[l] * (ra[l] + rb[l]) * top / (rr * bottom + 1e-30);
            lanes[0][l] += k * cx;
            lanes[1][l] += k * cy;
            lanes[2][l] += k * cz;
        }
        i += LANES;
    }
    for k in 0..3 {
        sum[k] += lanes[k].iter().sum::<f32>();
    }
}

struct Panel {
    at: V3,
    normal: V3,
    centre: V3,
    area: V3,
    tilt: Vec<(usize, V3)>,
}

struct Skin {
    chordwise: usize,
    first: usize,
    panels: Vec<Panel>,
    bound: Grid,
    /// body axes, the first row is the edge of the last bound ring
    wake: Grid,
    seen: Grid,
    /// earth axes
    nodes: Vec<V3>,
    flow: Vec<V3>,
    core: f64,
}

/// squared core of a surface's own wake, metres
const THIN: f64 = 1e-8;

struct Segment {
    skin: usize,
    beside: Option<[usize; 2]>,
    mid: V3,
    line: V3,
    rings: [usize; 2],
    share: f64,
}

/// Where the aircraft is and how it moves, all vectors in geometry axes.
#[derive(Clone, Debug)]
pub struct Pose {
    pub place: V3,
    pub turn: M3,
    pub velocity: V3,
    pub omega: V3,
    pub controls: Vec<f64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub chordwise: usize,
    pub spanwise: usize,
    pub rows: usize,
    pub free: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { chordwise: 6, spanwise: 10, rows: 60, free: true }
    }
}

const NONE: usize = usize::MAX;

/// Vortex rings in time. Katz and Plotkin, Low-Speed Aerodynamics, chapter 13.
pub struct Unsteady {
    pub options: Options,
    about: V3,
    air: Air,
    skins: Vec<Skin>,
    segments: Vec<Segment>,
    lu: Lu,
    wash: [Vec<f64>; 3],
    strength: Vec<f64>,
    before: [Vec<f64>; 2],
    count: usize,
    scratch: Scratch,
}

fn stations(sheet: &Sheet, n: usize) -> (Vec<f64>, Vec<f64>) {
    let length = sheet.length();
    let mut marks: Vec<f64> = sheet.ribs.iter().map(|r| r.s).chain(sheet.flaps.iter().flat_map(|f| [f.from, f.to])).collect();
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| *a - *b < 1e-3 * length);
    type Map = fn(f64) -> f64;
    let (to, from): (Map, Map) =
        if sheet.joined { (f64::asin, f64::sin) } else { (|s| (1.0 - 2.0 * s).acos(), |a| 0.5 * (1.0 - a.cos())) };
    let mut edges = vec![marks[0]];
    let mut middles = vec![];
    for w in marks.windows(2) {
        let [a, b] = [w[0], w[1]].map(|s| to((s / length).clamp(0.0, 1.0)));
        let count = ((b - a) / to(1.0) * n as f64).round().max(1.0) as usize;
        let at = |k: f64| length * from(a + (b - a) * k / count as f64);
        middles.extend((0..count).map(|k| at(k as f64 + 0.5)));
        edges.extend((1..count).map(|k| at(k as f64)));
        edges.push(w[1]);
    }
    (edges, middles)
}

fn ring(p: V3, corner: &[V3; 4]) -> V3 {
    let mut v = [0.0; 3];
    for k in 0..4 {
        let (r, s) = (sub(p, corner[k]), sub(p, corner[(k + 1) % 4]));
        let rr = norm(r) * norm(s);
        let d = rr * (rr + dot(r, s));
        if d > 1e-13 * rr * rr {
            v = add(v, scale(cross(r, s), (norm(r) + norm(s)) / (4.0 * PI * d)));
        }
    }
    v
}

fn skin(sheet: &Sheet, left: bool, right: bool, m: usize, n: usize, first: usize, first_control: usize) -> Skin {
    let (half, inner) = stations(sheet, n);
    let (mut edges, mut middles) = (vec![], vec![]);
    if left {
        edges.extend(half.iter().rev().map(|s| -s));
        middles.extend(inner.iter().rev().map(|s| -s));
    }
    if right {
        edges.extend(half.iter().skip(left as usize));
        middles.extend(&inner);
    }
    let on = |s: f64, x: f64, inward: bool| {
        let (mut panel, mut t) = sheet.locate(s.abs());
        if inward && t == 0.0 && panel > 0 {
            (panel, t) = (panel - 1, 1.0);
        }
        let p = sheet.point(panel, t, x, Profile::camber);
        if s < 0.0 { [p[0], -p[1], p[2]] } else { p }
    };
    let columns = edges.len();
    let dx = 1.0 / m as f64;
    let line = |s: f64, k: usize| {
        if k < m {
            return on(s, (k as f64 + 0.25) * dx, true);
        }
        let (a, b) = (on(s, 1.0 - dx, true), on(s, 1.0, true));
        add(b, scale(sub(b, a), 0.25))
    };
    let mut bound = Grid { columns, ..Default::default() };
    for k in 0..=m {
        edges.iter().for_each(|&s| bound.push(line(s, k)));
    }
    bound.ring = vec![0.0; m * (columns - 1)];
    let mut panels = vec![];
    for k in 0..m {
        for j in 0..columns - 1 {
            let middle: f64 = middles[j];
            let x = (k as f64 + 0.75) * dx;
            let h = 0.004;
            let tangent = sub(on(middle, (x + h).min(1.0), false), on(middle, x - h, false));
            let across = sub(on(edges[j + 1], x, edges[j + 1] > 0.0), on(edges[j], x, edges[j] < 0.0));
            let normal = unit(cross(tangent, across));
            let mut c = bound.ring_corners(k, j);
            if k + 1 == m {
                (c[2], c[3]) = (on(edges[j + 1], 1.0, true), on(edges[j], 1.0, true));
            }
            let mut tilt = vec![];
            for (f, flap) in sheet.flaps.iter().enumerate() {
                if flap.from <= middle.abs() && middle.abs() <= flap.to {
                    let share = (((k + 1) as f64 * dx - flap.hinge) / dx).clamp(0.0, 1.0);
                    let sense = flap.sense[(middle < 0.0) as usize];
                    tilt.push((first_control + f, scale(cross(unit(across), normal), share * sense)));
                }
            }
            panels.push(Panel {
                at: on(middle, x, false),
                normal,
                centre: scale(add(add(c[0], c[1]), add(c[2], c[3])), 0.25),
                area: scale(cross(sub(c[2], c[0]), sub(c[1], c[3])), 0.5),
                tilt,
            });
        }
    }
    let chord = sheet.ribs.iter().map(|r| r.chord).sum::<f64>() / sheet.ribs.len() as f64;
    Skin {
        chordwise: m,
        first,
        panels,
        bound,
        wake: Grid { columns, ..Default::default() },
        seen: Grid { columns, ..Default::default() },
        nodes: vec![],
        flow: vec![],
        core: (0.05 * chord).powi(2),
    }
}

impl Skin {
    fn strips(&self) -> usize {
        self.bound.columns - 1
    }
}

impl Unsteady {
    pub fn new(geometry: &Geometry, about: V3, air: Air, options: Options) -> Unsteady {
        let mut skins: Vec<Skin> = vec![];
        let (mut count, mut control) = (0, 0);
        for sheet in &geometry.sheets {
            let wing = sheet.role == SurfaceRole::Wing;
            let n = if wing { options.spanwise } else { options.spanwise.div_ceil(2) };
            let m = if wing { options.chordwise } else { options.chordwise.div_ceil(2).max(3).min(options.chordwise) };
            let (m, n) = sheet.mesh.map_or((m, n), |s| (s.chordwise as usize, s.spanwise as usize));
            let sides: &[(bool, bool)] = match (sheet.mirrored, sheet.joined) {
                (false, _) => &[(false, true)],
                (true, true) => &[(true, true)],
                (true, false) => &[(true, false), (false, true)],
            };
            for &(left, right) in sides {
                let s = skin(sheet, left, right, m, n, count, control);
                count += s.panels.len();
                skins.push(s);
            }
            control += sheet.flaps.len();
        }

        let mut segments = vec![];
        for (skin, s) in skins.iter().enumerate() {
            let (m, n, c) = (s.chordwise, s.strips(), s.bound.columns);
            let index = |k: usize, j: usize| s.first + k * n + j;
            for k in 0..m {
                for j in 0..c {
                    let here = s.bound.node(k * c + j);
                    if j < n {
                        let next = s.bound.node(k * c + j + 1);
                        let rings = [index(k, j), if k > 0 { index(k - 1, j) } else { NONE }];
                        segments.push(Segment { skin, beside: None, mid: scale(add(here, next), 0.5), line: sub(next, here), rings, share: 1.0 });
                    }
                    let next = s.bound.node((k + 1) * c + j);
                    let rings = [if j > 0 { index(k, j - 1) } else { NONE }, if j < n { index(k, j) } else { NONE }];
                    let share = if k + 1 == m { 0.75 } else { 1.0 };
                    let beside = Some([index(k, j.max(1) - 1), index(k, j.min(n - 1))]);
                    segments.push(Segment { skin, beside, mid: scale(add(here, next), 0.5), line: sub(next, here), rings, share });
                }
            }
        }

        let corners: Vec<[V3; 4]> =
            skins.iter().flat_map(|s| (0..s.panels.len()).map(|i| s.bound.ring_corners(i / s.strips(), i % s.strips()))).collect();
        let points: Vec<(V3, V3)> = skins.iter().flat_map(|s| s.panels.iter().map(|p| (p.at, p.normal))).collect();
        let a = points.iter().flat_map(|(p, n)| corners.iter().map(|c| dot(ring(*p, c), *n))).collect();
        let mut wash = [(); 3].map(|_| Vec::with_capacity(segments.len() * count));
        for s in &segments {
            for c in &corners {
                let v = ring(s.mid, c);
                (0..3).for_each(|k| wash[k].push(v[k]));
            }
        }
        Unsteady {
            options,
            about,
            air,
            segments,
            lu: Lu::new(a, count).expect("control points sit inside their rings"),
            wash,
            strength: vec![0.0; count],
            before: [vec![0.0; count], vec![0.0; count]],
            count: 0,
            scratch: Scratch::default(),
            skins,
        }
    }

    pub fn size(&self) -> usize {
        self.strength.len()
    }

    fn to_body(&self, pose: &Pose, p: V3) -> V3 {
        add(self.about, times(&transpose(&pose.turn), sub(p, pose.place)))
    }

    fn to_earth(&self, pose: &Pose, p: V3) -> V3 {
        add(pose.place, times(&pose.turn, sub(p, self.about)))
    }

    fn stream(&self, pose: &Pose, wind: &dyn Fn(V3) -> V3, p: V3) -> V3 {
        sub(sub(wind(p), pose.velocity), cross(pose.omega, sub(p, self.about)))
    }

    /// The steady state of flying straight on: call it once, before the first `step`. Two poses `dt` apart lie `dt` times the velocity apart.
    pub fn settle(&mut self, pose: &Pose, dt: f64) {
        let v = scale(pose.velocity, -1.0);
        let far = scale(v, FAR / norm(v));
        let n = self.strength.len();
        let points: Vec<(V3, V3)> = self
            .skins
            .iter()
            .flat_map(|s| s.panels.iter().map(|p| (p.at, p.tilt.iter().fold(p.normal, |n, (c, t)| add(n, scale(*t, pose.controls[*c]))))))
            .collect();
        let corners: Vec<[V3; 4]> =
            self.skins.iter().flat_map(|s| (0..s.panels.len()).map(|i| s.bound.ring_corners(i / s.strips(), i % s.strips()))).collect();
        let mut a = vec![0.0; n * n];
        for (i, (p, normal)) in points.iter().enumerate() {
            for (j, c) in corners.iter().enumerate() {
                a[i * n + j] = dot(ring(*p, c), *normal);
            }
            for s in &self.skins {
                for j in 0..s.strips() {
                    let c = s.bound.ring_corners(s.chordwise - 1, j);
                    let tail = [c[3], c[2], add(c[2], far), add(c[3], far)];
                    a[i * n + s.first + (s.chordwise - 1) * s.strips() + j] += dot(ring(*p, &tail), *normal);
                }
            }
        }
        let mut b: Vec<f64> = points.iter().map(|(_, normal)| -dot(v, *normal)).collect();
        Lu::new(a, n).expect("control points sit inside their rings").solve(&mut b);
        self.before = [b.clone(), b.clone()];
        self.strength = b;
        self.count = 3;
        let rows = self.options.rows.max(2);
        let back = Pose { place: sub(pose.place, scale(times(&pose.turn, pose.velocity), dt)), ..pose.clone() };
        for i in 0..self.skins.len() {
            let s = &self.skins[i];
            let (c, m) = (s.wake.columns, s.chordwise);
            let last = m * c;
            let nodes = (0..=rows).flat_map(|k| (0..c).map(move |j| (k, j))).map(|(k, j)| {
                let p = if k < rows { scale(v, dt * k as f64) } else { far };
                self.to_earth(&back, add(s.bound.node(last + j), p))
            });
            let nodes: Vec<V3> = nodes.collect();
            let edge = &self.strength[s.first + (m - 1) * s.strips()..s.first + m * s.strips()];
            let ring = edge.repeat(rows);
            let s = &mut self.skins[i];
            s.flow = vec![[0.0; 3]; nodes.len()];
            s.nodes = nodes;
            s.wake.ring = ring;
        }
    }

    /// Advances to `pose`, reached `dt` after the last one. `wind` takes a point and gives a velocity, both in aircraft axes.
    pub fn step(&mut self, pose: &Pose, dt: f64, wind: &dyn Fn(V3) -> V3) -> Loads {
        if self.count > 0 {
            self.shed(pose, dt);
        }
        let mut w = std::mem::take(&mut self.scratch);
        let mut b = Vec::with_capacity(self.strength.len());
        let mut wash = Vec::with_capacity(self.strength.len());
        for (i, s) in self.skins.iter().enumerate() {
            for p in &s.panels {
                let mut v = [0.0; 3];
                for (k, t) in self.skins.iter().enumerate() {
                    v = add(v, t.seen.velocity(p.at, if i == k { THIN } else { t.core }, &mut w));
                }
                wash.push(v);
                v = add(v, self.stream(pose, wind, p.at));
                let normal = p.tilt.iter().fold(p.normal, |n, (c, t)| add(n, scale(*t, pose.controls[*c])));
                b.push(-dot(v, normal));
            }
        }
        self.lu.solve(&mut b);
        self.before.swap(0, 1);
        self.before[0] = std::mem::replace(&mut self.strength, b);
        self.count += 1;

        let n = self.strength.len();
        let get = |i: usize| if i == NONE { 0.0 } else { self.strength[i] };
        let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
        for (i, s) in self.segments.iter().enumerate() {
            let mut v = self.stream(pose, wind, s.mid);
            if let Some([l, r]) = s.beside {
                v = add(v, scale(add(wash[l], wash[r]), 0.5));
            } else {
                for (k, t) in self.skins.iter().enumerate() {
                    v = add(v, t.seen.velocity(s.mid, if s.skin == k { THIN } else { t.core }, &mut w));
                }
            }
            for k in 0..3 {
                v[k] += self.wash[k][i * n..(i + 1) * n].iter().zip(&self.strength).map(|(a, b)| a * b).sum::<f64>();
            }
            let f = scale(cross(v, s.line), self.air.density * s.share * (get(s.rings[0]) - get(s.rings[1])));
            force = add(force, f);
            moment = add(moment, cross(sub(s.mid, self.about), f));
        }
        if self.count > 1 {
            for (i, p) in self.skins.iter().flat_map(|s| &s.panels).enumerate() {
                let change = if self.count > 2 {
                    1.5 * self.strength[i] - 2.0 * self.before[0][i] + 0.5 * self.before[1][i]
                } else {
                    self.strength[i] - self.before[0][i]
                };
                let f = scale(p.area, self.air.density * change / dt);
                force = add(force, f);
                moment = add(moment, cross(sub(p.centre, self.about), f));
            }
        }

        for i in 0..self.skins.len() {
            let s = &mut self.skins[i];
            s.bound.ring.copy_from_slice(&self.strength[s.first..s.first + s.panels.len()]);
            s.bound.settle();
        }
        self.drift(pose, wind, &mut w);
        self.scratch = w;
        Loads { force, moment, stalled: 0.0 }
    }

    fn drift(&mut self, pose: &Pose, wind: &dyn Fn(V3) -> V3, w: &mut Scratch) {
        for i in 0..self.skins.len() {
            let s = &self.skins[i];
            let c = s.wake.columns;
            let last = s.bound.x.len() - c;
            let nodes: Vec<V3> = if s.wake.x.is_empty() { (0..c).map(|j| s.bound.node(last + j)).collect() } else { (0..s.wake.x.len()).map(|k| s.wake.node(k)).collect() };
            let wait = |row: usize| if row < 6 { 1 } else if row < 20 { 3 } else { 8 };
            let flow = nodes
                .iter()
                .enumerate()
                .map(|(k, &p)| {
                    let row = k / c;
                    if self.options.free
                        && !(self.count + row).is_multiple_of(wait(row))
                        && let Some(v) = s.flow.get(k - c)
                    {
                        return *v;
                    }
                    let mut v = wind(p);
                    if self.options.free {
                        for t in &self.skins {
                            v = add(v, add(t.bound.velocity(p, t.core, w), t.seen.velocity(p, t.core, w)));
                        }
                    }
                    times(&pose.turn, v)
                })
                .collect();
            let earth = nodes.iter().map(|&p| self.to_earth(pose, p)).collect();
            (self.skins[i].flow, self.skins[i].nodes) = (flow, earth);
        }
    }

    fn shed(&mut self, pose: &Pose, dt: f64) {
        for i in 0..self.skins.len() {
            let s = &self.skins[i];
            let (c, n) = (s.wake.columns, s.strips());
            let last = s.bound.x.len() - c;
            let mut wake = Grid { columns: c, ..Default::default() };
            (0..c).for_each(|j| wake.push(s.bound.node(last + j)));
            for (p, v) in s.nodes.iter().zip(&s.flow) {
                wake.push(self.to_body(pose, add(*p, scale(*v, dt))));
            }
            wake.ring = self.strength[s.first + (s.chordwise - 1) * n..s.first + s.chordwise * n].to_vec();
            wake.ring.extend_from_slice(&s.wake.ring);
            self.skins[i].wake = wake;
            self.trim_wake(i);
            self.skins[i].seen = self.skins[i].wake.thinned();
        }
    }

    /// The oldest row reaches far back, so that a wake that was cut off does not end in a vortex across the stream.
    fn trim_wake(&mut self, i: usize) {
        let g = &mut self.skins[i].wake;
        let (c, most) = (g.columns, self.options.rows.max(2) + 1);
        if g.rows() <= most {
            return;
        }
        for v in [&mut g.x, &mut g.y, &mut g.z] {
            v.truncate(most * c);
        }
        g.ring.truncate((most - 1) * (c - 1));
        for j in 0..c {
            let (a, b) = (g.node((most - 2) * c + j), g.node((most - 3) * c + j));
            let d = sub(a, b);
            g.set((most - 1) * c + j, add(a, scale(d, FAR / norm(d).max(1e-9))));
        }
    }

    pub fn wake(&self) -> impl Iterator<Item = (usize, &[V3], &[f64])> {
        self.skins.iter().map(|s| (s.wake.columns, &s.nodes[..], &s.wake.ring[..]))
    }
}

/// metres
const FAR: f64 = 1000.0;
