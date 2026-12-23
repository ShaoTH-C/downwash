//! Panels and boundary layers solved together by Newton.

use crate::closures::{Gas, Regime, Station, friction, growth_rate, shape, shear_at_transition};
use crate::dense::dot;
use crate::dual::Dual;
use crate::newton::{Block, Equation, Speeds, gauss, solve};
use crate::panels::{Body, Vec2, Wake};
use crate::station::{START, State, Wide, interval, similarity, stagnation, transition, turns};

pub const TOLERANCE: f64 = 1e-10;
const CP_CENTRE: Vec2 = [0.25, 0.0];

#[derive(Clone)]
pub struct Flow {
    pub alpha: f64,
    pub wake: Wake,
    pub gap: Vec<f64>,
    pub u: Vec<State>,
    pub turbulent: Vec<bool>,
    pub stag: [usize; 2],
    pub xi: Vec<f64>,
    /// transition as a chord fraction, lower and upper side
    pub xtr: [f64; 2],
    pub source_speed: Vec<f64>,
    mass_speed: Vec<f64>,
    arc_stag: f64,
    pub x_stag: Vec2,
    pub stag_slope: [f64; 2],
    /// how far the transition point lies outside of the interval that changes, in lengths of that interval, downstream positive, per side
    outside: [f64; 2],
}

#[derive(Default)]
pub struct Pace {
    moved: [isize; 2],
    held: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Forces {
    pub cl: f64,
    pub cd: f64,
    pub cm: f64,
    pub cd_friction: f64,
    pub cl_alpha: f64,
}

/// What a point is solved for, both in the units of the numerics: radians or lift coefficient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    Alpha,
    Lift(f64),
}

pub struct Problem {
    pub body: Body,
    pub gas: Gas,
    pub trip: [f64; 2],
    foil_sources: Vec<f64>,
}

const FORWARD: usize = 3;

const LOWER: usize = 0;
const UPPER: usize = 1;
const WAKE: usize = 2;

fn constant<const N: usize>(u: &State) -> [Dual<N>; 4] {
    u.map(Dual::num)
}

fn wide(a: &State, b: &State, x: [f64; 2]) -> ([Wide; 4], [Wide; 4], [Wide; 2]) {
    (std::array::from_fn(|k| Dual::var(a[k], k)), std::array::from_fn(|k| Dual::var(b[k], 4 + k)), [Dual::var(x[0], 8), Dual::var(x[1], 9)])
}

fn station(gas: &Gas, regime: Regime, u: &State, gap: f64) -> Station<4> {
    Station::new(gas, regime, &std::array::from_fn(|k| Dual::var(u[k], k)), gap)
}

fn norm(r: &[f64; 3]) -> f64 {
    r.iter().map(|v| v * v).sum::<f64>().sqrt()
}

impl Flow {
    pub fn forget(&mut self) {
        self.source_speed = vec![];
        self.mass_speed = vec![];
    }

    pub fn side(&self, side: usize) -> Vec<usize> {
        let foil = self.turbulent.len() - self.gap.len();
        match side {
            LOWER => (0..=self.stag[0]).rev().collect(),
            UPPER => (self.stag[1]..foil).collect(),
            _ => (foil..self.turbulent.len()).collect(),
        }
    }

    fn regime(&self, i: usize) -> Regime {
        if i >= self.turbulent.len() - self.gap.len() {
            Regime::Wake
        } else if self.turbulent[i] {
            Regime::Turbulent
        } else {
            Regime::Laminar
        }
    }

    fn sign(&self, i: usize) -> f64 {
        if i <= self.stag[0] { -1.0 } else { 1.0 }
    }

    fn dead_air(&self, i: usize) -> f64 {
        i.checked_sub(self.turbulent.len() - self.gap.len()).map_or(0.0, |k| self.gap[k])
    }
}

impl Problem {
    pub fn new(body: Body, gas: Gas, trip: [f64; 2]) -> Problem {
        let foil_sources = body.foil_sources();
        Problem { body, gas, trip, foil_sources }
    }

    fn outer_speed(&self, flow: &Flow) -> [Vec<f64>; 2] {
        let (sin, cos) = flow.alpha.sin_cos();
        let mix = |c: f64, s: f64| -> Vec<f64> {
            let [x, y] = &self.body.gamma;
            let foil = x.iter().zip(y).enumerate().map(|(i, (x, y))| flow.sign(i) * (c * x + s * y));
            let [x, y] = &flow.wake.speed;
            foil.chain(x.iter().zip(y).map(|(x, y)| c * x + s * y)).collect()
        };
        [mix(cos, sin), mix(-sin, cos)]
    }

    pub fn outer_cp(&self, flow: &Flow) -> Vec<f64> {
        self.outer_speed(flow)[0].iter().map(|u| self.gas.cp(*u)[0]).collect()
    }

    pub fn outer(&self, alpha: f64) -> Option<Flow> {
        let body = &self.body;
        let n = body.nodes.len();
        let gamma = body.speed(alpha);
        let j = gamma.iter().position(|g| *g > 0.0).filter(|j| (1..n - 1).contains(j))?;
        let wake = body.wake(alpha);
        let total = n + wake.nodes.len();
        let mut flow = Flow {
            alpha,
            gap: vec![0.0; wake.nodes.len()],
            u: vec![[0.0; 4]; total],
            turbulent: vec![false; total],
            stag: [j - 1, j],
            xi: vec![],
            xtr: [1.0; 2],
            source_speed: body.source_speed(&self.foil_sources, &wake),
            mass_speed: vec![],
            arc_stag: 0.0,
            x_stag: [0.0; 2],
            stag_slope: [0.0; 2],
            outside: [0.0; 2],
            wake,
        };
        self.place_stagnation(&mut flow, [-gamma[j - 1], gamma[j]]);
        let tail = &body.tail;
        if tail.gap > 0.0 {
            // Drela 1989, AIAA 89-2166
            const LENGTH: f64 = 2.5;
            let slope = tail.slope.clamp(-3.0 / LENGTH, 3.0 / LENGTH);
            for i in 0..flow.gap.len() {
                let x = (flow.wake.arc[i] - flow.wake.arc[0]) / (LENGTH * tail.gap);
                if x <= 1.0 {
                    flow.gap[i] = tail.gap * (1.0 + (2.0 + LENGTH * slope) * x) * (1.0 - x).powi(2);
                }
            }
        }
        self.link(&mut flow);
        Some(flow)
    }

    pub fn carry(&self, from: &Flow, alpha: f64) -> Option<Flow> {
        let mut flow = self.outer(alpha)?;
        flow.stag = from.stag;
        let ([new, _], [old, _]) = (self.outer_speed(&flow), self.outer_speed(from));
        flow.turbulent.clone_from(&from.turbulent);
        flow.u.clone_from(&from.u);
        for (u, (new, old)) in flow.u.iter_mut().zip(new.iter().zip(&old)) {
            u[3] += new - old;
        }
        let wake = self.body.nodes.len();
        for u in &mut flow.u[wake..] {
            u[3] = u[3].max(0.01);
        }
        self.link(&mut flow);
        self.follow_stagnation(&mut flow).then_some(flow)
    }

    fn place_stagnation(&self, flow: &mut Flow, speed: [f64; 2]) {
        let (body, [a, b]) = (&self.body, flow.stag);
        let sum = speed[0] + speed[1];
        let (w1, w2) = (speed[1] / sum, speed[0] / sum);
        let (s1, s2) = (body.arc[a], body.arc[b]);
        flow.arc_stag = w1 * s1 + w2 * s2;
        flow.x_stag = std::array::from_fn(|k| w1 * body.nodes[a][k] + w2 * body.nodes[b][k]);
        flow.stag_slope = [speed[1] * (s2 - s1) / (sum * sum), -speed[0] * (s2 - s1) / (sum * sum)];
        flow.xi = body.arc.iter().map(|s| (s - flow.arc_stag).abs()).chain(flow.wake.arc.iter().map(|s| s - flow.arc_stag)).collect();
    }

    fn link(&self, flow: &mut Flow) {
        let n = self.body.nodes.len();
        let total = flow.turbulent.len();
        let cols = total - 2;
        let step = |arc: &[f64]| -> Vec<f64> { arc.windows(2).map(|w| 1.0 / (w[1] - w[0])).collect() };
        let (foil, wake) = (step(&self.body.arc), step(&flow.wake.arc));
        flow.mass_speed.resize(total * total, 0.0);
        for i in 0..total {
            let from = &flow.source_speed[i * cols..(i + 1) * cols];
            let to = &mut flow.mass_speed[i * total..(i + 1) * total];
            to.fill(0.0);
            for (j, h) in foil.iter().enumerate() {
                let s = from[j] * h;
                to[j] -= s;
                to[j + 1] += s;
            }
            for (j, h) in wake.iter().enumerate() {
                let s = from[n - 1 + j] * h;
                to[n + j] -= s;
                to[n + j + 1] += s;
            }
            for v in &mut to[..=flow.stag[0]] {
                *v = -*v;
            }
            if i <= flow.stag[0] {
                for v in to {
                    *v = -*v;
                }
            }
        }
    }

    fn trip(&self, flow: &Flow, side: usize) -> Option<f64> {
        let at = *self.trip.get(1 - side.min(1)).filter(|t| side < WAKE && **t < 1.0)?;
        let nodes = flow.side(side);
        let x = |i: usize| self.body.nodes[i][0];
        let k = nodes.iter().rposition(|&i| x(i) <= at).unwrap_or(0);
        if k + 1 == nodes.len() {
            return None;
        }
        let (a, b) = (nodes[k], nodes[k + 1]);
        let t = if x(b) > x(a) { ((at - x(a)) / (x(b) - x(a))).clamp(0.0, 1.0) } else { 0.0 };
        Some(flow.xi[a] + t * (flow.xi[b] - flow.xi[a]))
    }

    fn note_transition(&self, flow: &mut Flow, side: usize, [a, b]: [usize; 2], at: f64) {
        let (xa, xb) = (self.body.nodes[a][0], self.body.nodes[b][0]);
        flow.xtr[side] = xa + (at - flow.xi[a]) / (flow.xi[b] - flow.xi[a]) * (xb - xa);
    }

    pub fn start(&self, flow: &mut Flow) {
        let [mut ue, _] = self.outer_speed(flow);
        for side in [LOWER, UPPER, WAKE] {
            let nodes = flow.side(side);
            let top = nodes.iter().fold(0.0f64, |m, &i| m.max(ue[i].abs()));
            for &i in &nodes {
                ue[i] = ue[i].max(1e-8 * top);
            }
            self.march(flow, side, &nodes, &ue);
        }
    }

    fn first_station(&self, k: f64) -> State {
        let gas = &self.gas;
        // Thwaites
        let th = (0.45 * gas.viscosity / gas.density / (6.0 * k)).sqrt();
        let mut u = [th, 2.2 * th, 0.0, k * START];
        for _ in 0..20 {
            let r = similarity::<4>(gas, &std::array::from_fn(|k| Dual::var(u[k], k)), START);
            if norm(&r.map(|r| r.v)) < 1e-10 {
                break;
            }
            let Some(d) = gauss(r.map(|r| [r.d[0], r.d[1], r.d[2]]), r.map(|r| -r.v)) else { break };
            let big = (d[0] / u[0]).abs().max((d[1] / u[1]).abs());
            let w = if big < 0.2 { 1.0 } else { 0.2 / big };
            u.iter_mut().zip(d).for_each(|(u, d)| *u += w * d);
        }
        u
    }

    fn march(&self, flow: &mut Flow, side: usize, nodes: &[usize], ue: &[f64]) {
        const TRIES: usize = 30;
        const PATIENCE: usize = 12;
        let gas = &self.gas;
        let xi: Vec<f64> = nodes.iter().map(|&i| flow.xi[i]).collect();
        let trip = self.trip(flow, side);
        let mut turbulent = side == WAKE;
        let mut first = 0;
        if side == WAKE {
            let i = nodes[0];
            flow.u[i] = [0.0, 0.0, 0.0, ue[i]];
            let r = self.wake_start(flow).r;
            flow.u[i] = [-r[0], -r[1], -r[2], ue[i]];
            flow.turbulent[i] = true;
        } else {
            let on_node = xi[0] < 1e-8 * xi[xi.len() - 1];
            let k = if on_node { 1 } else { 0 };
            let mut u = self.first_station(ue[nodes[k]] / xi[k]);
            for &i in &nodes[..=k] {
                u[3] = ue[i];
                flow.u[i] = u;
                flow.turbulent[i] = false;
            }
            first = k;
        }

        let mut changing = false;
        let mut k = first + 1;
        while k < nodes.len() {
            let i = nodes[k];
            let before = flow.u[nodes[k - 1]];
            let fresh = |changing: bool| {
                let mut u = before;
                u[3] = ue[i];
                if changing {
                    u[2] = shear_at_transition(gas, &constant::<0>(&u)).v;
                }
                u
            };
            if !turbulent && trip.is_some_and(|t| xi[k] > t) {
                changing = true;
            }
            let mut u = fresh(changing);
            flow.turbulent[i] = turbulent || changing;
            let regime = if side == WAKE {
                Regime::Wake
            } else if turbulent {
                Regime::Turbulent
            } else {
                Regime::Laminar
            };
            let gaps = [flow.dead_air(nodes[k - 1]), flow.dead_air(i)];
            let a = station(gas, regime, &before, gaps[0]);
            let mut target = None;
            let mut at = 0.5 * (xi[k - 1] + xi[k]);
            let mut done = false;
            for attempt in 0..TRIES {
                let x = [xi[k - 1], xi[k]];
                let r = if changing {
                    let (ua, ub, wx) = wide(&before, &u, x);
                    let change = transition(gas, [&ua, &ub], wx, trip);
                    at = change.at;
                    change.r
                } else {
                    interval(gas, &a.lift(0), &station(gas, regime, &u, gaps[1]).lift(4), x.map(Dual::num))
                };
                if norm(&r.map(|r| r.v)) < 1e-10 {
                    done = attempt + 1 < TRIES;
                    break;
                }
                let step = match target {
                    None => gauss(r.map(|r| [r.d[4], r.d[5], r.d[6]]), r.map(|r| -r.v)).map(|d| [d[0], d[1], d[2], 0.0]),
                    Some(target) => {
                        let hk = shape::<4>(gas, &std::array::from_fn(|k| Dual::var(u[k], k)), 0.0);
                        let row = |r: &Wide| [r.d[4], r.d[5], r.d[6], r.d[7]];
                        gauss([row(&r[0]), row(&r[1]), row(&r[2]), hk.d], [-r[0].v, -r[1].v, -r[2].v, target - hk.v])
                    }
                };
                let Some(step) = step.filter(|s| s.iter().all(|v| v.is_finite())) else { break };
                let share = |k: usize| (step[k] / before[k]).abs();
                let mut big = share(0).max(share(1));
                if target.is_some() {
                    big = big.max(share(3));
                }
                if regime != Regime::Laminar {
                    big = big.max(share(2));
                } else if target.is_none() {
                    big = big.max((step[2] / 10.0).abs());
                }
                let w = if big > 0.3 { 0.3 / big } else { 1.0 };
                let mut next: State = std::array::from_fn(|k| u[k] + w * step[k]);
                if regime != Regime::Laminar {
                    next[2] = next[2].clamp(1e-7, 0.3);
                }
                let most = if regime == Regime::Laminar { 3.8 } else { 2.5 };
                let hk = |u: &State| shape::<0>(gas, &constant(u), 0.0).v;
                if target.is_none() && (hk(&next) > most || attempt > PATIENCE) {
                    let h = hk(&before);
                    let length = (xi[k] - xi[k - 1]) / before[0];
                    target = Some(match regime {
                        Regime::Wake => {
                            let mut h2 = h;
                            for _ in 0..6 {
                                h2 -= (h2 + 0.03 * length * (h2 - 1.0).powi(3) - h) / (1.0 + 0.09 * length * (h2 - 1.0).powi(2));
                            }
                            h2.max(1.01)
                        }
                        Regime::Turbulent => (h - 0.15 * length).max(most),
                        Regime::Laminar => (h + 0.03 * length).max(most),
                    });
                    if attempt > PATIENCE {
                        u = before;
                        u[3] = ue[i];
                    }
                } else {
                    u = next;
                }
            }
            if !done {
                u = fresh(changing);
                let grow = (xi[k] / xi[k - 1]).sqrt();
                u[0] = before[0] * grow;
                u[1] = before[1] * grow;
            }
            if regime == Regime::Laminar && !changing && u[2] > gas.ncrit {
                changing = true;
                continue;
            }
            flow.u[i] = u;
            if changing {
                self.note_transition(flow, side, [nodes[k - 1], i], at);
                turbulent = true;
                changing = false;
            }
            k += 1;
        }
        if side < WAKE && !turbulent {
            flow.xtr[side] = 1.0;
        }
    }

    fn wake_start(&self, flow: &Flow) -> Equation {
        let n = self.body.nodes.len();
        let ends = [0, n - 1];
        let shear = ends.map(|i| {
            let u: [Dual<4>; 4] = std::array::from_fn(|k| Dual::var(flow.u[i][k], k));
            if flow.turbulent[i] { u[2] } else { shear_at_transition(&self.gas, &u) }
        });
        let [a, b] = ends.map(|i| flow.u[i]);
        let w = flow.u[n];
        let th = a[0] + b[0];
        let mean = (shear[0].v * a[0] + shear[1].v * b[0]) / th;
        let block = |u: &State, c: &Dual<4>| -> Block {
            let mut last = c.d.map(|d| -d * u[0] / th);
            last[0] -= (c.v - mean) / th;
            [[-1.0, 0.0, 0.0, 0.0], [0.0, -1.0, 0.0, 0.0], last]
        };
        Equation {
            r: [w[0] - th, w[1] - (a[1] + b[1] + self.body.tail.gap), w[2] - mean],
            blocks: vec![(0, block(&a, &shear[0])), (n - 1, block(&b, &shear[1])), (n, [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]])],
            shift: [0.0; 3],
        }
    }

    pub fn equations(&self, flow: &mut Flow) -> Vec<Equation> {
        let gas = &self.gas;
        let mut out = Vec::with_capacity(flow.u.len());
        for side in [LOWER, UPPER, WAKE] {
            let nodes = flow.side(side);
            let trip = self.trip(flow, side);
            // the stagnation point moves every distance on both sides
            let moves = if side == LOWER { 1.0 } else { -1.0 };
            let pack = |r: &[Wide; 3], [a, b]: [usize; 2]| {
                let part = |at: usize| -> Block { std::array::from_fn(|e| std::array::from_fn(|k| r[e].d[at + k])) };
                Equation {
                    r: r.map(|r| r.v),
                    blocks: vec![(a, part(0)), (b, part(4))],
                    shift: r.map(|r| moves * (r.d[8] + r.d[9])),
                }
            };
            let mut first = 0;
            if side == WAKE {
                out.push(self.wake_start(flow));
            } else {
                first = usize::from(flow.xi[nodes[0]] < 1e-8 * flow.xi[nodes[nodes.len() - 1]]);
                let pair = [nodes[first], nodes[first + 1]];
                let (a, b, x) = wide(&flow.u[pair[0]], &flow.u[pair[1]], pair.map(|i| flow.xi[i]));
                let rest = stagnation([&a, &b], x);
                if first == 1 {
                    let i = nodes[0];
                    let mut e = pack(&std::array::from_fn(|k| flow.u[i][k] - rest[k]), pair);
                    e.blocks.push((i, [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]));
                    out.push(e);
                }
                out.push(pack(&similarity(gas, &rest, START), pair));
            }
            let mut last: Option<Station<4>> = None;
            for w in nodes[first..].windows(2) {
                let pair = [w[0], w[1]];
                let xi = pair.map(|i| flow.xi[i]);
                let regimes = pair.map(|i| flow.regime(i));
                if regimes[0] != regimes[1] {
                    let (a, b, x) = wide(&flow.u[pair[0]], &flow.u[pair[1]], xi);
                    let change = transition(gas, [&a, &b], x, trip);
                    out.push(pack(&change.r, pair));
                    self.note_transition(flow, side, pair, change.at);
                    let share = (change.at - xi[0]) / (xi[1] - xi[0]);
                    flow.outside[side] = if change.real { share.min(0.0) + (share - 1.0).max(0.0) } else { f64::INFINITY };
                    last = None;
                    continue;
                }
                let make = |i: usize| station(gas, regimes[1], &flow.u[i], flow.dead_air(i));
                let a = last.unwrap_or_else(|| make(pair[0]));
                let b = make(pair[1]);
                out.push(pack(&interval(gas, &a.lift(0), &b.lift(4), [Dual::var(xi[0], 8), Dual::var(xi[1], 9)]), pair));
                last = Some(b);
            }
            if side < WAKE && nodes.iter().all(|&i| !flow.turbulent[i]) {
                flow.xtr[side] = 1.0;
                flow.outside[side] = 0.0;
            }
        }
        out
    }

    pub fn step(&self, flow: &mut Flow, equations: &[Equation], aim: Aim) -> Option<(Vec<State>, f64)> {
        let top = flow.u.iter().fold(0.0f64, |m, u| m.max(u[3].abs()));
        for u in &mut flow.u {
            u[3] = u[3].max(1e-10 * top);
        }
        let [outer, by_alpha] = self.outer_speed(flow);
        let total = flow.u.len();
        let mass: Vec<f64> = flow.u.iter().map(|u| u[1] * u[3]).collect();
        let miss: Vec<f64> = (0..total)
            .map(|i| {
                let row = &flow.mass_speed[i * total..(i + 1) * total];
                outer[i] + dot(row, &mass) - flow.u[i][3]
            })
            .collect();
        let lift = match aim {
            Aim::Alpha => None,
            Aim::Lift(target) => {
                let (f, by_speed) = self.forces(flow);
                Some((by_speed, f.cl_alpha, target - f.cl))
            }
        };
        solve(&Speeds {
            u: &flow.u,
            stag: flow.stag,
            stag_slope: flow.stag_slope,
            mass_speed: &flow.mass_speed,
            miss: &miss,
            by_alpha: &by_alpha,
            lift,
        }, equations)
    }

    pub fn update(&self, flow: &mut Flow, step: &[State], turn: f64) -> f64 {
        let top = flow.u.iter().zip(&flow.turbulent).filter(|(_, t)| **t).fold(0.0f64, |m, (u, _)| m.max(u[2]));
        let mut w = 1.0f64;
        let mut big = [0.0f64; 3];
        for ((u, d), &turbulent) in flow.u.iter().zip(step).zip(&flow.turbulent) {
            for k in 0..2 {
                let share = d[k] / u[k];
                if share < -0.5 {
                    w = w.min(0.5 / -share);
                }
            }
            let small = if turbulent { u[2] < 0.1 * top } else { u[2] < 0.2 };
            if !small && u[2] != 0.0 && u[2] + d[2] < 0.0 {
                w = w.min(0.8 * (u[2] / d[2]).abs());
            }
            let kind = usize::from(turbulent);
            big[kind] = big[kind].max(d[2].abs());
            big[2] = big[2].max(d[3].abs());
        }
        // amplification, root of the shear stress, speed, angle
        for (big, most) in big.into_iter().chain([turn.abs()]).zip([2.0, 0.05, 0.2, 2f64.to_radians()]) {
            if big * w > most {
                w = most / big;
            }
        }
        let wake = self.body.nodes.len();
        for (i, (u, d)) in flow.u.iter_mut().zip(step).enumerate() {
            for k in 0..4 {
                u[k] += w * d[k];
            }
            let hk = shape::<0>(&self.gas, &constant(u), 0.0).v;
            let low = if i >= wake { 1.00005 } else { 1.02 };
            if hk < low {
                u[1] += 2.0 * (low - hk) * u[1];
            }
            if flow.turbulent[i] && u[2] < 0.0 {
                u[2] = 0.1 * top;
            }
        }
        flow.alpha += w * turn;
        w
    }

    pub fn follow_stagnation(&self, flow: &mut Flow) -> bool {
        let n = self.body.nodes.len();
        let [a, b] = flow.stag;
        let moved = if flow.u[b][3] < 0.0 {
            let Some(j) = (b..n).find(|&j| flow.u[j][3] > 0.0) else { return false };
            flow.u[b..j].iter_mut().for_each(|u| u[3] = -u[3]);
            flow.stag = [j - 1, j];
            true
        } else if flow.u[a][3] < 0.0 {
            let Some(j) = (0..=a).rev().find(|&j| flow.u[j][3] > 0.0) else { return false };
            flow.u[j + 1..=a].iter_mut().for_each(|u| u[3] = -u[3]);
            flow.stag = [j, j + 1];
            true
        } else {
            false
        };
        let [a, b] = flow.stag;
        if a == 0 || b + 1 >= n {
            return false;
        }
        let speed = [flow.u[a][3], flow.u[b][3]];
        if !(speed[0] > 0.0 && speed[1] > 0.0) {
            return false;
        }
        self.place_stagnation(flow, speed);
        if moved {
            self.link(flow);
        }
        true
    }

    pub fn follow_transition(&self, flow: &mut Flow, pace: &mut Pace) {
        for side in [LOWER, UPPER] {
            let nodes = flow.side(side);
            let count = nodes.len();
            let old = nodes.iter().position(|&i| flow.turbulent[i]).unwrap_or(count).max(1) - 1;
            let kept: Vec<f64> = nodes.iter().map(|&i| flow.u[i][2]).collect();
            let mut new = self.amplify(flow, side, &nodes, old);
            if pace.held {
                new = old;
            }
            new = new.min(old + FORWARD);
            pace.moved[side] = new as isize - old as isize;
            self.move_transition(flow, &nodes, &kept, old, new);
        }
    }

    fn move_transition(&self, flow: &mut Flow, nodes: &[usize], kept: &[f64], old: usize, new: usize) {
        let count = nodes.len();
        if new == old {
            for (&i, s) in nodes.iter().zip(kept) {
                flow.u[i][2] = *s;
            }
        } else if new < old {
            let start = shear_at_transition(&self.gas, &constant::<0>(&flow.u[nodes[new + 1]])).v;
            let end = if old + 1 < count { flow.u[nodes[old + 1]][2] } else { start };
            let xi = |k: usize| flow.xi[nodes[k]];
            let (from, length) = (xi(new + 1), xi((old + 1).min(count - 1)) - xi(new + 1));
            for (k, &i) in nodes.iter().enumerate().take(old + 1).skip(new + 1) {
                let f = if new + 1 == old {
                    1.0
                } else if length == 0.0 || k == new + 1 {
                    0.0
                } else {
                    (flow.xi[i] - from) / length
                };
                flow.u[i][2] = start + f * (end - start);
                flow.turbulent[i] = true;
            }
        } else {
            for &i in &nodes[old..=new] {
                flow.turbulent[i] = false;
            }
            for k in new + 1..count {
                flow.u[nodes[k]][2] = kept[k];
            }
        }
    }

    fn nudge(&self, flow: &mut Flow) {
        for side in [LOWER, UPPER] {
            let nodes = flow.side(side);
            let Some(turbulent) = nodes.iter().position(|&i| flow.turbulent[i]) else { continue };
            let old = turbulent.max(1) - 1;
            let new = match flow.outside[side] {
                o if o > 0.0 => (old + 1).min(nodes.len() - 1),
                o if o < 0.0 => old.max(2) - 1,
                _ => continue,
            };
            let kept: Vec<f64> = nodes.iter().map(|&i| flow.u[i][2]).collect();
            self.move_transition(flow, &nodes, &kept, old, new);
        }
    }

    /// Behind the present point `old` the layer is turbulent and tells nothing about the laminar one, so that keeps the shape it had there.
    /// Otherwise a short bubble that weakens for a moment lets transition jump to the trailing edge.
    fn amplify(&self, flow: &mut Flow, side: usize, nodes: &[usize], old: usize) -> usize {
        const TRIES: usize = 20;
        let trip = self.trip(flow, side);
        let mut before = flow.u[nodes[0]];
        before[2] = 0.0;
        for k in 1..nodes.len() {
            let i = nodes[k];
            if trip.is_some_and(|t| flow.xi[i] > t) {
                return k - 1;
            }
            let mut u = flow.u[i];
            if k > old {
                if k == old + 1 && turns(&self.gas, [&before, &u], [flow.xi[nodes[k - 1]], flow.xi[i]]).is_some() {
                    return old;
                }
                u = before;
                u[2] *= 1.01;
            }
            let dx = flow.xi[i] - flow.xi[nodes[k - 1]];
            let first = growth_rate(&self.gas, &constant::<0>(&before)).v;
            for attempt in 0..TRIES {
                let mut s = constant::<1>(&u);
                s[2] = Dual::var(u[2], 0);
                let r = s[2] - before[2] - 0.5 * dx * (first + growth_rate(&self.gas, &s));
                if r.v.abs() < 1e-12 {
                    break;
                }
                let most = 0.5 * (1.01 - attempt as f64 / TRIES as f64);
                u[2] += (-r.v / r.d[0]).clamp(-most, most);
            }
            if u[2] > self.gas.ncrit {
                return k - 1;
            }
            flow.u[i][2] = u[2];
            before = u;
        }
        nodes.len() - 1
    }

    /// When transition keeps jumping between neighbours for `patience` iterations it stays where it is.
    pub fn iterate(&self, flow: &mut Flow, aim: Aim, most: usize, patience: usize) -> Option<usize> {
        const MOVES: usize = 4;
        const STUCK: usize = 6;
        let mut stuck = 0;
        let mut pace = Pace::default();
        let mut moves = 0;
        for round in 0..most {
            let equations = self.equations(flow);
            let r = equations.iter().flat_map(|e| e.r).map(|r| r * r).sum::<f64>().sqrt();
            if !r.is_finite() {
                return None;
            }
            let short = match aim {
                Aim::Alpha => false,
                Aim::Lift(target) => (self.forces(flow).0.cl - target).abs() > 1e-9,
            };
            if r < TOLERANCE && !short {
                let off = flow.outside[0].abs().max(flow.outside[1].abs());
                if off == 0.0 || moves == MOVES {
                    return (off < 0.5).then_some(round);
                }
                moves += 1;
                self.nudge(flow);
                continue;
            }
            let (step, turn) = self.step(flow, &equations, aim)?;
            stuck = if self.update(flow, &step, turn) < 0.03 { stuck + 1 } else { 0 };
            if stuck > STUCK || !self.follow_stagnation(flow) {
                return None;
            }
            pace.held = moves > 0 || round >= patience && pace.moved.iter().all(|m| m.abs() < 2);
            self.follow_transition(flow, &mut pace);
        }
        None
    }

    pub fn forces(&self, flow: &Flow) -> (Forces, Vec<f64>) {
        let n = self.body.nodes.len();
        let speed: Vec<f64> = flow.u[..n].iter().map(|u| u[3]).collect();
        let (mut f, by_speed) = pressure_forces(&self.body.nodes, &self.gas, &speed, flow.alpha);
        let (sin, cos) = flow.alpha.sin_cos();
        // Squire and Young from the end of the wake
        let last = flow.u[flow.u.len() - 1];
        let uk = self.gas.speed::<0>(Dual::num(last[3])).v;
        f.cd = 2.0 * last[0] * uk.powf(0.5 * (5.0 + last[1] / last[0]));
        for side in [LOWER, UPPER] {
            let mut from = flow.x_stag;
            let mut before = 0.0;
            for i in flow.side(side) {
                let stress = self.wall_stress(flow, i);
                let p = self.body.nodes[i];
                f.cd_friction += 0.5 * (before + stress) * ((p[0] - from[0]) * cos + (p[1] - from[1]) * sin);
                (from, before) = (p, stress);
            }
        }
        (f, by_speed)
    }

    pub fn wall_stress(&self, flow: &Flow, i: usize) -> f64 {
        let u = constant::<0>(&flow.u[i]);
        let uk = self.gas.speed(u[3]).v;
        friction(&self.gas, flow.regime(i), &u, 0.0).v * self.gas.rho(uk) * uk * uk
    }

    pub fn shape_factor(&self, flow: &Flow, i: usize) -> f64 {
        shape::<0>(&self.gas, &constant(&flow.u[i]), flow.dead_air(i)).v
    }
}

pub fn pressure_forces(nodes: &[Vec2], gas: &Gas, speed: &[f64], alpha: f64) -> (Forces, Vec<f64>) {
    let n = nodes.len();
    let (sin, cos) = alpha.sin_cos();
    let mut f = Forces::default();
    let mut by_speed = vec![0.0; n];
    let cp: Vec<[f64; 2]> = speed.iter().map(|&u| gas.cp(u)).collect();
    for i in 0..n {
        let j = if i == 0 { n - 1 } else { i - 1 };
        let (a, b) = (nodes[j], nodes[i]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let arm = |p: Vec2| d[0] * (p[0] - CP_CENTRE[0]) + d[1] * (p[1] - CP_CENTRE[1]);
        let mean = 0.5 * (cp[i][0] + cp[j][0]);
        let across = -d[0] * cos - d[1] * sin;
        f.cl += across * mean;
        f.cl_alpha += mean * (sin * d[0] - cos * d[1]);
        by_speed[i] += 0.5 * across * cp[i][1];
        by_speed[j] += 0.5 * across * cp[j][1];
        let (pa, pb) = (cp[j][0], cp[i][0]);
        f.cm += pa * (arm(a) / 3.0 + arm(b) / 6.0) + pb * (arm(a) / 6.0 + arm(b) / 3.0);
    }
    (f, by_speed)
}
