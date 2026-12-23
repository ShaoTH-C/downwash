use crate::geometry::{Geometry, Profile, Sheet};
use crate::vector::*;
use crate::{Part, PartKind, Solid, V3};
use model::Body;
use std::f64::consts::PI;

#[derive(Default)]
struct Mesh {
    points: Vec<V3>,
    faces: Vec<[u32; 3]>,
}

#[derive(Clone, Copy)]
struct Detail {
    chord: usize,
    span: f64,
    tip: usize,
    hinge: usize,
    ring: usize,
    rows: usize,
}

fn detail(level: u32) -> Detail {
    match level {
        0 => Detail { chord: 14, span: 0.0, tip: 0, hinge: 4, ring: 16, rows: 24 },
        1 => Detail { chord: 28, span: 2.0, tip: 6, hinge: 8, ring: 32, rows: 64 },
        _ => Detail { chord: 40, span: 7.0, tip: 10, hinge: 10, ring: 48, rows: 140 },
    }
}

impl Mesh {
    fn push(&mut self, points: impl IntoIterator<Item = V3>) -> Vec<u32> {
        let first = self.points.len() as u32;
        self.points.extend(points);
        (first..self.points.len() as u32).collect()
    }

    fn face(&mut self, a: u32, b: u32, c: u32) {
        let [p, q, r] = [a, b, c].map(|i| self.points[i as usize].map(|v| v as f32));
        if p != q && q != r && r != p {
            self.faces.push([a, b, c]);
        }
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.face(a, b, c);
        self.face(a, c, d);
    }

    /// Quads between two rows of points, seen from the side where the first row runs to the right and the second lies above.
    fn strip(&mut self, low: &[u32], high: &[u32]) {
        for (l, h) in low.windows(2).zip(high.windows(2)) {
            self.quad(l[0], l[1], h[1], h[0]);
        }
    }

    fn flip(&mut self, from: usize) {
        for f in &mut self.faces[from..] {
            f.swap(1, 2);
        }
    }

    fn normals(&self) -> Vec<V3> {
        let mut n = vec![[0.0; 3]; self.points.len()];
        for f in &self.faces {
            let [a, b, c] = f.map(|i| self.points[i as usize]);
            let m = cross(sub(b, a), sub(c, a));
            for &i in f {
                n[i as usize] = add(n[i as usize], m);
            }
        }
        n.into_iter().map(unit).collect()
    }

    fn part(&self, id: String, kind: PartKind) -> Part {
        let normals = self.normals();
        let mut index = vec![u32::MAX; self.points.len()];
        let mut part = Part { id, kind, positions: Vec::new(), normals: Vec::new(), indices: Vec::with_capacity(3 * self.faces.len()), hinge: None, moves: Vec::new() };
        for &i in self.faces.iter().flatten() {
            let at = &mut index[i as usize];
            if *at == u32::MAX {
                *at = part.positions.len() as u32 / 3;
                part.positions.extend(self.points[i as usize].map(|v| v as f32));
                part.normals.extend(normals[i as usize].map(|v| v as f32));
            }
            part.indices.push(*at);
        }
        part
    }

    fn solid(&self, id: String) -> Solid {
        let origin = *self.points.first().unwrap_or(&[0.0; 3]);
        let mut volume = 0.0;
        let mut area = 0.0;
        let mut first = [0.0; 3];
        let mut second = [0.0; 6];
        const PAIRS: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2)];
        for f in &self.faces {
            let p = f.map(|i| sub(self.points[i as usize], origin));
            let v = dot(p[0], cross(p[1], p[2])) / 6.0;
            let sum = add(add(p[0], p[1]), p[2]);
            volume += v;
            area += 0.5 * norm(cross(sub(p[1], p[0]), sub(p[2], p[0])));
            first = mad(first, sum, v / 4.0);
            for (m, &(i, j)) in second.iter_mut().zip(&PAIRS) {
                let squares: f64 = p.iter().map(|q| q[i] * q[j]).sum();
                *m += v / 20.0 * (sum[i] * sum[j] + squares);
            }
        }
        if volume <= 0.0 {
            return Solid { id, volume: 0.0, area, centre: origin, inertia: [0.0; 6] };
        }
        let c = scale(first, 1.0 / volume);
        let mut inertia = [0.0; 6];
        for (k, &(i, j)) in PAIRS.iter().enumerate() {
            inertia[k] = second[k] / volume - c[i] * c[j];
        }
        Solid { id, volume, area, centre: add(origin, c), inertia }
    }
}

fn clip(p: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let area = |a: usize, b: usize, c: usize| (p[b][0] - p[a][0]) * (p[c][1] - p[a][1]) - (p[b][1] - p[a][1]) * (p[c][0] - p[a][0]);
    let mut left: Vec<usize> = (0..p.len()).collect();
    let mut out = Vec::with_capacity(p.len());
    while left.len() > 3 {
        let n = left.len();
        let corner = |i: usize| (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
        let free = |i: usize| {
            let (a, b, c) = corner(i);
            area(a, b, c) > 0.0
                && left.iter().all(|&k| {
                    k == a || k == b || k == c || p[k] == p[a] || p[k] == p[c] || !(area(a, b, k) >= 0.0 && area(b, c, k) >= 0.0 && area(c, a, k) >= 0.0)
                })
        };
        let round = |i: usize| {
            let (a, b, c) = corner(i);
            let d = |u: usize, v: usize| (p[u][0] - p[v][0]).hypot(p[u][1] - p[v][1]);
            area(a, b, c) / (d(a, b).max(d(b, c)).max(d(c, a))).powi(2)
        };
        let ear = (0..n).filter(|&i| free(i)).max_by(|&i, &j| round(i).total_cmp(&round(j)));
        // only slivers without area are left when there is no ear
        let i = ear.unwrap_or_else(|| (0..n).min_by(|&i, &j| round(i).abs().total_cmp(&round(j).abs())).unwrap());
        let (a, b, c) = corner(i);
        out.push([a, b, c]);
        left.remove(i);
    }
    out.push([left[0], left[1], left[2]]);
    out
}

struct Row {
    ring: Vec<V3>,
    panel: usize,
    t: f64,
    left: bool,
}

#[derive(Clone, PartialEq)]
struct Cut {
    column: usize,
    flaps: Vec<usize>,
}

struct Lofted<'a> {
    sheet: &'a Sheet,
    x: Vec<f64>,
    rows: Vec<Row>,
    cuts: Vec<Option<Cut>>,
    d: Detail,
}

impl Lofted<'_> {
    fn n(&self) -> usize {
        self.x.len() - 1
    }

    fn upper(&self, row: usize, j: usize) -> V3 {
        self.rows[row].ring[self.n() - j]
    }

    fn lower(&self, row: usize, j: usize) -> V3 {
        self.rows[row].ring[self.n() + j]
    }

    fn arc(&self, row: usize, column: usize) -> Vec<V3> {
        let (u, l) = (self.upper(row, column), self.lower(row, column));
        let ahead = scale(add(self.upper(row, column - 1), self.lower(row, column - 1)), 0.5);
        let mid = scale(add(u, l), 0.5);
        let half = scale(sub(u, l), 0.5);
        let forward = scale(unit(sub(ahead, mid)), 0.95 * norm(half));
        let k = self.d.hinge;
        (0..=k)
            .map(|i| match i {
                0 => u,
                i if i == k => l,
                i => {
                    let (sin, cos) = (PI * i as f64 / k as f64).sin_cos();
                    mad(mad(mid, half, cos), forward, sin)
                }
            })
            .collect()
    }

    fn wall(&self, mesh: &mut Mesh, row: usize, front: Option<usize>, back: Option<usize>) {
        let n = self.n();
        if back.is_none() {
            let mut up = Vec::new();
            let mut low = Vec::new();
            if let Some(f) = front {
                let arc = self.arc(row, f);
                let k = arc.len() - 1;
                for i in (1..=k / 2).rev() {
                    up.push(arc[i]);
                    low.push(arc[k - i]);
                }
            }
            for j in front.unwrap_or(0)..=n {
                up.push(self.upper(row, j));
                low.push(self.lower(row, j));
            }
            let (up, low) = (mesh.push(up), mesh.push(low));
            mesh.strip(&up, &low);
            return;
        }
        let back = back.unwrap();
        let mut edge = Vec::new();
        match front {
            Some(f) => edge.extend(self.arc(row, f)),
            None => edge.push(self.upper(row, 0)),
        }
        let first = front.unwrap_or(0) + 1;
        edge.extend((first..back).map(|j| self.lower(row, j)));
        let mut arc = self.arc(row, back);
        arc.reverse();
        edge.extend(arc);
        edge.extend((first..back).rev().map(|j| self.upper(row, j)));
        let aft = self.sheet.aft;
        let up = unit(sub(self.upper(row, n / 2), self.lower(row, n / 2)));
        let flat: Vec<[f64; 2]> = edge.iter().map(|&p| sub(p, edge[0])).map(|p| [dot(p, aft), dot(p, up)]).collect();
        let at = mesh.push(edge);
        for [a, b, c] in clip(&flat) {
            mesh.face(at[a], at[c], at[b]);
        }
    }

    fn wall_left(&self, mesh: &mut Mesh, row: usize, front: Option<usize>, back: Option<usize>) {
        let from = mesh.faces.len();
        self.wall(mesh, row, front, back);
        mesh.flip(from);
    }

    fn skin(&self, mesh: &mut Mesh, low: &[u32], high: &[u32], from: usize, to: usize, row: usize) {
        let n = self.n();
        mesh.strip(&high[n - to..=n - from], &low[n - to..=n - from]);
        mesh.strip(&high[n + from..=n + to], &low[n + from..=n + to]);
        if to == n {
            let edge = [self.lower(row, n), self.lower(row + 1, n), self.upper(row + 1, n), self.upper(row, n)];
            let e = mesh.push(edge);
            mesh.quad(e[0], e[1], e[2], e[3]);
        }
    }

    fn round_tip(&self, mesh: &mut Mesh, ring: &[u32], row: usize) {
        let n = self.n();
        let k = self.d.tip;
        let r = &self.rows[row];
        let out = if r.left { mirror(self.sheet.along[r.panel]) } else { self.sheet.along[r.panel] };
        let bow = |j: usize| {
            let (u, l) = (self.upper(row, j), self.lower(row, j));
            let (mid, half) = (scale(add(u, l), 0.5), scale(sub(u, l), 0.5));
            let depth = norm(half);
            (1..k).map(move |i| {
                let (sin, cos) = (PI * i as f64 / k as f64).sin_cos();
                mad(mad(mid, half, cos), out, depth * sin)
            })
        };
        let bows: Vec<Vec<u32>> = (0..=n)
            .map(|j| {
                let inner = mesh.push(bow(j));
                [&[ring[n - j]], &inner[..], &[ring[n + j]]].concat()
            })
            .collect();
        for w in bows.windows(2) {
            mesh.strip(&w[1], &w[0]);
        }
        let last = [self.upper(row, n)].into_iter().chain(bow(n)).chain([self.lower(row, n)]);
        let last = mesh.push(last);
        for i in 1..last.len() - 1 {
            mesh.face(last[0], last[i + 1], last[i]);
        }
    }

    fn fixed(&self) -> Mesh {
        let mut mesh = Mesh::default();
        let n = self.n();
        let last = self.rows.len() - 1;
        let mut low = mesh.push(self.rows[0].ring.iter().copied());
        let column = |i: usize| self.cuts[i].as_ref().map(|c| c.column);
        let start = low.clone();
        for i in 0..last {
            let high = mesh.push(self.rows[i + 1].ring.iter().copied());
            let cut = column(i);
            self.skin(&mut mesh, &low, &high, 0, cut.unwrap_or(n), i);
            if let Some(c) = cut {
                let (a, b) = (mesh.push(self.arc(i, c)), mesh.push(self.arc(i + 1, c)));
                mesh.strip(&a, &b);
            }
            if i > 0 && column(i - 1) != cut {
                match (column(i - 1), cut) {
                    (None, Some(c)) => self.wall(&mut mesh, i, Some(c), None),
                    (Some(c), None) => self.wall_left(&mut mesh, i, Some(c), None),
                    (Some(a), Some(b)) if a > b => self.wall(&mut mesh, i, Some(b), Some(a)),
                    (Some(a), Some(b)) => self.wall_left(&mut mesh, i, Some(a), Some(b)),
                    _ => {}
                }
            }
            // a sharp fold gets its own normals on both sides
            low = if i + 1 < last && self.folds(i + 1) { mesh.push(self.rows[i + 1].ring.iter().copied()) } else { high };
        }
        let round = |tip: bool, cut: Option<usize>| self.d.tip > 0 && cut.is_none() && tip;
        if round(!self.rows[last].left, column(last - 1)) {
            self.round_tip(&mut mesh, &low, last);
        } else {
            self.wall(&mut mesh, last, None, column(last - 1));
        }
        if round(self.rows[0].left, column(0)) {
            let from = mesh.faces.len();
            self.round_tip(&mut mesh, &start, 0);
            mesh.flip(from);
        } else {
            self.wall_left(&mut mesh, 0, None, column(0));
        }
        mesh
    }

    fn folds(&self, row: usize) -> bool {
        let r = &self.rows[row];
        let a = self.sheet.along[r.panel];
        if self.rows[row - 1].left && !r.left {
            return dot(a, mirror(a)) > -0.9;
        }
        let next = if r.left { r.panel.wrapping_sub(1) } else { r.panel + 1 };
        let edge = r.t == if r.left { 0.0 } else { 1.0 };
        edge && self.sheet.along.get(next).is_some_and(|b| dot(*b, a) < 0.9)
    }

    fn control(&self, from: usize, to: usize, column: usize) -> Mesh {
        let mut mesh = Mesh::default();
        let n = self.n();
        let rows: Vec<_> = (from..=to).map(|r| (mesh.push(self.rows[r].ring.iter().copied()), mesh.push(self.arc(r, column)))).collect();
        for (i, w) in rows.windows(2).enumerate() {
            self.skin(&mut mesh, &w[0].0, &w[1].0, column, n, from + i);
            mesh.strip(&w[1].1, &w[0].1);
        }
        self.wall(&mut mesh, to, Some(column), None);
        self.wall_left(&mut mesh, from, Some(column), None);
        mesh
    }
}

fn columns(sheet: &Sheet, n: usize) -> Vec<f64> {
    let mut x: Vec<f64> = (0..=n).map(|i| 0.5 * (1.0 - (PI * i as f64 / n as f64).cos())).collect();
    for f in &sheet.flaps {
        if x.contains(&f.hinge) {
            continue;
        }
        let near = (1..n).min_by(|&a, &b| (x[a] - f.hinge).abs().total_cmp(&(x[b] - f.hinge).abs())).unwrap();
        let taken = sheet.flaps.iter().any(|g| g.hinge == x[near]);
        if taken {
            x.push(f.hinge);
            x.sort_by(f64::total_cmp);
        } else {
            x[near] = f.hinge;
        }
    }
    x
}

fn half<'a>(sheet: &'a Sheet, d: Detail, cut: bool) -> Lofted<'a> {
    let x = columns(sheet, d.chord);
    let mut marks: Vec<(usize, f64)> = Vec::new();
    for (i, w) in sheet.ribs.windows(2).enumerate() {
        let len = w[1].s - w[0].s;
        let mean = 0.5 * (w[0].chord + w[1].chord);
        let curved = w[0].twist != w[1].twist || w[0].profile.key != w[1].profile.key;
        let count = ((len / mean * d.span).ceil() as usize).max(if curved && len > 0.0 { 2 } else { 1 });
        let mut at: Vec<f64> = (0..count).map(|k| k as f64 / count as f64).collect();
        if cut && len > 0.0 {
            for s in sheet.flaps.iter().flat_map(|f| [f.from, f.to]) {
                let t = (s - w[0].s) / len;
                let near = |v: f64| (v - t).abs() * len < 1e-6 * mean;
                if t > 0.0 && t < 1.0 && !near(1.0) && !at.iter().any(|&v| near(v)) {
                    at.push(t);
                }
            }
            at.sort_by(f64::total_cmp);
        }
        marks.extend(at.into_iter().map(|t| (i, t)));
    }
    marks.push((sheet.ribs.len() - 2, 1.0));
    let along = |&(p, t): &(usize, f64)| sheet.ribs[p].s + (sheet.ribs[p + 1].s - sheet.ribs[p].s) * t;

    let cuts = marks
        .windows(2)
        .map(|w| {
            let mid = 0.5 * (along(&w[0]) + along(&w[1]));
            let flaps: Vec<usize> = (0..sheet.flaps.len()).filter(|&i| sheet.flaps[i].from < mid && mid < sheet.flaps[i].to).collect();
            let hinge = flaps.iter().map(|&i| sheet.flaps[i].hinge).fold(1.0, f64::min);
            (cut && !flaps.is_empty()).then(|| Cut { column: x.iter().position(|&v| v == hinge).unwrap(), flaps })
        })
        .collect();
    // a panel starts at its rib, so the last row of the one before is the first of the next
    let rows = marks
        .iter()
        .map(|&(panel, t)| {
            let upper = x.iter().rev().map(|&x| sheet.point(panel, t, x, Profile::upper));
            let mut ring: Vec<V3> = upper.collect();
            let nose = sheet.point(panel, t, 0.0, |p, x| 0.5 * (p.upper(x) + p.lower(x)));
            *ring.last_mut().unwrap() = nose;
            ring.extend(x[1..].iter().map(|&x| sheet.point(panel, t, x, Profile::lower)));
            let (panel, t) = if t == 0.0 && panel > 0 { (panel - 1, 1.0) } else { (panel, t) };
            Row { ring, panel, t, left: false }
        })
        .collect();
    Lofted { sheet, x, rows, cuts, d }
}

fn whole<'a>(sheet: &'a Sheet, d: Detail, cut: bool) -> Vec<Lofted<'a>> {
    let mut right = half(sheet, d, cut);
    if !sheet.mirrored {
        return vec![right];
    }
    let mut left: Vec<Row> =
        right.rows.iter().rev().map(|r| Row { ring: r.ring.iter().copied().map(mirror).collect(), panel: r.panel, t: r.t, left: true }).collect();
    let mut cuts: Vec<Option<Cut>> = right.cuts.iter().rev().cloned().collect();
    // seen from the left tip a fold belongs to the panel that comes next
    for r in &mut left {
        if r.t == 1.0 && r.panel + 2 < sheet.ribs.len() {
            (r.panel, r.t) = (r.panel + 1, 0.0);
        }
    }
    if !sheet.joined {
        let left = Lofted { sheet, x: right.x.clone(), rows: left, cuts, d };
        return vec![left, right];
    }
    left.pop();
    for p in &mut right.rows[0].ring {
        p[1] = 0.0;
    }
    left.append(&mut right.rows);
    cuts.append(&mut right.cuts);
    vec![Lofted { sheet, x: right.x, rows: left, cuts, d }]
}

fn controls(loft: &Lofted, parts: &mut Vec<Part>) {
    let mut i = 0;
    while i < loft.cuts.len() {
        let Some(cut) = &loft.cuts[i] else {
            i += 1;
            continue;
        };
        let side = |k: usize| loft.rows[k].left;
        let left = side(i);
        let mut end = i + 1;
        while end < loft.cuts.len() && loft.cuts[end].as_ref() == Some(cut) && side(end) == left {
            end += 1;
        }
        let sheet = loft.sheet;
        let names: Vec<&str> = cut.flaps.iter().map(|&f| sheet.flaps[f].id.as_str()).collect();
        let id = names.join("+");
        let id = match (sheet.mirrored, left) {
            (false, _) => id,
            (true, true) => id + ".left",
            (true, false) => id + ".right",
        };
        let mut part = loft.control(i, end, cut.column).part(id, PartKind::Control);
        let hinge = |row: usize| scale(add(loft.upper(row, cut.column), loft.lower(row, cut.column)), 0.5);
        part.hinge = Some([hinge(i), hinge(end)]);
        part.moves = cut.flaps.iter().map(|&f| (sheet.flaps[f].id.clone(), sheet.flaps[f].sense[left as usize])).collect();
        parts.push(part);
        i = end;
    }
}

/// Cubic through `v` over `t` that does not overshoot (Fritsch and Carlson 1980).
struct Smooth {
    slope: Vec<f64>,
}

impl Smooth {
    fn new(t: &[f64], v: &[f64], flat_start: bool) -> Smooth {
        let n = t.len();
        let d: Vec<f64> = (0..n - 1).map(|i| (v[i + 1] - v[i]) / (t[i + 1] - t[i])).collect();
        let mut slope = vec![d[0]; n];
        slope[n - 1] = d[n - 2];
        for i in 1..n - 1 {
            slope[i] = if d[i - 1] * d[i] <= 0.0 {
                0.0
            } else {
                let (h0, h1) = (t[i] - t[i - 1], t[i + 1] - t[i]);
                let (a, b) = (2.0 * h1 + h0, h1 + 2.0 * h0);
                (a + b) / (a / d[i - 1] + b / d[i])
            };
        }
        if flat_start {
            slope[0] = 0.0;
        }
        Smooth { slope }
    }

    fn at(&self, t: &[f64], v: &[f64], i: usize, u: f64) -> f64 {
        let h = t[i + 1] - t[i];
        let (a, b) = (1.0 - u, u);
        v[i] * a * a * (1.0 + 2.0 * b) + v[i + 1] * b * b * (1.0 + 2.0 * a) + h * a * b * (a * self.slope[i] - b * self.slope[i + 1])
    }
}

pub fn sections(body: &Body, rows: usize) -> Vec<[f64; 5]> {
    let mut s = body.sections.clone();
    s.sort_by(|a, b| a.x.total_cmp(&b.x));
    s.dedup_by(|a, b| a == b);
    let raw = |k: usize| -> Vec<f64> { s.iter().map(|q| [q.x, q.z, q.width.max(0.0), q.height.max(0.0), q.square.clamp(1.0, 40.0)][k]).collect() };
    if s.len() < 2 {
        return Vec::new();
    }
    let mut t = vec![0.0];
    for w in s.windows(2) {
        let step = (w[1].x - w[0].x).hypot(0.5 * (w[1].width - w[0].width)).hypot(0.5 * (w[1].height - w[0].height));
        t.push(t.last().unwrap() + step.max(1e-9));
    }
    let blunt = s[0].width.max(s[0].height) < 0.3 * s[1].width.max(s[1].height);
    let curves: Vec<(Vec<f64>, Smooth)> = (0..5)
        .map(|k| {
            let v = raw(k);
            let c = Smooth::new(&t, &v, blunt && k == 0);
            (v, c)
        })
        .collect();
    let total = *t.last().unwrap();
    let mut out = Vec::new();
    for i in 0..s.len() - 1 {
        let share = ((t[i + 1] - t[i]) / total * rows as f64).ceil().max(if i == 0 { rows as f64 / 6.0 } else { 2.0 }) as usize;
        for k in 0..share {
            let mut u = k as f64 / share as f64;
            if i == 0 && blunt {
                u *= u;
            }
            out.push([0, 1, 2, 3, 4].map(|j| curves[j].1.at(&t, &curves[j].0, i, u)));
        }
    }
    out.push([0, 1, 2, 3, 4].map(|j| *curves[j].0.last().unwrap()));
    out
}

/// Point of a cross section, `angle` from the right side upwards.
pub(crate) fn around(b: &Body, &[x, z, w, h, square]: &[f64; 5], angle: f64) -> V3 {
    let (sin, cos) = angle.sin_cos();
    let r = (cos.abs().powf(square) + sin.abs().powf(square)).powf(-1.0 / square);
    add(b.position, [x, 0.5 * w * r * cos, z + 0.5 * h * r * sin])
}

pub(crate) fn within(b: &Body, rows: &[[f64; 5]], p: V3) -> bool {
    let p = sub(p, b.position);
    let Some(w) = rows.windows(2).find(|w| w[0][0] <= p[0] && p[0] < w[1][0]) else { return false };
    let t = (p[0] - w[0][0]) / (w[1][0] - w[0][0]);
    let [_, z, width, height, square] = std::array::from_fn(|k| w[0][k] + (w[1][k] - w[0][k]) * t);
    (2.0 * p[1].abs() / width).powf(square) + (2.0 * (p[2] - z).abs() / height).powf(square) < 1.0
}

fn body(b: &Body, d: Detail) -> Mesh {
    let mut mesh = Mesh::default();
    let ring = |s: &[f64; 5]| -> Vec<V3> { (0..=d.ring).map(|k| around(b, s, 2.0 * PI * (k % d.ring) as f64 / d.ring as f64)).collect() };
    let rows: Vec<Vec<V3>> = sections(b, d.rows).iter().map(ring).collect();
    if rows.is_empty() {
        return mesh;
    }
    let index: Vec<Vec<u32>> = rows
        .iter()
        .map(|r| {
            let mut i = mesh.push(r[..d.ring].iter().copied());
            i.push(i[0]);
            i
        })
        .collect();
    for w in index.windows(2) {
        mesh.strip(&w[0], &w[1]);
    }
    for (row, nose) in [(&rows[0], true), (rows.last().unwrap(), false)] {
        let from = mesh.faces.len();
        let c = mesh.push(row[..d.ring].iter().copied());
        for k in 1..d.ring - 1 {
            mesh.face(c[0], c[k], c[k + 1]);
        }
        if nose {
            mesh.flip(from);
        }
    }
    mesh
}

impl Geometry {
    /// `detail` 0 is for dragging, 2 for the tunnel.
    pub fn parts(&self, level: u32) -> Vec<Part> {
        let d = detail(level);
        let mut parts = Vec::new();
        for sheet in &self.sheets {
            let lofts = whole(sheet, d, true);
            let mut mesh = Mesh::default();
            for loft in &lofts {
                let shell = loft.fixed();
                let base = mesh.points.len() as u32;
                mesh.points.extend(shell.points);
                mesh.faces.extend(shell.faces.iter().map(|f| f.map(|i| i + base)));
            }
            parts.push(mesh.part(sheet.id.clone(), PartKind::Surface));
            for loft in &lofts {
                controls(loft, &mut parts);
            }
        }
        for b in &self.bodies {
            parts.push(body(b, d).part(b.id.clone(), PartKind::Body));
        }
        parts
    }

    pub fn solids(&self) -> Vec<Solid> {
        let d = Detail { tip: 0, span: 0.0, ..detail(2) };
        let surfaces = self.sheets.iter().map(|sheet| {
            let mut mesh = Mesh::default();
            for loft in whole(sheet, d, false) {
                let shell = loft.fixed();
                let base = mesh.points.len() as u32;
                mesh.points.extend(shell.points);
                mesh.faces.extend(shell.faces.iter().map(|f| f.map(|i| i + base)));
            }
            mesh.solid(sheet.id.clone())
        });
        surfaces.chain(self.bodies.iter().map(|b| body(b, d).solid(b.id.clone()))).collect()
    }

    /// Outlines of the ribs, right-hand side, surface after surface: `2 n + 1` points each, upper trailing edge around the nose to the lower one.
    pub fn outlines(&self, n: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for sheet in &self.sheets {
            for i in 0..sheet.ribs.len() {
                let (panel, t) = if i == 0 { (0, 0.0) } else { (i - 1, 1.0) };
                for k in 0..=2 * n {
                    let x = 0.5 * (1.0 + (PI * k as f64 / n as f64).cos());
                    out.extend(sheet.point(panel, t, x, if k > n { Profile::lower } else { Profile::upper }).map(|v| v as f32));
                }
            }
        }
        out
    }
}
