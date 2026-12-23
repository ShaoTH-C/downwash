use std::collections::HashMap;
use std::sync::OnceLock;

use foil::Shape;
use serde::Serialize;

use crate::network::Fit;
use crate::{Op, Polar};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Solved,
    Estimated,
    Extended,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub cl: f64,
    pub cd: f64,
    pub cm: f64,
    pub source: Source,
}

/// Network rows sit at these steps of ln(Re), from Re 5000 to 1e8.
const ROW_STEP: f64 = 0.3;
const ROWS: usize = 34;
/// Share of the solved polar in the answer falls to zero over this change of ln(Re) outside of the solved range.
const REACH: f64 = 1.1;
/// The network was trained past stall, its answers stay plausible up to here.
const NETWORK_END: f64 = 25.0;
/// degrees from the last good point to the plate
const STALL: f64 = 8.0;
const JOIN: f64 = 2.0;

type Values = [f64; 3];

struct Knot {
    alpha: f64,
    v: Values,
    source: Source,
}

struct Row {
    knots: Vec<Knot>,
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: Values, b: Values, t: f64) -> Values {
    std::array::from_fn(|k| a[k] + t * (b[k] - a[k]))
}

fn plate(alpha: f64) -> Values {
    let (s, c) = alpha.to_radians().sin_cos();
    [2.0 * s * c, 0.02 + 2.0 * s * s, -2.0 * s * 0.25 * alpha.abs() / 90.0]
}

fn shifted(to: Values, solved: Values, estimated: Values, w: f64) -> Values {
    [to[0] + w * (solved[0] - estimated[0]), to[1] * (solved[1] / estimated[1]).powf(w), to[2] + w * (solved[2] - estimated[2])]
}

impl Row {
    fn closed(mut knots: Vec<Knot>) -> Row {
        let ends = |k: &Knot| (k.alpha, k.v);
        let (low, high) = (ends(&knots[0]), ends(&knots[knots.len() - 1]));
        let n = STALL as usize;
        let tail = |(from, v): (f64, Values), side: f64| {
            (1..=n).map(move |i| {
                let alpha = from + side * i as f64;
                Knot { alpha, v: lerp(v, plate(alpha), smooth(i as f64 / STALL)), source: Source::Extended }
            })
        };
        knots.extend(tail(high, 1.0));
        let mut all: Vec<Knot> = tail(low, -1.0).collect();
        all.reverse();
        all.extend(knots);
        Row { knots: all }
    }

    fn at(&self, alpha: f64) -> (Values, Source) {
        let k = &self.knots;
        let i = k.partition_point(|k| k.alpha < alpha);
        if i == 0 || i == k.len() {
            return (plate(alpha), Source::Extended);
        }
        let (a, b) = (&k[i - 1], &k[i]);
        if b.alpha == alpha {
            return (b.v, b.source);
        }
        (lerp(a.v, b.v, (alpha - a.alpha) / (b.alpha - a.alpha)), a.source.max(b.source))
    }
}

struct Foil {
    fit: Fit,
    network: [OnceLock<Row>; ROWS],
    solved: Vec<(f64, Row)>,
}

#[derive(Default)]
pub struct PolarSet {
    ncrit: f64,
    foils: HashMap<u64, Foil>,
}

fn first_row() -> f64 {
    5e3f64.ln()
}

impl Foil {
    fn estimate(&self, ncrit: f64, ln_re: f64, alpha: f64) -> Values {
        let op = Op { reynolds: ln_re.exp(), mach: 0.0, ncrit, trip: [1.0, 1.0] };
        let (p, _) = self.fit.at(&op, alpha);
        [p.cl, p.cd, p.cm]
    }

    fn walk(&self, ncrit: f64, ln_re: f64, from: f64, side: f64) -> Vec<Knot> {
        let steps = (NETWORK_END - side * from).max(0.0) as usize;
        (1..=steps)
            .map(|i| {
                let alpha = from + side * i as f64;
                Knot { alpha, v: self.estimate(ncrit, ln_re, alpha), source: Source::Estimated }
            })
            .collect()
    }

    fn row(&self, ncrit: f64, i: usize) -> &Row {
        self.network[i].get_or_init(|| {
            let ln_re = first_row() + ROW_STEP * i as f64;
            let mut knots = self.walk(ncrit, ln_re, 0.0, -1.0);
            knots.reverse();
            knots.push(Knot { alpha: 0.0, v: self.estimate(ncrit, ln_re, 0.0), source: Source::Estimated });
            knots.extend(self.walk(ncrit, ln_re, 0.0, 1.0));
            Row::closed(knots)
        })
    }

    fn estimated(&self, ncrit: f64, ln_re: f64, alpha: f64) -> (Values, Source) {
        let t = ((ln_re - first_row()) / ROW_STEP).clamp(0.0, (ROWS - 1) as f64);
        let i = (t as usize).min(ROWS - 2);
        let (a, sa) = self.row(ncrit, i).at(alpha);
        let (b, sb) = self.row(ncrit, i + 1).at(alpha);
        (lerp(a, b, t - i as f64), sa.max(sb))
    }

    fn solve_row(&self, ncrit: f64, ln_re: f64, polar: &Polar) -> Option<Row> {
        let mut good: Vec<(f64, Values)> = polar.points.iter().filter(|p| p.ok).map(|p| (p.alpha, [p.cl, p.cd, p.cm])).collect();
        good.sort_by(|a, b| a.0.total_cmp(&b.0));
        good.dedup_by(|a, b| a.0 == b.0);
        if good.len() < 2 {
            return None;
        }
        let net = |alpha: f64| self.estimate(ncrit, ln_re, alpha);
        let end = |(from, v): (f64, Values), side: f64| {
            let base = net(from);
            let mut knots = self.walk(ncrit, ln_re, from, side);
            for k in &mut knots {
                k.v = shifted(k.v, v, base, 1.0 - smooth((k.alpha - from).abs() / JOIN));
            }
            knots
        };
        let mut knots = end(good[0], -1.0);
        knots.reverse();
        for (i, &(alpha, v)) in good.iter().enumerate() {
            if let Some(&(before, vb)) = i.checked_sub(1).map(|j| &good[j]) {
                let gap = alpha - before;
                if gap > 2.0 * JOIN {
                    let (nb, na) = (net(before), net(alpha));
                    let n = gap.ceil();
                    for j in 1..n as usize {
                        let a = before + gap * j as f64 / n;
                        let low = shifted(net(a), vb, nb, 1.0 - smooth((a - before) / JOIN));
                        knots.push(Knot { alpha: a, v: shifted(low, v, na, 1.0 - smooth((alpha - a) / JOIN)), source: Source::Estimated });
                    }
                }
            }
            knots.push(Knot { alpha, v, source: Source::Solved });
        }
        knots.extend(end(good[good.len() - 1], 1.0));
        Some(Row::closed(knots))
    }

    fn at(&self, ncrit: f64, ln_re: f64, alpha: f64) -> (Values, Source) {
        let i = self.solved.partition_point(|r| r.0 < ln_re);
        if self.solved.is_empty() {
            return self.estimated(ncrit, ln_re, alpha);
        }
        if i > 0 && i < self.solved.len() {
            let ((ra, a), (rb, b)) = (&self.solved[i - 1], &self.solved[i]);
            let ((a, sa), (b, sb)) = (a.at(alpha), b.at(alpha));
            return (lerp(a, b, (ln_re - ra) / (rb - ra)), sa.max(sb));
        }
        let (edge, row) = &self.solved[i.min(self.solved.len() - 1)];
        let (solved, source) = row.at(alpha);
        let away = (ln_re - edge).abs() / REACH;
        if away == 0.0 {
            return (solved, source);
        }
        let (here, _) = self.estimated(ncrit, ln_re, alpha);
        let (there, _) = self.estimated(ncrit, *edge, alpha);
        (shifted(here, solved, there, 1.0 - smooth(away)), if away < 0.1 { source } else { source.max(Source::Estimated) })
    }
}

impl PolarSet {
    pub fn new(ncrit: f64) -> PolarSet {
        PolarSet { ncrit, foils: HashMap::new() }
    }

    pub fn register(&mut self, shape: &Shape) {
        self.add(shape.key(), &shape.points);
    }

    fn add(&mut self, key: u64, points: &[[f64; 2]]) {
        self.foils
            .entry(key)
            .or_insert_with(|| Foil { fit: Fit::new(points), network: [const { OnceLock::new() }; ROWS], solved: vec![] });
    }

    /// The section has to be registered. A polar for the same Reynolds number is replaced, one with less than two good points ignored.
    pub fn insert(&mut self, key: u64, polar: Polar) {
        let foil = self.foils.get_mut(&key).expect("section is not registered");
        let ln_re = polar.reynolds.ln();
        if let Some(row) = foil.solve_row(self.ncrit, ln_re, &polar) {
            foil.solved.retain(|r| (r.0 - ln_re).abs() > 1e-6);
            let i = foil.solved.partition_point(|r| r.0 < ln_re);
            foil.solved.insert(i, (ln_re, row));
        }
    }

    pub fn at(&self, key: u64, reynolds: f64, alpha_deg: f64) -> Section {
        let alpha = alpha_deg - 360.0 * (alpha_deg / 360.0).round();
        let (v, source) = match self.foils.get(&key) {
            Some(foil) => foil.at(self.ncrit, reynolds.max(1.0).ln(), alpha),
            None => (plate(alpha), Source::Extended),
        };
        Section { cl: v[0], cd: v[1], cm: v[2], source }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Point;
    use std::time::Instant;

    fn set() -> PolarSet {
        let mut set = PolarSet::new(9.0);
        set.add(1, &crate::naca::four("2412", 80));
        set
    }

    fn polar(reynolds: f64, holes: &[f64]) -> Polar {
        let points = (-10..=24)
            .map(|i| {
                let alpha = i as f64 * 0.5;
                let cl = 0.25 + 0.108 * alpha;
                Point { alpha, cl, cd: 0.007 + 0.0001 * alpha * alpha, cdp: 0.0, cm: -0.05, xtr: [0.5, 1.0], ok: !holes.contains(&alpha) }
            })
            .collect();
        Polar { reynolds, mach: 0.0, ncrit: 9.0, estimated: false, points }
    }

    fn steepest(set: &PolarSet, reynolds: f64) -> f64 {
        let step = 0.01;
        let mut worst = 0.0f64;
        let mut last = set.at(1, reynolds, -180.0);
        for i in 1..=36000 {
            let s = set.at(1, reynolds, -180.0 + i as f64 * step);
            worst = worst.max((s.cl - last.cl).abs() / step).max((s.cd - last.cd).abs() / step).max((s.cm - last.cm).abs() / step);
            last = s;
        }
        worst
    }

    #[test]
    fn answers_at_every_angle_without_jumps() {
        let mut set = set();
        assert!(steepest(&set, 3e5) < 0.4, "{}", steepest(&set, 3e5));
        set.insert(1, polar(3e5, &[2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0]));
        for re in [2e5, 3e5, 3.1e5, 2e6] {
            assert!(steepest(&set, re) < 0.4, "Re {re}: {}", steepest(&set, re));
        }
        let (a, b) = (set.at(1, 3e5, 90.0), set.at(1, 3e5, 450.0));
        assert_eq!(a, b);
        assert!((a.cd - 2.02).abs() < 1e-9 && (a.cm + 0.5).abs() < 1e-9 && a.source == Source::Extended);
    }

    #[test]
    fn keeps_solved_points_and_mixes_in_log_reynolds() {
        let mut set = set();
        set.insert(1, polar(1e5, &[]));
        set.insert(1, polar(4e5, &[]));
        let p = set.at(1, 1e5, 3.5);
        assert_eq!((p.cl, p.source), (0.25 + 0.108 * 3.5, Source::Solved));
        let between = set.at(1, 2e5, 3.25);
        assert!((between.cl - (0.25 + 0.108 * 3.25)).abs() < 1e-12);
        let near = set.at(1, 4.0001e5, 3.5);
        assert!((near.cl - p.cl).abs() < 1e-3, "{near:?}");
        assert_eq!(set.at(1, 5e6, 3.5).source, Source::Estimated);
    }

    #[test]
    fn speed() {
        let mut set = set();
        let run = |set: &PolarSet| {
            let t = Instant::now();
            let mut sum = 0.0;
            for i in 0..100_000 {
                sum += set.at(1, 1e5 + (i % 977) as f64 * 100.0, -5.0 + (i % 1501) as f64 * 0.01).cl;
            }
            assert!(sum > 0.0);
            t.elapsed().as_secs_f64() * 1e4
        };
        let first = Instant::now();
        set.at(1, 1.5e5, 3.0);
        let first = first.elapsed().as_secs_f64() * 1e3;
        run(&set);
        let network = run(&set);
        set.insert(1, polar(1e5, &[]));
        set.insert(1, polar(3e5, &[]));
        println!("first answer {first:.1} ms, then network {network:.0} ns, solved {:.0} ns", run(&set));
    }
}
