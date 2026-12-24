#![allow(clippy::needless_range_loop)] // sides and strips index several arrays at once

use crate::geometry::{Geometry, Profile, Sheet};
use crate::hull::Hull;
use crate::kernel::{leg, segment};
use crate::vector::*;
use crate::{Coefficients, Condition, ControlInfo, Loads, Reference, Solution, Strips, V3};
use model::SurfaceRole;
use num::linalg::{Lu, dot as product};
use std::f64::consts::PI;
use viscous::{PolarSet, Section};

pub(crate) struct Edge {
    pub points: Vec<V3>,
    pub sheet: usize,
    /// squared: from another surface the wake is a sheet, not single vortices, so it is smeared over the width of a strip
    pub core: f64,
}

pub(crate) struct Hinged {
    pub control: usize,
    pub hinge: f64,
    pub line: V3,
    pub sense: [f64; 2],
    /// change of the normals per radian
    tilt: Vec<V3>,
    /// about the quarter chord, per radian
    moment: f64,
}

pub(crate) struct Plane {
    pub slope: f64,
    pub lift: f64,
    pub moment: f64,
}

pub(crate) struct Strip {
    pub sheet: usize,
    wing: bool,
    pub left: bool,
    pub edges: [usize; 2],
    first: usize,
    pub from: f64,
    pub s: f64,
    pub width: f64,
    pub chord: f64,
    quarter: V3,
    pub along: V3,
    sweep: f64,
    foils: [u64; 2],
    pub blend: f64,
    plane: Plane,
    pub hinged: Vec<Hinged>,
}

struct Panel {
    strip: usize,
    control: V3,
    normal: V3,
    mid: V3,
    bound: V3,
    length: f64,
    corners: [V3; 4],
}

pub(crate) struct System {
    lu: Lu,
    wash: [Vec<f64>; 3],
    bend: Vec<f64>,
    turn: Vec<f64>,
    pub trefftz: Vec<f64>,
}

/// The vortex lattice of one aircraft, factored once. A new condition costs a back substitution.
pub struct Lattice {
    reference: Reference,
    controls: Vec<ControlInfo>,
    settings: Vec<f64>,
    pub(crate) edges: Vec<Edge>,
    pub(crate) strips: Vec<Strip>,
    panels: Vec<Panel>,
    paired: usize,
    pub(crate) paired_strips: usize,
    odd: System,
    even: Option<System>,
    /// strips from the left tip to the right one, surface after surface; true is the mirror image
    order: Vec<(usize, bool)>,
    pub(crate) hulls: Vec<Hull>,
    linked: Vec<bool>,
    pub(crate) buried: Vec<bool>,
}

fn mesh(sheet: &Sheet, fine: f64) -> (usize, usize) {
    let (m, n) = match (sheet.mesh, sheet.role) {
        (Some(m), _) => return (m.chordwise.clamp(1, 60) as usize, m.spanwise.clamp(1, 200) as usize),
        (None, SurfaceRole::Wing) => (8.0, 16.0),
        (None, _) => (6.0, 7.0),
    };
    let grow = |v: f64| (v * fine).round() as usize;
    (grow(m), grow(n))
}

fn chordwise(sheet: &Sheet, m: usize) -> Vec<f64> {
    let mut x: Vec<f64> = (0..=m).map(|i| 0.5 * (1.0 - (PI * i as f64 / m as f64).cos())).collect();
    let mut taken = vec![false; m + 1];
    for f in &sheet.flaps {
        if x.contains(&f.hinge) {
            continue;
        }
        let near = (1..m).filter(|&i| !taken[i]).min_by(|&a, &b| (x[a] - f.hinge).abs().total_cmp(&(x[b] - f.hinge).abs()));
        if let Some(i) = near.filter(|&i| x[i - 1] < f.hinge && f.hinge < x[i + 1]) {
            x[i] = f.hinge;
            taken[i] = true;
        }
    }
    x
}

type Map = fn(f64) -> f64;

fn spanwise(sheet: &Sheet, n: usize, even: bool, more: &[f64]) -> Vec<[f64; 3]> {
    let length = sheet.length();
    let mut marks: Vec<f64> = sheet.ribs.iter().map(|r| r.s).chain(sheet.flaps.iter().flat_map(|f| [f.from, f.to])).chain(more.iter().copied()).collect();
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| *a - *b < 1e-6 * length);
    let (to, from): (Map, Map) =
        if even {
            (|s| s, |a| a)
        } else if sheet.joined { 
            (f64::asin, f64::sin)
        } else {
            (|s| (1.0 - 2.0 * s).acos(), |a| 0.5 * (1.0 - a.cos()))
        };
    let total = to(1.0);
    let mut out = Vec::new();
    for w in marks.windows(2) {
        let (a, b) = (to((w[0] / length).min(1.0)), to((w[1] / length).min(1.0)));
        let count = ((b - a) / total * n as f64).round().max(1.0) as usize;
        let at = |k: f64| match k {
            0.0 => w[0],
            k if k == count as f64 => w[1],
            k => length * from(a + (b - a) * k / count as f64),
        };
        out.extend((0..count).map(|k| [at(k as f64), at(k as f64 + 0.5), at(k as f64 + 1.0)]));
    }
    out
}

fn plane(x: &[f64], slope: &[f64], flaps: &[Vec<f64>]) -> (Plane, Vec<[f64; 2]>) {
    let m = x.len() - 1;
    let bound = |j: usize| x[j] + 0.25 * (x[j + 1] - x[j]);
    let control = |i: usize| x[i] + 0.75 * (x[i + 1] - x[i]);
    let a = (0..m * m).map(|k| 1.0 / (2.0 * PI * (control(k / m) - bound(k % m)))).collect();
    let lu = Lu::new(a, m).expect("vortices and control points alternate");
    let solve = |mut b: Vec<f64>| {
        lu.solve(&mut b);
        let lift = 2.0 * b.iter().sum::<f64>();
        let moment = -2.0 * b.iter().enumerate().map(|(j, g)| g * (bound(j) - 0.25)).sum::<f64>();
        [lift, moment]
    };
    let flat = solve(vec![1.0; m]);
    let camber = solve(slope.iter().map(|s| -s).collect());
    (Plane { slope: flat[0], lift: camber[0], moment: camber[1] }, flaps.iter().map(|f| solve(f.clone())).collect())
}

struct Builder<'a> {
    geometry: &'a Geometry,
    normals: &'a Geometry,
    even: bool,
    marks: &'a [Vec<f64>],
    edges: Vec<Edge>,
    strips: Vec<Strip>,
    panels: Vec<Panel>,
}

impl Builder<'_> {
    fn half(&mut self, index: usize, first_control: usize, left: bool, fine: f64) {
        let sheet = &self.geometry.sheets[index];
        let (m, n) = mesh(sheet, fine);
        let x = chordwise(sheet, m);
        let place = |v: V3| if left { mirror(v) } else { v };
        let locate = |s: f64, side: usize| {
            // at a rib the section belongs to the panel on the strip's side
            let (mut panel, mut t) = sheet.locate(s);
            if side == 1 && t == 0.0 && panel > 0 {
                (panel, t) = (panel - 1, 1.0);
            }
            (panel, t)
        };
        let point = |sheet: &Sheet, s: f64, x: f64, side: usize| {
            let (panel, t) = locate(s, side);
            place(sheet.point(panel, t, x, Profile::camber))
        };
        let on = |s: f64, x: f64, side: usize| point(sheet, s, x, side);
        let facing = |s: f64, x: f64, side: usize| point(&self.normals.sheets[index], s, x, side);
        let mut previous: Option<(f64, usize)> = None;
        for [a, c, b] in spanwise(sheet, n, self.even, &self.marks[index]) {
            let mut edge = |s: f64, side: usize| {
                let mut points: Vec<V3> = (0..m).map(|k| on(s, x[k] + 0.25 * (x[k + 1] - x[k]), side)).collect();
                points.push(on(s, 1.0, side));
                self.edges.push(Edge { points, sheet: index, core: (b - a).powi(2) });
                self.edges.len() - 1
            };
            let inner = match previous {
                Some((s, e)) if s == a => e,
                _ => edge(a, 0),
            };
            let outer = edge(b, 1);
            previous = Some((b, outer));
            let edges = if left { [outer, inner] } else { [inner, outer] };

            let (panel, t) = sheet.locate(c);
            let chord = sheet.chord(panel, t);
            let ribs = [&sheet.ribs[panel], &sheet.ribs[panel + 1]];
            let slope = |x: f64| {
                let h = 0.004;
                let one = |p: &crate::Profile| (p.camber((x + h).min(1.0)) - p.camber(x - h)) / ((x + h).min(1.0) - (x - h));
                // the ordinates of a tapered panel are blended with their chords
                ((1.0 - t) * ribs[0].chord * one(&ribs[0].profile) + t * ribs[1].chord * one(&ribs[1].profile)) / chord
            };
            let control = |k: usize| x[k] + 0.75 * (x[k + 1] - x[k]);
            let along = place(sheet.along[panel]);
            let along = if left { scale(along, -1.0) } else { along };
            let first = self.panels.len();
            for k in 0..m {
                let (xa, xb) = (self.edges[edges[0]].points[k], self.edges[edges[1]].points[k]);
                let xc = control(k);
                let h = 0.004;
                let tangent = sub(facing(c, (xc + h).min(1.0), 0), facing(c, xc - h, 0));
                let across = scale(sub(on(b, xc, 1), on(a, xc, 0)), if left { -1.0 } else { 1.0 });
                let corner = |s: f64, side: usize, x: f64| on(s, x, side);
                let mut corners = [corner(a, 0, x[k]), corner(b, 1, x[k]), corner(b, 1, x[k + 1]), corner(a, 0, x[k + 1])];
                if left {
                    corners = [corners[1], corners[0], corners[3], corners[2]];
                }
                self.panels.push(Panel {
                    strip: self.strips.len(),
                    control: on(c, xc, 0),
                    normal: unit(cross(tangent, across)),
                    mid: scale(add(xa, xb), 0.5),
                    bound: sub(xb, xa),
                    length: (x[k + 1] - x[k]) * chord,
                    corners,
                });
            }

            let slopes: Vec<f64> = (0..m).map(|k| slope(control(k))).collect();
            let active: Vec<usize> = (0..sheet.flaps.len()).filter(|&f| sheet.flaps[f].from <= c && c <= sheet.flaps[f].to).collect();
            let mut shares: Vec<Vec<f64>> = active
                .iter()
                .map(|&f| (0..m).map(|k| ((x[k + 1] - sheet.flaps[f].hinge) / (x[k + 1] - x[k])).clamp(0.0, 1.0)).collect())
                .collect();
            let (plane, effects) = plane(&x, &slopes, &shares);
            // a few panels miss some of the lift of a flap, thin airfoil theory knows it
            for ((&f, share), [lift, _]) in active.iter().zip(&mut shares).zip(&effects) {
                let a = (1.0 - 2.0 * sheet.flaps[f].hinge).acos();
                let exact = 2.0 * (PI - a + a.sin());
                share.iter_mut().for_each(|s| *s *= exact / lift);
            }
            let hinged = active.iter().zip(&shares).zip(effects).map(|((&f, share), [_, moment])| {
                let flap = &sheet.flaps[f];
                let line = unit(scale(sub(on(b, flap.hinge, 1), on(a, flap.hinge, 0)), if left { -1.0 } else { 1.0 }));
                let tilt = (0..m).map(|k| scale(cross(line, self.panels[first + k].normal), share[k])).collect();
                let sense = if left { [flap.sense[1]; 2] } else { flap.sense };
                Hinged { control: first_control + f, hinge: flap.hinge, line, sense, tilt, moment }
            });
            let hinged = hinged.collect();
            let quarter = |s: f64, side| on(s, 0.25, side);
            let line = unit(sub(quarter(b, 1), quarter(a, 0)));
            self.strips.push(Strip {
                sheet: index,
                wing: sheet.role == SurfaceRole::Wing,
                left,
                edges,
                first,
                from: a,
                s: c,
                width: b - a,
                chord,
                quarter: quarter(c, 0),
                along,
                sweep: dot(line, place(sheet.along[panel])).abs().max(0.3),
                foils: [ribs[0].profile.key, ribs[1].profile.key],
                blend: t * ribs[1].chord / chord,
                plane,
                hinged,
            });
        }
    }

    fn horseshoes(&self, p: V3, sheet: usize, chains: &mut [Vec<V3>], out: &mut [V3]) {
        for (e, chain) in self.edges.iter().zip(chains.iter_mut()) {
            let core = if e.sheet == sheet { 0.0 } else { e.core };
            let m = e.points.len() - 1;
            chain.resize(m, [0.0; 3]);
            let mut v = leg(p, e.points[m], core);
            for k in (0..m).rev() {
                v = add(v, segment(p, e.points[k], e.points[k + 1], core));
                chain[k] = v;
            }
        }
        for s in &self.strips {
            let [a, b] = s.edges;
            let (ea, eb) = (&self.edges[a], &self.edges[b]);
            let core = if s.sheet == sheet { 0.0 } else { ea.core.max(eb.core) };
            for k in 0..chains[a].len() {
                let bound = segment(p, ea.points[k], eb.points[k], core);
                out[s.first + k] = add(bound, sub(chains[b][k], chains[a][k]));
            }
        }
    }
}

impl Lattice {
    pub fn new(geometry: &Geometry) -> Lattice {
        Lattice::with(geometry, 1.0, false)
    }

    pub fn with(geometry: &Geometry, fine: f64, even: bool) -> Lattice {
        Lattice::cut(geometry, geometry, fine, even, &vec![Vec::new(); geometry.sheets.len()])
    }

    /// Vortices on one geometry, chordwise slopes of another with the same stations. AVL does it this way.
    pub fn tilted(geometry: &Geometry, normals: &Geometry, fine: f64) -> Lattice {
        Lattice::cut(geometry, normals, fine, false, &vec![Vec::new(); geometry.sheets.len()])
    }

    pub(crate) fn cut(geometry: &Geometry, normals: &Geometry, fine: f64, even: bool, marks: &[Vec<f64>]) -> Lattice {
        let mut controls = Vec::new();
        let mut settings = Vec::new();
        let mut first_control = Vec::new();
        for sheet in &geometry.sheets {
            first_control.push(controls.len());
            controls.extend(sheet.flaps.iter().map(|f| ControlInfo { id: f.id.clone(), role: f.role, limits: f.limits }));
            settings.extend(sheet.flaps.iter().map(|f| f.deflection));
        }
        let mut b = Builder { geometry, normals, even, marks, edges: Vec::new(), strips: Vec::new(), panels: Vec::new() };
        let mut order: Vec<Vec<(usize, bool)>> = vec![Vec::new(); geometry.sheets.len()];
        let (pairs, singles): (Vec<usize>, Vec<usize>) = (0..geometry.sheets.len()).partition(|&i| geometry.sheets[i].mirrored);
        for &i in &pairs {
            let from = b.strips.len();
            b.half(i, first_control[i], false, fine);
            let own = from..b.strips.len();
            order[i] = own.clone().rev().map(|k| (k, true)).chain(own.map(|k| (k, false))).collect();
        }
        let (mut paired, mut paired_strips) = (b.panels.len(), b.strips.len());
        for &i in &singles {
            let from = b.strips.len();
            b.half(i, first_control[i], false, fine);
            order[i] = (from..b.strips.len()).map(|k| (k, false)).collect();
        }
        let central = b.panels[paired..].iter().all(|p| p.control[1].abs() + p.mid[1].abs() < 1e-9 && p.normal[0].abs() + p.normal[2].abs() < 1e-9);
        if !central {
            for &i in &pairs {
                let from = b.strips.len();
                b.half(i, first_control[i], true, fine);
                let left = (from..b.strips.len()).rev().map(|k| (k, false));
                order[i] = left.chain(order[i].iter().copied().filter(|&(_, image)| !image)).collect();
            }
            (paired, paired_strips) = (0, 0);
        }

        let order = order.concat();
        let linked = (0..order.len())
            .map(|k| {
                let Some(&(j, other)) = order.get(k + 1) else { return false };
                let (i, image) = order[k];
                let (s, t) = (&b.strips[i], &b.strips[j]);
                let halves = image != other || s.left != t.left;
                s.sheet == t.sheet && (!halves || geometry.sheets[s.sheet].joined)
            })
            .collect();
        let mut hulls = Hull::all(geometry);
        let mut chains = vec![Vec::new(); b.edges.len()];
        let mut wash = vec![[0.0; 3]; b.panels.len()];
        for hull in &mut hulls {
            for &p in &hull.axis {
                b.horseshoes(p, usize::MAX, &mut chains, &mut wash);
                hull.own.extend((0..3).flat_map(|k| wash.iter().map(move |v| v[k])));
                b.horseshoes(mirror(p), usize::MAX, &mut chains, &mut wash);
                hull.image.extend((0..3).flat_map(|k| wash[..paired].iter().map(move |v| mirror(*v)[k])));
            }
        }
        let (odd, even) = systems(&b, paired, paired_strips);
        Lattice {
            reference: geometry.reference,
            controls,
            settings,
            paired,
            paired_strips,
            odd,
            even,
            order,
            hulls,
            linked,
            buried: vec![false; b.strips.len()],
            edges: b.edges,
            strips: b.strips,
            panels: b.panels,
        }
    }

    pub fn reference(&self) -> Reference {
        self.reference
    }

    pub fn controls(&self) -> &[ControlInfo] {
        &self.controls
    }

    pub fn settings(&self) -> &[f64] {
        &self.settings
    }

    pub fn size(&self) -> usize {
        self.panels.len() + self.paired
    }

    pub fn loads(&self, c: &Condition, polars: Option<&PolarSet>) -> Loads {
        self.loads_in(c, &|_| [0.0; 3], polars)
    }

    pub fn loads_in(&self, c: &Condition, wind: &dyn Fn(V3) -> V3, polars: Option<&PolarSet>) -> Loads {
        with(polars, |look| self.run(c, wind, look)).loads
    }
}

fn systems(b: &Builder, paired: usize, paired_strips: usize) -> (System, Option<System>) {
    let n = b.panels.len();
    let ns = b.strips.len();
    let mut chains = vec![Vec::new(); b.edges.len()];
    let mut own = vec![[0.0; 3]; n];
    let mut image = vec![[0.0; 3]; n];
    let both = paired > 0;
    let mut a = [vec![0.0; n * n], vec![0.0; paired * paired]];
    let mut w: [[Vec<f64>; 3]; 2] = [[(); 3].map(|_| vec![0.0; n * n]), [(); 3].map(|_| vec![0.0; n * paired])];
    for (i, p) in b.panels.iter().enumerate() {
        let sheet = b.strips[p.strip].sheet;
        for (at, first) in [(p.control, true), (p.mid, false)] {
            b.horseshoes(at, sheet, &mut chains, &mut own);
            if both {
                b.horseshoes(mirror(at), sheet, &mut chains, &mut image);
                image.iter_mut().for_each(|v| *v = mirror(*v));
            }
            for j in 0..n {
                let (o, e) = if j < paired { (sub(own[j], image[j]), add(own[j], image[j])) } else { (own[j], [0.0; 3]) };
                if first {
                    a[0][i * n + j] = dot(o, p.normal);
                    if i < paired && j < paired {
                        a[1][i * paired + j] = dot(e, p.normal);
                    }
                } else {
                    for k in 0..3 {
                        w[0][k][i * n + j] = o[k];
                        if j < paired {
                            w[1][k][i * paired + j] = e[k];
                        }
                    }
                }
            }
        }
    }

    let ends: Vec<[V3; 2]> = b.strips.iter().map(|s| s.edges.map(|e| *b.edges[e].points.last().unwrap())).collect();
    let mut t = [vec![0.0; ns * ns], vec![0.0; ns * paired_strips]];
    for (i, s) in b.strips.iter().enumerate() {
        let across = sub(ends[i][1], ends[i][0]);
        // turned a quarter towards the lift, as long as the strip is wide
        let normal = [0.0, -across[2], across[1]];
        let q = b.geometry.sheets[s.sheet].locate(s.s);
        let mut at = b.geometry.sheets[s.sheet].point(q.0, q.1, 1.0, Profile::camber);
        if s.left {
            at = mirror(at);
        }
        let wash = |p: V3, j: usize| {
            let one = |a: V3| {
                let (y, z) = (p[1] - a[1], p[2] - a[2]);
                let core = if b.strips[j].sheet == s.sheet { 0.0 } else { b.strips[j].width.powi(2) };
                let k = 1.0 / (2.0 * PI * (y * y + z * z + core));
                [0.0, -z * k, y * k]
            };
            sub(one(ends[j][1]), one(ends[j][0]))
        };
        for j in 0..ns {
            let v = dot(wash(at, j), normal);
            if j < paired_strips {
                let m = dot(mirror(wash(mirror(at), j)), normal);
                t[0][i * ns + j] = v - m;
                t[1][i * paired_strips + j] = v + m;
            } else {
                t[0][i * ns + j] = v;
            }
        }
    }

    let [a0, a1] = a;
    let [w0, w1] = w;
    let [t0, t1] = t;
    let system = |a: Vec<f64>, wash, trefftz, panels: usize, strips: usize| {
        let lu = Lu::new(a, panels).expect("no two panels share a control point");
        let mut bend = vec![0.0; panels * strips];
        let mut turn = vec![0.0; strips * strips];
        for (j, s) in b.strips[..strips].iter().enumerate() {
            let mut rhs = vec![0.0; panels];
            let m = b.edges[s.edges[0]].points.len() - 1;
            rhs[s.first..s.first + m].fill(-1.0);
            lu.solve(&mut rhs);
            for (i, g) in rhs.iter().enumerate() {
                bend[i * strips + j] = *g;
                turn[b.panels[i].strip * strips + j] += g;
            }
        }
        System { lu, wash, bend, turn, trefftz }
    };
    let even = both.then(|| system(a1, w1, t1, paired, paired_strips));
    (system(a0, w0, t0, n, ns), even)
}

pub(crate) type Sides<T> = [Vec<T>; 2];

pub(crate) struct Outcome {
    pub loads: Loads,
    pub induced: f64,
    pub near: f64,
    pub profile: f64,
    pub circulation: Sides<f64>,
    pub local: Vec<[Local; 2]>,
    pub down: Sides<f64>,
    pub settled: bool,
}

pub(crate) struct Total {
    pub force: V3,
    pub moment: V3,
    pub about: V3,
}

impl Total {
    pub fn put(&mut self, f: V3, at: V3, side: usize) {
        let (f, at) = if side == 1 { (mirror(f), mirror(at)) } else { (f, at) };
        self.force = add(self.force, f);
        self.moment = add(self.moment, cross(sub(at, self.about), f));
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Local {
    pub speed: f64,
    stream: V3,
    pub gamma: f64,
    cl: f64,
    cd: f64,
    cm: f64,
    pub alpha: f64,
    reynolds: f64,
    stalled: bool,
}

impl Lattice {
    fn trail(&self, gamma: &Sides<f64>, density: f64, onset: &impl Fn(V3, usize) -> V3, total: &mut Total) {
        for (i, s) in self.strips.iter().enumerate() {
            for (e, sign) in [(s.edges[0], -density), (s.edges[1], density)] {
                let points = &self.edges[e].points;
                let m = points.len() - 1;
                for side in 0..if i < self.paired_strips { 2 } else { 1 } {
                    let v = onset(points[m / 2], side);
                    let mut strength = 0.0;
                    for k in 0..m {
                        strength += sign * gamma[side][s.first + k];
                        total.put(scale(cross(v, sub(points[k + 1], points[k])), strength), scale(add(points[k], points[k + 1]), 0.5), side);
                    }
                }
            }
        }
    }

    fn sides(&self, panel: usize) -> usize {
        if panel < self.paired { 2 } else { 1 }
    }

    fn split(&self, sides: &Sides<f64>, rows: usize, f: impl Fn(&System, &[f64]) -> Vec<f64>) -> Sides<f64> {
        split(sides, rows, &self.odd, self.even.as_ref(), f)
    }

    pub(crate) fn locals(&self, c: &Condition, onset: &impl Fn(V3, usize) -> V3) -> Vec<[Local; 2]> {
        let one = |(i, s): (usize, &Strip)| {
            let mut both = [Local::default(); 2];
            for side in 0..self.halves(i) {
                let v = onset(s.quarter, side);
                let v = mad(v, s.along, -dot(v, s.along));
                let speed = norm(v).max(1e-9);
                both[side] = Local { speed, stream: scale(v, 1.0 / speed), reynolds: speed * s.chord / c.air.viscosity, ..Local::default() };
            }
            both
        };
        self.strips.iter().enumerate().map(one).collect()
    }

    pub(crate) fn halves(&self, strip: usize) -> usize {
        if strip < self.paired_strips { 2 } else { 1 }
    }

    pub(crate) fn far(&self, local: &[[Local; 2]], density: f64) -> (Sides<f64>, f64) {
        let strength: Sides<f64> =
            [0, 1].map(|side| local[..if side == 0 { self.strips.len() } else { self.paired_strips }].iter().map(|l| l[side].gamma).collect());
        let down = self.split(&strength, self.strips.len(), |s, b| rows(&s.trefftz, b));
        let induced = (0..2).map(|side| -0.5 * density * strength[side].iter().zip(&down[side]).map(|(g, w)| g * w).sum::<f64>()).sum();
        (down, induced)
    }

    pub(crate) fn sections(
        &self,
        c: &Condition,
        polars: bool,
        local: &[[Local; 2]],
        inviscid: &dyn Fn(usize, f64) -> f64,
        total: &mut Total,
    ) -> (f64, f64) {
        let direction = unit(c.stream());
        let mut profile = 0.0;
        let (mut span, mut stalled) = (0.0, 0.0);
        for (i, s) in self.strips.iter().enumerate() {
            if self.buried[i] {
                continue;
            }
            for side in 0..self.halves(i) {
                let l = &local[i][side];
                if s.wing {
                    span += s.width;
                    stalled += if l.stalled { s.width } else { 0.0 };
                }
                if !polars {
                    continue;
                }
                let q = 0.5 * c.air.density * l.speed * l.speed * s.chord * s.width;
                let f = scale(l.stream, q * l.cd);
                total.put(f, s.quarter, side);
                profile += dot(if side == 1 { mirror(f) } else { f }, direction);
                // `along` runs to the right on both halves, a nose-up moment turns about it
                let m = scale(s.along, q * s.chord * (l.cm - inviscid(i, l.alpha)));
                total.moment = add(total.moment, if side == 1 { [-m[0], m[1], -m[2]] } else { m });
            }
        }
        (profile, if span > 0.0 { stalled / span } else { 0.0 })
    }

    fn run(&self, c: &Condition, wind: &dyn Fn(V3) -> V3, section: Option<Look>) -> Outcome {
        let onset = onset(c, wind);
        let angle = |h: &Hinged, side: usize| c.controls[h.control] * h.sense[side];

        let n = self.panels.len();
        let mut rhs: Sides<f64> = [vec![0.0; self.panels.len()], vec![0.0; self.paired]];
        for (i, p) in self.panels.iter().enumerate() {
            let strip = &self.strips[p.strip];
            for side in 0..self.sides(i) {
                let mut n = p.normal;
                for h in &strip.hinged {
                    n = mad(n, h.tilt[i - strip.first], angle(h, side));
                }
                rhs[side][i] = -dot(onset(p.control, side), n);
            }
        }
        let mut gamma = self.split(&rhs, n, |s, b| {
            let mut b = b.to_vec();
            s.lu.solve(&mut b);
            b
        });

        let mut local = self.locals(c, &onset);
        let sum = |gamma: &Sides<f64>, local: &mut Vec<[Local; 2]>| {
            local.iter_mut().flatten().for_each(|l| l.gamma = 0.0);
            for (i, p) in self.panels.iter().enumerate() {
                for side in 0..self.sides(i) {
                    local[p.strip][side].gamma += gamma[side][i];
                }
            }
        };
        sum(&gamma, &mut local);
        let mut settled = true;
        if let Some(section) = section {
            let turned;
            (turned, settled) = self.settle(section, &mut local, &|i| &self.strips[i].plane, &|t| self.split(t, self.strips.len(), |s, b| rows(&s.turn, b)));
            let more = self.split(&turned, n, |s, b| rows(&s.bend, b));
            for (g, m) in gamma.iter_mut().zip(&more) {
                g.iter_mut().zip(m).for_each(|(g, m)| *g += m);
            }
            sum(&gamma, &mut local);
        }

        let wash: [Sides<f64>; 3] = std::array::from_fn(|k| {
            self.split(&gamma, n, |s, b| rows(&s.wash[k], b))
        });
        let mut total = Total { force: [0.0; 3], moment: [0.0; 3], about: c.about };
        for (i, p) in self.panels.iter().enumerate() {
            for side in 0..self.sides(i) {
                let w = [0, 1, 2].map(|k| wash[k][side][i]);
                let v = add(onset(p.mid, side), w);
                total.put(scale(cross(v, p.bound), c.air.density * gamma[side][i]), p.mid, side);
            }
        }

        self.trail(&gamma, c.air.density, &onset, &mut total);

        let (down, induced) = self.far(&local, c.air.density);
        let direction = unit(c.stream());
        let near = dot(total.force, direction);

        let (mut profile, stalled) = self.sections(c, section.is_some(), &local, &|i, _| self.strips[i].plane.moment, &mut total);
        for hull in &self.hulls {
            let own = rows(&hull.own, &gamma[0]);
            let image = if self.paired > 0 { rows(&hull.image, &gamma[1]) } else { vec![0.0; own.len()] };
            let flow: Vec<V3> =
                hull.axis.iter().enumerate().map(|(i, &p)| add(onset(p, 0), [0, 1, 2].map(|k| own[3 * i + k] + image[3 * i + k]))).collect();
            let (loads, drag) = hull.loads(c, &flow, section.is_some());
            loads.iter().for_each(|l| total.put(l.force, l.at, 0));
            profile += drag;
        }
        // the lattice gets the suction at the nose only roughly, the far wake has the exact drag of these circulations
        let force = mad(total.force, direction, induced - near);
        Outcome { loads: Loads { force, moment: total.moment, stalled }, induced, near, profile, circulation: gamma, local, down, settled }
    }

    /// Turns every strip until the lattice and the section polar agree on the lift (van Dam 2002; Gallay and Laurendeau 2015).
    pub(crate) fn settle<'a>(
        &self,
        section: Look,
        local: &mut [[Local; 2]],
        plane: &dyn Fn(usize) -> &'a Plane,
        turn: &dyn Fn(&Sides<f64>) -> Sides<f64>,
    ) -> (Sides<f64>, bool) {
        let ns = self.strips.len();
        let start: Vec<[f64; 2]> = local.iter().map(|l| l.map(|l| l.gamma)).collect();
        let mut turned: Sides<f64> = [vec![0.0; ns], vec![0.0; self.paired_strips]];
        let mut bend = vec![[0.0; 2]; ns];
        let mut miss = vec![[0.0; 2]; ns];
        let mut mixer = Mixer { at: vec![0.0; self.order.len()], off: vec![0.0; self.order.len()], ..Mixer::default() };
        let mut settled = false;
        for step in 0..STEPS {
            let more = if step == 0 {
                [vec![0.0; ns], vec![0.0; self.paired_strips]]
            } else {
                turn(&turned)
            };
            let mut worst = 0.0f64;
            for &(i, image) in self.order.iter().filter(|o| !self.buried[o.0]) {
                let (s, side) = (&self.strips[i], image as usize);
                let l = &mut local[i][side];
                l.gamma = start[i][side] + more[side][i];
                l.cl = 2.0 * l.gamma / (l.speed * s.chord);
                let plane = plane(i);
                let slope = s.sweep * plane.slope;
                l.alpha = (l.cl / slope - bend[i][side]) / s.sweep - plane.lift / plane.slope;
                let p = self.section(section, s, l.reynolds, l.alpha);
                (l.cd, l.cm) = (p.cd, p.cm);
                miss[i][side] = (s.sweep * s.sweep * p.cl - l.cl) / slope;
            }
            for (k, &(i, image)) in self.order.iter().enumerate() {
                let side = image as usize;
                let own = bend[i][side];
                if self.buried[i] {
                    continue;
                }
                let (mut pull, mut weight) = (0.0, 0.0);
                for near in [k.checked_sub(1).filter(|&n| self.linked[n]).map(|n| self.order[n]), self.linked[k].then(|| self.order[k + 1])] {
                    let Some((j, other)) = near.filter(|n| !self.buried[n.0]) else { continue };
                    let there = bend[j][other as usize];
                    let mu = SMOOTH * (0.5 * (own * own + there * there) / (BENT * BENT)).min(1.0);
                    pull += mu * (there - own);
                    weight += mu;
                }
                mixer.at[k] = own;
                mixer.off[k] = (miss[i][side] + pull) / (1.0 + weight);
                worst = worst.max(mixer.off[k].abs());
            }
            settled = worst < 1e-7;
            if settled || step + 1 == STEPS {
                break;
            }
            mixer.advance(worst);
            for (k, &(i, image)) in self.order.iter().enumerate() {
                let side = image as usize;
                bend[i][side] = mixer.at[k];
                turned[side][i] = bend[i][side] * local[i][side].speed;
            }
        }
        for &(i, image) in &self.order {
            let (s, l) = (&self.strips[i], &mut local[i][image as usize]);
            let step = 0.3f64.to_radians().copysign(l.alpha);
            let here = self.section(section, s, l.reynolds, l.alpha).cl;
            l.stalled = !self.buried[i] && (self.section(section, s, l.reynolds, l.alpha + step).cl - here) * step < 0.0;
        }
        (turned, settled)
    }

    fn section(&self, look: Look, s: &Strip, reynolds: f64, alpha: f64) -> Cut {
        let a = look(s.foils[0], reynolds, alpha.to_degrees());
        if s.foils[0] == s.foils[1] {
            return Cut { cl: a.cl, cd: a.cd, cm: a.cm };
        }
        let b = look(s.foils[1], reynolds, alpha.to_degrees());
        let mix = |a: f64, b: f64| a + (b - a) * s.blend;
        Cut { cl: mix(a.cl, b.cl), cd: mix(a.cd, b.cd), cm: mix(a.cm, b.cm) }
    }

    pub fn solve(&self, c: &Condition, polars: Option<&PolarSet>) -> Solution {
        self.solve_in(c, &|_| [0.0; 3], polars)
    }

    pub fn solve_in(&self, c: &Condition, wind: &dyn Fn(V3) -> V3, polars: Option<&PolarSet>) -> Solution {
        self.answer(c, with(polars, |look| self.run(c, wind, look)), polars.is_some())
    }

    pub(crate) fn answer(&self, c: &Condition, o: Outcome, polars: bool) -> Solution {
        let mut strips = Strips::default();
        let mut corners = Vec::with_capacity(12 * self.size());
        let mut dcp = Vec::with_capacity(self.size());
        for &(i, image) in &self.order {
            let (s, side) = (&self.strips[i], image as usize);
            let l = &o.local[i][side];
            let place = |v: V3| if image { mirror(v) } else { v };
            strips.surface.push(s.sheet as u8);
            strips.y.push(if image || s.left { -s.s } else { s.s } as f32);
            strips.at.extend(place(s.quarter).map(|v| v as f32));
            strips.chord.push(s.chord as f32);
            strips.width.push(s.width as f32);
            strips.cl.push((2.0 * l.gamma / (l.speed * s.chord)) as f32);
            strips.cd.push(l.cd as f32);
            let flaps: f64 = s.hinged.iter().map(|h| h.moment * c.controls[h.control] * h.sense[side]).sum();
            strips.cm.push((flaps + if polars { l.cm } else { s.plane.moment }) as f32);
            strips.alpha_i.push((0.5 * o.down[side][i] / (s.width * l.speed)) as f32);
            strips.reynolds.push(l.reynolds as f32);
            strips.alpha.push(l.alpha as f32);
            strips.stalled.push(l.stalled as u8);
            strips.foils.push(s.foils);
            if o.circulation[0].is_empty() {
                continue;
            }
            let end = self.panels[s.first..].iter().take_while(|p| p.strip == i).count() + s.first;
            for (p, g) in self.panels[s.first..end].iter().zip(&o.circulation[side][s.first..end]) {
                let order = if image { [1, 0, 3, 2] } else { [0, 1, 2, 3] };
                corners.extend(order.iter().flat_map(|&k| place(p.corners[k])).map(|v| v as f32));
                dcp.push((2.0 * g / (p.length * l.speed)) as f32);
            }
        }
        Solution { loads: o.loads, coefficients: self.coefficients(c, &o), strips, corners, dcp, settled: o.settled }
    }

    fn coefficients(&self, c: &Condition, o: &Outcome) -> Coefficients {
        let r = self.reference;
        let q = 0.5 * c.air.density * c.speed * c.speed * r.area;
        let (sa, ca) = c.alpha.sin_cos();
        let drag = unit(c.stream());
        let lift = [-sa, 0.0, ca];
        let l = dot(o.loads.force, lift) / q;
        let m = o.loads.moment;
        let induced = o.induced / q;
        Coefficients {
            lift: l,
            drag: dot(o.loads.force, drag) / q,
            induced,
            near: o.near / q,
            viscous: o.profile / q,
            side: dot(o.loads.force, cross(lift, drag)) / q,
            roll: -m[0] / (q * r.span),
            pitch: m[1] / (q * r.mac),
            yaw: -m[2] / (q * r.span),
            e: if induced > 1e-12 { l * l * r.area / (PI * r.span * r.span * induced) } else { 0.0 },
        }
    }
}

pub(crate) fn split<S>(sides: &Sides<f64>, rows: usize, odd: &S, even: Option<&S>, f: impl Fn(&S, &[f64]) -> Vec<f64>) -> Sides<f64> {
    let mut right = sides[0].clone();
    let Some(even) = even else {
        return [f(odd, &right), Vec::new()];
    };
    let mean: Vec<f64> = right.iter().zip(&sides[1]).map(|(r, l)| 0.5 * (r + l)).collect();
    for (r, l) in right.iter_mut().zip(&sides[1]) {
        *r = 0.5 * (*r - l);
    }
    // straight flight has no odd part
    let mut right = if right.iter().any(|v| *v != 0.0) { f(odd, &right) } else { vec![0.0; rows] };
    let mean = f(even, &mean);
    let mut left = Vec::with_capacity(mean.len());
    for (r, e) in right.iter_mut().zip(&mean) {
        left.push(e - *r);
        *r += e;
    }
    [right, left]
}

pub(crate) fn onset<'a>(c: &'a Condition, wind: &'a dyn Fn(V3) -> V3) -> impl Fn(V3, usize) -> V3 + 'a {
    let free = c.stream();
    move |p, side| {
        let at = if side == 1 { mirror(p) } else { p };
        let v = add(sub(free, cross(c.omega, sub(at, c.about))), wind(at));
        if side == 1 { mirror(v) } else { v }
    }
}

/// Anderson's acceleration of a fixed point iteration (J. ACM 12 (1965) 547).
#[derive(Default)]
struct Mixer {
    at: Vec<f64>,
    off: Vec<f64>,
    past: Vec<[Vec<f64>; 2]>,
    changes: Vec<[Vec<f64>; 2]>,
    worst: f64,
}

impl Mixer {
    fn advance(&mut self, worst: f64) {
        if let Some([at, off]) = self.past.pop() {
            if worst > 2.0 * self.worst {
                self.changes.clear();
            } else {
                let less = |a: &[f64], b: Vec<f64>| a.iter().zip(b).map(|(a, b)| a - b).collect();
                self.changes.push([less(&self.at, at), less(&self.off, off)]);
                if self.changes.len() > MEMORY {
                    self.changes.remove(0);
                }
            }
        }
        self.worst = worst;
        self.past.push([self.at.clone(), self.off.clone()]);
        let m = self.changes.len();
        let mut mix: Vec<f64> = self.changes.iter().map(|c| product(&c[1], &self.off)).collect();
        let mut a = vec![0.0; m * m];
        for i in 0..m {
            for j in 0..=i {
                a[i * m + j] = product(&self.changes[i][1], &self.changes[j][1]);
                a[j * m + i] = a[i * m + j];
            }
        }
        for i in 0..m {
            a[i * m + i] *= 1.0 + 1e-10;
        }
        match Lu::new(a, m) {
            Some(lu) => lu.solve(&mut mix),
            None => mix.fill(0.0),
        }
        for k in 0..self.at.len() {
            let back: f64 = self.changes.iter().zip(&mix).map(|(c, w)| w * (c[0][k] + c[1][k])).sum();
            self.at[k] += (self.off[k] - back).clamp(-0.1, 0.1);
        }
    }
}

pub(crate) type Look<'a> = &'a dyn Fn(u64, f64, f64) -> Section;

struct Cut {
    cl: f64,
    cd: f64,
    cm: f64,
}

const STEPS: usize = 60;
const MEMORY: usize = 5;
/// Pull between neighbouring strips once they are bent by more than BENT. Without it a stalled wing settles in a sawtooth.
const SMOOTH: f64 = 2.0;
const BENT: f64 = 0.05;

pub(crate) fn rows(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.chunks_exact(b.len()).map(|row| product(row, b)).collect()
}

pub(crate) fn with<R>(polars: Option<&PolarSet>, f: impl FnOnce(Option<Look>) -> R) -> R {
    match polars {
        Some(p) => f(Some(&|key, reynolds, alpha| p.at(key, reynolds, alpha))),
        None => f(None),
    }
}
