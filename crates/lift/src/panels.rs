#![allow(clippy::needless_range_loop)]

use crate::cut::{Cut, weights};
use crate::geometry::{Geometry, Profile, Sheet};
use crate::kernel::{leg, quad, segment};
use crate::lattice::{Lattice, Outcome, Sides, Total, onset, rows, split, with};
use crate::mesh::{around, sections, within};
use crate::vector::*;
use crate::{Condition, Loads, Solution, V3};
use model::SurfaceRole;
use num::linalg::Lu;
use std::f64::consts::PI;
use std::sync::OnceLock;
use viscous::PolarSet;

type Place = (usize, bool);

struct Panel {
    corners: [V3; 4],
    centre: V3,
    normal: V3,
    area: f64,
    middle: V3,
    reach: f64,
    piece: usize,
    strip: Option<usize>,
    chord: [f64; 2],
    next: [[Option<Place>; 2]; 2],
    slope: Vec<(Place, V3)>,
    buried: bool,
    /// touches another piece, its pressure means nothing
    cut: bool,
}

struct Wake {
    ends: [V3; 2],
    sheet: usize,
    core: f64,
    jump: Vec<(Place, f64)>,
}

struct System {
    lu: Lu,
    source: Vec<f64>,
    bend: Vec<f64>,
    turn: Vec<f64>,
}

/// Sources and doublets on the real surface, potential zero inside (Morino and Kuo, AIAA Journal 12 (1974) 191; Maskew, NASA CR 4023).
/// Wakes leave along x like in the lattice. The wake of one surface reaches the others as a velocity, so it may cut through them.
pub struct Panels {
    lattice: Lattice,
    cuts: Vec<Cut>,
    up: Vec<V3>,
    panels: Vec<Panel>,
    wakes: Vec<Wake>,
    images: bool,
    wash: [Vec<V3>; 2],
    odd: OnceLock<System>,
    even: OnceLock<System>,
    grid: Vec<Grid>,
}

struct Grid {
    first: usize,
    left: bool,
    rows: usize,
    columns: usize,
}

#[derive(Default)]
pub struct Skin {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
    pub cp: Vec<f32>,
}

fn panel(corners: [V3; 4], piece: usize, strip: Option<usize>, chord: [f64; 2]) -> Panel {
    let across = cross(sub(corners[2], corners[0]), sub(corners[3], corners[1]));
    let centre = scale(add(add(corners[0], corners[1]), add(corners[2], corners[3])), 0.25);
    let half = |a: usize, b: usize| 0.5 * norm(cross(sub(corners[a], corners[0]), sub(corners[b], corners[0])));
    let (p, q) = (half(1, 2), half(2, 3));
    let third = |a: usize, b: usize| scale(add(corners[0], add(corners[a], corners[b])), 1.0 / 3.0);
    let middle = if p + q > 0.0 { lerp(third(1, 2), third(2, 3), q / (p + q)) } else { centre };
    let reach = FAR * FAR * corners.iter().map(|&c| dot(sub(c, middle), sub(c, middle))).fold(0.0, f64::max);
    Panel { corners, centre, normal: unit(across), area: 0.5 * norm(across), middle, reach, piece, strip, chord, next: [[None; 2]; 2], slope: Vec::new(), buried: false, cut: false }
}

fn marks(geometry: &Geometry) -> Vec<Vec<f64>> {
    let rows: Vec<Vec<[f64; 5]>> = geometry.bodies.iter().map(|b| sections(b, 60)).collect();
    let one = |sheet: &Sheet| {
        let inside = |s: f64| {
            let (i, t) = sheet.locate(s);
            let p = sheet.point(i, t, 0.6, Profile::camber);
            geometry.bodies.iter().zip(&rows).any(|(b, r)| within(b, r, p))
        };
        let length = sheet.length();
        let mut out = Vec::new();
        for k in 0..100 {
            let (mut a, mut b) = (length * k as f64 / 100.0, length * (k + 1) as f64 / 100.0);
            let first = inside(a);
            if first == inside(b) {
                continue;
            }
            for _ in 0..30 {
                let m = 0.5 * (a + b);
                *(if inside(m) == first { &mut a } else { &mut b }) = m;
            }
            out.push(a);
        }
        out
    };
    geometry.sheets.iter().map(one).collect()
}

const FAR: f64 = 8.0;

impl Panel {
    fn seen(&self, p: V3) -> (f64, f64) {
        let r = sub(p, self.middle);
        let d2 = dot(r, r);
        if d2 < self.reach {
            return quad(p, &self.corners, self.normal);
        }
        let s = self.area / d2.sqrt();
        (s * dot(r, self.normal) / d2, s)
    }
}

impl Panels {
    pub fn new(geometry: &Geometry) -> Panels {
        Panels::with(geometry, 1.0)
    }

    pub fn with(geometry: &Geometry, fine: f64) -> Panels {
        let lattice = Lattice::cut(geometry, geometry, fine, false, &marks(geometry));
        let images = lattice.paired_strips > 0;
        let mut p = Panels {
            cuts: Vec::new(),
            up: Vec::new(),
            panels: Vec::new(),
            wakes: Vec::new(),
            images,
            wash: [Vec::new(), Vec::new()],
            odd: OnceLock::new(),
            even: OnceLock::new(),
            grid: Vec::new(),
            lattice,
        };
        p.sheets(geometry, fine);
        p.bodies(geometry, fine);
        p.bury();
        p.slopes();
        let far = |w: &Wake, at: V3| add(segment(at, w.ends[0], w.ends[1], w.core), sub(leg(at, w.ends[1], w.core), leg(at, w.ends[0], w.core)));
        for q in &p.panels {
            for w in &p.wakes {
                let foreign = w.sheet != q.piece;
                p.wash[0].push(if foreign { far(w, q.centre) } else { [0.0; 3] });
                p.wash[1].push(if foreign && images { mirror(far(w, mirror(q.centre))) } else { [0.0; 3] });
            }
        }
        p
    }

    pub fn size(&self) -> usize {
        self.panels.len() * if self.images { 2 } else { 1 }
    }

    pub fn lattice(&self) -> &Lattice {
        &self.lattice
    }

    fn sheets(&mut self, geometry: &Geometry, fine: f64) {
        let count = self.lattice.strips.len();
        let mut from = 0;
        while from < count {
            let (index, left) = (self.lattice.strips[from].sheet, self.lattice.strips[from].left);
            let to = (from..count).find(|&i| self.lattice.strips[i].sheet != index || self.lattice.strips[i].left != left).unwrap_or(count);
            let sheet = &geometry.sheets[index];
            let m = (fine * if sheet.role == SurfaceRole::Wing { 22.0 } else { 14.0 }).round() as usize;
            let x: Vec<f64> = (0..=m).map(|k| 0.5 * (1.0 - (PI * k as f64 / m as f64).cos())).collect();
            // a fin on the centre line is its own mirror image, one of its sides is enough
            let half = self.images && from >= self.lattice.paired_strips;
            let nodes = if half { m } else { 2 * m };
            let ring = |k: usize| if k <= m { (x[m - k], false) } else { (x[k - m], true) };
            let sharp = |q: &Profile, x: f64, upper: bool| {
                let gap = 0.5 * x * (q.upper(1.0) - q.lower(1.0));
                if upper { q.upper(x) - gap } else { q.lower(x) + gap }
            };
            let on = |s: f64, x: f64, side: usize, z: &dyn Fn(&Profile, f64) -> f64| {
                let (mut i, mut t) = sheet.locate(s);
                if side == 1 && t == 0.0 && i > 0 {
                    (i, t) = (i - 1, 1.0);
                }
                let v = sheet.point(i, t, x, z);
                if left { mirror(v) } else { v }
            };
            let line = |s: f64, side: usize| -> Vec<V3> {
                (0..=nodes).map(ring).map(|(x, upper)| on(s, x, side, &|q, x| sharp(q, x, upper))).collect()
            };
            let turn = |c: [V3; 4]| if left { [c[0], c[3], c[2], c[1]] } else { c };
            let first = self.panels.len();
            self.grid.push(Grid { first, left, rows: to - from, columns: nodes });
            for i in from..to {
                let s = &self.lattice.strips[i];
                let (a, b) = (line(s.from, 0), line(s.from + s.width, 1));
                for k in 0..nodes {
                    let (p, q) = (ring(k).0, ring(k + 1).0);
                    self.panels.push(panel(turn([a[k], a[k + 1], b[k + 1], b[k]]), index, Some(i), [p.min(q), p.max(q)]));
                    let own = self.panels.len() - 1;
                    // where the lattice has its control points; in the middle of the strips the tips would carry too much
                    self.panels[own].centre = lerp(scale(add(a[k], a[k + 1]), 0.5), scale(add(b[k], b[k + 1]), 0.5), (s.s - s.from) / s.width);
                    let next = &mut self.panels[own].next;
                    next[0][0] = (k > 0).then(|| (own - 1, false));
                    next[0][1] = if k + 1 < nodes { Some((own + 1, false)) } else { half.then_some((own, true)) };
                    next[1][0] = if i > from { Some((own - nodes, false)) } else { (sheet.joined && self.images).then_some((own, true)) };
                    next[1][1] = (i + 1 < to).then(|| (own + nodes, false));
                }
                let base = first + (i - from) * nodes;
                let more = (x[m] - x[m - 1]) / (x[m] - x[m - 2]);
                let [upper, next] = if half { [(base, true), (base + 1, true)] } else { [(base + nodes - 1, false), (base + nodes - 2, false)] };
                let jump = vec![(upper, 1.0 + more), (next, -more), ((base, false), -1.0 - more), ((base + 1, false), more)];
                let tail = [a[0], b[0]];
                let ends = if left { [tail[1], tail[0]] } else { tail };
                let core = self.lattice.edges[s.edges[0]].core.max(self.lattice.edges[s.edges[1]].core);
                self.wakes.push(Wake { ends, sheet: index, core, jump });

                let (panel, t) = sheet.locate(s.s);
                let ribs = [&sheet.ribs[panel].profile, &sheet.ribs[panel + 1].profile];
                let mean: Vec<[f64; 2]> = (0..=2 * m)
                    .map(ring)
                    .map(|(x, upper)| [x, sharp(ribs[0], x, upper) * (1.0 - s.blend) + sharp(ribs[1], x, upper) * s.blend])
                    .collect();
                self.cuts.push(Cut::new(&mean));
                let chord = sub(sheet.point(panel, t, 1.0, Profile::camber), sheet.point(panel, t, 0.0, Profile::camber));
                self.up.push(unit(cross(if left { mirror(chord) } else { chord }, s.along)));
            }
            let ends = [(to - 1, 1), (from, 0)];
            for (i, side) in &ends[..if sheet.joined { 1 } else { 2 }] {
                let s = &self.lattice.strips[*i];
                let at = if *side == 1 { s.from + s.width } else { s.from };
                let low: Vec<V3> = x.iter().map(|&x| on(at, x, *side, &|q, x| sharp(q, x, false))).collect();
                let top: Vec<V3> = x.iter().map(|&x| if half { on(at, x, *side, &Profile::camber) } else { on(at, x, *side, &|q, x| sharp(q, x, true)) }).collect();
                let first = self.panels.len();
                self.grid.push(Grid { first, left, rows: 1, columns: m });
                for k in 0..m {
                    let c = [low[k], top[k], top[k + 1], low[k + 1]];
                    let c = if *side == 1 { c } else { [c[0], c[3], c[2], c[1]] };
                    let own = self.panels.len();
                    let mut p = panel(turn(c), index, Some(*i), [x[k], x[k + 1]]);
                    p.next[0] = [(k > 0).then(|| (own - 1, false)), (k + 1 < m).then(|| (own + 1, false))];
                    self.panels.push(p);
                }
            }
            from = to;
        }
        if !self.images {
            for g in 0..self.panels.len() {
                let p = &self.panels[g];
                let Some(strip) = p.strip.map(|i| &self.lattice.strips[i]) else { continue };
                if p.next[1][0].is_some() || p.next[1][1].is_none() || !geometry.sheets[p.piece].joined || strip.from > 0.0 {
                    continue;
                }
                let other = mirror(p.centre);
                self.panels[g].next[1][0] = (0..self.panels.len()).find(|&k| norm(sub(self.panels[k].centre, other)) < 1e-12 && k != g).map(|k| (k, false));
            }
        }
    }

    fn bodies(&mut self, geometry: &Geometry, fine: f64) {
        for (index, b) in geometry.bodies.iter().enumerate() {
            let centred = b.position[1].abs() < 1e-9;
            let twin = |o: &model::Body| norm(sub(mirror(o.position), b.position)) < 1e-9 && o.sections == b.sections;
            // of two booms the right one is enough; without its twin a body does not fit into a mirrored flow
            if self.images && !centred && (b.position[1] < 0.0 || !geometry.bodies.iter().any(twin)) {
                continue;
            }
            let mut rows = sections(b, (22.0 * fine).round() as usize);
            if rows.len() < 2 {
                continue;
            }
            for (i, at) in [(rows.len() - 1, rows.len()), (0, 0)] {
                if rows[i][2] * rows[i][3] > 0.0 {
                    let [x, z, _, _, square] = rows[i];
                    rows.insert(at, [x, z, 0.0, 0.0, square]);
                }
            }
            let half = self.images && centred;
            let columns = (fine * if half { 8.0 } else { 16.0 }).round() as usize;
            let turn = if half { PI } else { 2.0 * PI };
            let rings: Vec<Vec<V3>> =
                rows.iter().map(|r| (0..=columns).map(|k| around(b, r, -0.5 * PI + turn * k as f64 / columns as f64)).collect()).collect();
            let first = self.panels.len();
            let last = rings.len() - 2;
            for (i, w) in rings.windows(2).enumerate() {
                for k in 0..columns {
                    let own = self.panels.len();
                    let mut p = panel([w[0][k], w[0][k + 1], w[1][k + 1], w[1][k]], geometry.sheets.len() + index, None, [0.0, 1.0]);
                    let round = |k: usize| (first + i * columns + k % columns, false);
                    p.next[0] = if half {
                        [Some(if k > 0 { (own - 1, false) } else { (own, true) }), Some(if k + 1 < columns { (own + 1, false) } else { (own, true) })]
                    } else {
                        [Some(round(k + columns - 1)), Some(round(k + 1))]
                    };
                    let lid = |i: usize| rows[i][2] * rows[i][3] == 0.0 && rows[i + 1][0] == rows[i][0] || rows[i + 1][2] * rows[i + 1][3] == 0.0 && rows[i + 1][0] == rows[i][0];
                    let joins = |j: usize| lid(i) == lid(j);
                    p.next[1] = [(i > 0 && joins(i - 1)).then(|| (own - columns, false)), (i < last && joins(i + 1)).then_some((own + columns, false))];
                    self.panels.push(p);
                }
            }
            self.grid.push(Grid { first, left: false, rows: last + 1, columns });
        }
    }

    fn bury(&mut self) {
        let pieces = self.panels.iter().map(|p| p.piece + 1).max().unwrap_or(0);
        let mut boxes = vec![[[f64::MAX; 3], [f64::MIN; 3]]; pieces];
        for p in &self.panels {
            for c in p.corners {
                for k in 0..3 {
                    boxes[p.piece][0][k] = boxes[p.piece][0][k].min(c[k]);
                    boxes[p.piece][1][k] = boxes[p.piece][1][k].max(c[k]);
                }
            }
        }
        if self.images {
            boxes.iter_mut().for_each(|b| b[0][1] = -b[1][1]);
        }
        for i in 0..self.panels.len() {
            let p = &self.panels[i];
            let inside = |at: V3| {
                (0..pieces).filter(|&k| k != p.piece && (0..3).all(|a| boxes[k][0][a] < at[a] && at[a] < boxes[k][1][a])).any(|k| {
                    let seen = |p: V3| self.panels.iter().filter(|q| q.piece == k).map(|q| q.seen(p).0).sum::<f64>();
                    seen(at) + if self.images { seen(mirror(at)) } else { 0.0 } < -2.0 * PI
                })
            };
            let buried = inside(p.centre);
            let cut = buried || p.corners.iter().any(|&c| inside(lerp(p.centre, c, 0.8)));
            (self.panels[i].buried, self.panels[i].cut) = (buried, cut);
        }
        let hidden: Vec<bool> = self.wakes.iter().map(|w| w.jump.iter().all(|&((j, _), _)| self.panels[j].buried)).collect();
        for i in (0..hidden.len()).filter(|&i| hidden[i]) {
            let same = |&j: &usize| !hidden[j] && self.wakes[j].sheet == self.wakes[i].sheet && self.lattice.strips[j].left == self.lattice.strips[i].left;
            if let Some(j) = (0..hidden.len()).filter(same).min_by_key(|&j| j.abs_diff(i)) {
                self.wakes[i].jump = self.wakes[j].jump.clone();
                self.lattice.buried[i] = true;
            }
        }
    }

    fn slopes(&mut self) {
        let at = |p: Place| if p.1 { mirror(self.panels[p.0].centre) } else { self.panels[p.0].centre };
        let step = |p: Place, k: usize, d: usize| {
            let (i, image) = p;
            self.panels[i].next[k][d].filter(|q| !self.panels[q.0].cut).map(|(j, other)| (j, other != image))
        };
        let mut all = Vec::with_capacity(self.panels.len());
        for (i, p) in self.panels.iter().enumerate() {
            if p.cut {
                all.push(Vec::new());
                continue;
            }
            let own = (i, false);
            let mut lines: Vec<(Vec<(Place, f64)>, V3)> = Vec::new();
            for k in 0..2 {
                let (before, after) = (step(own, k, 0), step(own, k, 1));
                let line = match (before, after) {
                    (Some(a), Some(b)) => vec![a, own, b],
                    (None, Some(b)) => [Some(own), Some(b), step(b, k, 1)].into_iter().flatten().collect(),
                    (Some(a), None) => [Some(own), Some(a), step(a, k, 0)].into_iter().flatten().collect(),
                    _ => continue,
                };
                let mut s = vec![0.0];
                for w in line.windows(2) {
                    s.push(s.last().unwrap() + norm(sub(at(w[1]), at(w[0]))));
                }
                let here = s[line.iter().position(|q| *q == own).unwrap()];
                let w = if line.len() == 3 { weights([s[0], s[1], s[2]], here).to_vec() } else { vec![-1.0 / s[1], 1.0 / s[1]] };
                let tangent = line.iter().zip(&w).fold([0.0; 3], |t, (q, w)| mad(t, at(*q), *w));
                lines.push((line.into_iter().zip(w).collect(), tangent));
            }
            let n = p.normal;
            let mut slope: Vec<(Place, V3)> = Vec::new();
            let mut put = |line: &[(Place, f64)], along: V3| slope.extend(line.iter().map(|&(q, w)| (q, scale(along, w))));
            match &lines[..] {
                [(a, ta), (b, tb)] => {
                    let volume = dot(n, cross(*ta, *tb));
                    put(a, scale(cross(*tb, n), 1.0 / volume));
                    put(b, scale(cross(n, *ta), 1.0 / volume));
                }
                [(a, t)] => {
                    let t = mad(*t, n, -dot(*t, n));
                    put(a, scale(t, 1.0 / dot(t, t)));
                }
                _ => {}
            }
            all.push(slope);
        }
        self.panels.iter_mut().zip(all).for_each(|(p, s)| p.slope = s);
    }

    /// `sign` is 1 for the flow that is its own mirror image, -1 for its opposite.
    fn system(&self, sign: f64) -> System {
        let n = self.panels.len();
        // the wake of a fin on the centre line has nothing to do with symmetric flow
        let wakes = if sign > 0.0 { self.lattice.paired_strips } else { self.wakes.len() };
        let all = self.wakes.len();
        let mut a = vec![0.0; n * n];
        let mut source = vec![0.0; n * n];
        let mut behind = vec![0.0; wakes];
        let reach = 100.0 * self.lattice.reference().span;
        let sheets: Vec<[V3; 4]> = self.wakes.iter().map(|w| [w.ends[0], mad(w.ends[0], [1.0, 0.0, 0.0], reach), mad(w.ends[1], [1.0, 0.0, 0.0], reach), w.ends[1]]).collect();
        let tops: Vec<V3> = sheets.iter().map(|c| unit(cross(sub(c[2], c[0]), sub(c[3], c[1])))).collect();
        let wash: Vec<f64> = (0..n * wakes)
            .map(|k| {
                let (j, w) = (k / wakes, k % wakes);
                let image = if w < self.lattice.paired_strips { sign } else { 0.0 };
                dot(self.panels[j].normal, mad(self.wash[0][j * all + w], self.wash[1][j * all + w], image))
            })
            .collect();
        for (i, p) in self.panels.iter().enumerate() {
            let row = &mut a[i * n..(i + 1) * n];
            let sources = &mut source[i * n..(i + 1) * n];
            let twin = mirror(p.centre);
            for (j, q) in self.panels.iter().enumerate() {
                let (mut d, mut s) = q.seen(p.centre);
                if i == j {
                    d = -2.0 * PI;
                }
                if self.images {
                    let (d2, s2) = q.seen(twin);
                    d += sign * d2;
                    s += sign * s2;
                }
                row[j] = d;
                sources[j] = if q.buried { 0.0 } else { s };
            }
            behind.fill(0.0);
            for (w, wake) in self.wakes[..wakes].iter().enumerate() {
                if wake.sheet == p.piece {
                    behind[w] = quad(p.centre, &sheets[w], tops[w]).0;
                    if w < self.lattice.paired_strips {
                        behind[w] += sign * quad(twin, &sheets[w], tops[w]).0;
                    }
                }
            }
            for (s, w) in sources.iter().zip(wash.chunks_exact(wakes.max(1))) {
                behind.iter_mut().zip(w).for_each(|(b, w)| *b += s * w);
            }
            for (w, b) in behind.iter().enumerate() {
                for &((j, image), k) in &self.wakes[w].jump {
                    row[j] += b * k * if image { sign } else { 1.0 };
                }
            }
        }
        let lu = Lu::new(a, n).expect("closed surfaces");
        let mut bend = vec![0.0; n * wakes];
        for w in 0..wakes {
            let mut rhs: Vec<f64> = vec![0.0; n];
            for (j, q) in self.panels.iter().enumerate().filter(|(_, q)| q.strip == Some(w)) {
                let k = dot(q.normal, self.up[w]);
                rhs.iter_mut().enumerate().for_each(|(i, r)| *r -= source[i * n + j] * k);
            }
            lu.solve(&mut rhs);
            rhs.iter().enumerate().for_each(|(i, v)| bend[i * wakes + w] = *v);
        }
        let mut turn = vec![0.0; wakes * wakes];
        for w in 0..wakes {
            for &((j, image), k) in &self.wakes[w].jump {
                let k = if image { k * sign } else { k };
                (0..wakes).for_each(|o| turn[w * wakes + o] += k * bend[j * wakes + o]);
            }
        }
        System { lu, source, bend, turn }
    }

    fn split(&self, sides: &Sides<f64>, rows: usize, f: impl Fn(&System, &[f64]) -> Vec<f64>) -> Sides<f64> {
        let odd = || self.odd.get_or_init(|| self.system(if self.images { -1.0 } else { 0.0 }));
        let even = || self.even.get_or_init(|| self.system(1.0));
        let f = |which: &bool, b: &[f64]| f(if *which { odd() } else { even() }, b);
        split(sides, rows, &true, self.images.then_some(&false), f)
    }

    fn jumps(&self, potential: &Sides<f64>) -> Vec<[f64; 2]> {
        let read = |side: usize, (j, image): Place| potential[if image { 1 - side } else { side }][j];
        self.wakes
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let mut both = [0.0; 2];
                for side in 0..self.lattice.halves(i) {
                    both[side] = w.jump.iter().map(|&(p, k)| k * read(side, p)).sum();
                }
                both
            })
            .collect()
    }

    pub fn solve(&self, c: &Condition, polars: Option<&PolarSet>) -> (Solution, Skin) {
        let wind = |_: V3| [0.0; 3];
        let onset = onset(c, &wind);
        let n = self.panels.len();
        let sides = if self.images { 2 } else { 1 };
        let strips = &self.lattice.strips;
        let paired = self.lattice.paired_strips;
        // on a fin on the centre line the image turns the other way
        let fin = |p: &Panel| p.strip.is_some_and(|i| i >= paired);
        let mut flow: Sides<V3> = [Vec::new(), Vec::new()];
        let mut sigma: Sides<f64> = [Vec::new(), Vec::new()];
        for p in &self.panels {
            for side in 0..sides {
                let mut normal = p.normal;
                for h in p.strip.iter().flat_map(|&i| &strips[i].hinged) {
                    let share = ((p.chord[1] - h.hinge) / (p.chord[1] - p.chord[0])).clamp(0.0, 1.0);
                    let sense = if fin(p) { h.sense[0] * [1.0, -1.0][side] } else { h.sense[side] };
                    normal = mad(normal, cross(h.line, p.normal), share * sense * c.controls[h.control]);
                }
                let v = onset(p.centre, side);
                flow[side].push(v);
                sigma[side].push(-dot(v, normal));
            }
        }
        let mut potential = self.split(&sigma, n, |s, b| {
            let mut r = rows(&s.source, b);
            s.lu.solve(&mut r);
            r
        });
        let mut local = self.lattice.locals(c, &onset);
        let gamma = |potential: &Sides<f64>, local: &mut Vec<[crate::lattice::Local; 2]>| {
            local.iter_mut().zip(self.jumps(potential)).for_each(|(l, g)| (l[0].gamma, l[1].gamma) = (g[0], g[1]));
        };
        gamma(&potential, &mut local);
        let mut settled = true;
        with(polars, |look| {
            let Some(look) = look else { return };
            let turned;
            (turned, settled) = self.lattice.settle(look, &mut local, &|i| &self.cuts[i].plane, &|t| self.split(t, strips.len(), |s, b| rows(&s.turn, b)));
            let more = self.split(&turned, n, |s, b| rows(&s.bend, b));
            for (g, m) in potential.iter_mut().zip(&more) {
                g.iter_mut().zip(m).for_each(|(g, m)| *g += m);
            }
            gamma(&potential, &mut local);
            for (i, p) in self.panels.iter().enumerate() {
                let Some(strip) = p.strip else { continue };
                for side in 0..sides {
                    let k = if fin(p) { [1.0, -1.0][side] * turned[0][strip] } else { turned[side][strip] };
                    flow[side][i] = mad(flow[side][i], self.up[strip], k);
                }
            }
        });

        let q = 0.5 * c.air.density;
        let all = self.wakes.len();
        let mut total = Total { force: [0.0; 3], moment: [0.0; 3], about: c.about };
        let mut cp: Sides<f64> = [vec![0.0; n], vec![0.0; n]];
        for (i, p) in self.panels.iter().enumerate() {
            for side in 0..sides {
                let mut v = flow[side][i];
                let still = dot(v, v);
                for &((j, image), w) in &p.slope {
                    v = mad(v, w, potential[if image { 1 - side } else { side }][j]);
                }
                for w in 0..all {
                    let [here, there] = if w < paired { [local[w][side].gamma, local[w][1 - side].gamma] } else { [local[w][0].gamma; 2] };
                    if w < paired || side == 0 {
                        v = mad(v, self.wash[0][i * all + w], here);
                    }
                    if w < paired || side == 1 {
                        v = mad(v, self.wash[1][i * all + w], there);
                    }
                }
                v = mad(v, p.normal, -dot(v, p.normal));
                let pressure = q * (still - dot(v, v));
                if !p.cut {
                    total.put(scale(p.normal, -pressure * p.area), p.centre, side);
                }
                cp[side][i] = pressure / (q * c.speed * c.speed);
            }
        }
        for side in 0..sides {
            let borrowed: Vec<(usize, f64)> = (0..n)
                .filter(|&i| self.panels[i].cut && !self.panels[i].buried)
                .map(|i| {
                    let near: Vec<f64> =
                        self.panels[i].next.iter().flatten().flatten().filter(|q| !self.panels[q.0].cut).map(|q| cp[if q.1 { 1 - side } else { side }][q.0]).collect();
                    (i, near.iter().sum::<f64>() / near.len().max(1) as f64)
                })
                .collect();
            borrowed.into_iter().for_each(|(i, v)| cp[side][i] = v);
        }
        let direction = unit(c.stream());
        let near = dot(total.force, direction);
        let (down, induced) = self.lattice.far(&local, c.air.density);
        let (mut profile, stalled) = self.lattice.sections(c, polars.is_some(), &local, &|i, alpha| self.cuts[i].moment(alpha), &mut total);
        for hull in self.lattice.hulls.iter().filter(|_| polars.is_some()) {
            let (load, drag) = hull.friction(c);
            total.put(load.force, load.at, 0);
            profile += drag;
        }
        let force = mad(total.force, direction, induced - near);
        let loads = Loads { force, moment: total.moment, stalled };
        let outcome = Outcome { loads, induced, near, profile, circulation: [Vec::new(), Vec::new()], local, down, settled };
        (self.lattice.answer(c, outcome, polars.is_some()), self.skin(&cp))
    }

    fn skin(&self, cp: &Sides<f64>) -> Skin {
        let mut skin = Skin::default();
        for (g, side) in self.grid.iter().flat_map(|g| (0..if self.images { 2 } else { 1 }).map(move |side| (g, side))) {
            let place = |v: V3| if side == 1 { mirror(v) } else { v };
            let at = |r: usize, k: usize| g.first + r * g.columns + k;
            let base = (skin.cp.len()) as u32;
            for r in 0..=g.rows {
                for k in 0..=g.columns {
                    let near: Vec<(usize, usize)> = [(r.wrapping_sub(1), k.wrapping_sub(1)), (r.wrapping_sub(1), k), (r, k.wrapping_sub(1)), (r, k)]
                        .into_iter()
                        .filter(|&(r, k)| r < g.rows && k < g.columns)
                        .collect();
                    let open: Vec<usize> = near.iter().map(|&(r, k)| at(r, k)).filter(|&p| !self.panels[p].buried).collect();
                    let (r1, k1) = near[0];
                    let corner = &self.panels[at(r1, k1)].corners;
                    let c = match (r > r1, k > k1) {
                        (false, false) => 0,
                        (false, true) => if g.left { 3 } else { 1 },
                        (true, true) => 2,
                        (true, false) => if g.left { 1 } else { 3 },
                    };
                    skin.positions.extend(place(corner[c]).map(|v| v as f32));
                    let normal = near.iter().fold([0.0; 3], |s, &(r, k)| add(s, self.panels[at(r, k)].normal));
                    skin.normals.extend(place(unit(normal)).map(|v| v as f32));
                    skin.cp.push((open.iter().map(|&p| cp[side][p]).sum::<f64>() / open.len().max(1) as f64) as f32);
                }
            }
            let columns = g.columns as u32 + 1;
            for r in 0..g.rows as u32 {
                for k in 0..g.columns as u32 {
                    let a = base + r * columns + k;
                    let q = [a, a + 1, a + 1 + columns, a + columns];
                    let order = if (side == 1) != g.left { [0, 2, 1, 0, 3, 2] } else { [0, 1, 2, 0, 2, 3] };
                    skin.indices.extend(order.map(|o| q[o]));
                }
            }
        }
        skin
    }
}
