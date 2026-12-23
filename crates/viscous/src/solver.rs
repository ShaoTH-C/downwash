use std::collections::VecDeque;

use foil::Shape;
use serde::Serialize;

use crate::closures::Gas;
use crate::coupled::{Aim, Flow, Problem};
use crate::panels::Body;
use crate::{Op, Point, estimate};

pub const NODES: usize = 199;

const MOST: usize = 25;
/// Iterations after which transition stays between its nodes instead of jumping between two of them.
const PATIENCE: usize = 12;
const GIVE_UP: usize = 4;

pub struct Solver {
    problem: Problem,
    last: Option<Flow>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Layer {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub cp: Vec<f64>,
    pub cp_inviscid: Vec<f64>,
    /// displacement and momentum thickness, in chords
    pub delta: Vec<f64>,
    pub theta: Vec<f64>,
    pub shape: Vec<f64>,
    /// skin friction over the dynamic pressure of the free stream
    pub cf: Vec<f64>,
    pub n: Vec<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Layers {
    pub upper: Layer,
    pub lower: Layer,
    pub wake: Layer,
}

impl Solver {
    pub fn new(shape: &Shape, op: &Op) -> Option<Solver> {
        Solver::with_nodes(shape, op, NODES)
    }

    pub fn with_nodes(shape: &Shape, op: &Op, nodes: usize) -> Option<Solver> {
        Some(Solver::from_body(Body::new(shape.panels(nodes).into_iter().rev().collect(), None)?, op))
    }

    pub(crate) fn from_body(body: Body, op: &Op) -> Solver {
        Solver { problem: Problem::new(body, Gas::new(op), op.trip), last: None }
    }

    fn fresh(&self, alpha: f64) -> Option<Flow> {
        let mut flow = self.problem.outer(alpha)?;
        self.problem.start(&mut flow);
        self.problem.follow_stagnation(&mut flow).then_some(flow)
    }

    fn try_from(&mut self, flow: Option<Flow>, aim: Aim, most: usize) -> bool {
        let Some(mut flow) = flow else { return false };
        let good = self.problem.iterate(&mut flow, aim, most, PATIENCE).is_some();
        if good {
            flow.forget();
            self.last = Some(flow);
        }
        good
    }

    fn walk(&mut self, alpha: f64) -> bool {
        const TRIES: usize = 10;
        const LEAST: f64 = 1e-3;
        let Some(start) = self.last.clone() else { return false };
        let mut step = alpha - start.alpha;
        for _ in 0..TRIES {
            let from = self.last.as_ref().unwrap();
            let left = alpha - from.alpha;
            if step.abs() > left.abs() {
                step = left;
            }
            if self.try_from(self.problem.carry(from, from.alpha + step), Aim::Alpha, MOST) {
                if step == left {
                    return true;
                }
                step *= 1.5;
            } else {
                step *= 0.5;
                if step.abs() < LEAST {
                    break;
                }
            }
        }
        self.last = Some(start);
        false
    }

    fn by_way_of(&mut self, angle: f64, by: f64) -> bool {
        self.try_from(self.fresh(angle + by), Aim::Alpha, MOST) && self.walk(angle)
    }

    fn around(&mut self, angle: f64) -> bool {
        self.by_way_of(angle, 0.01) || self.by_way_of(angle, -0.01)
    }

    /// `alpha` in degrees. None when Newton does not converge, from the last point or from nothing.
    pub fn at(&mut self, alpha: f64) -> Option<Point> {
        let angle = alpha.to_radians();
        let good = self.walk(angle)
            // the start alone goes wrong at some angles, for example with the stagnation point exactly on a node
            || self.try_from(self.fresh(angle), Aim::Alpha, MOST)
            || self.around(angle)
            || [0.02, -0.02, 0.035, -0.035].into_iter().any(|by| self.by_way_of(angle, by));
        good.then(|| Point { alpha, ..self.point() })
    }

    pub fn reach(&mut self, alpha: f64) -> Option<Point> {
        if let Some(p) = self.at(alpha) {
            return Some(p);
        }
        for part in [0.5, 0.75, 0.0] {
            if self.at(part * alpha).is_some() {
                let steps = ((1.0 - part) * alpha).abs().ceil() as usize;
                for k in 1..steps {
                    self.at(alpha * (part + (1.0 - part) * k as f64 / steps as f64));
                }
                return self.at(alpha);
            }
        }
        None
    }

    pub fn at_cl(&mut self, cl: f64) -> Option<Point> {
        const TRIES: usize = 24;
        if self.last.is_none() && ![0.0, 3.0, -2.0].into_iter().any(|a| self.at(a).is_some()) {
            return None;
        }
        let mut limit = 3.0f64;
        let mut slope = 0.11;
        let mut direct = true;
        for _ in 0..TRIES {
            let now = self.point();
            let miss = cl - now.cl;
            if miss.abs() < 1e-7 {
                return Some(now);
            }
            let from = self.last.clone();
            if direct && miss.abs() < 0.3 {
                if let Some(p) = self.settle(cl) {
                    return Some(p);
                }
                self.last = from.clone();
                direct = false;
            }
            let step = (miss / slope).clamp(-limit, limit);
            match self.at(now.alpha + step) {
                Some(p) => slope = ((p.cl - now.cl) / step).clamp(0.03, 0.2),
                None => {
                    self.last = from;
                    limit = 0.5 * step.abs();
                }
            }
        }
        None
    }

    /// Newton with the lift given. The wake belongs to the angle at the start, so once more from where it ends.
    fn settle(&mut self, cl: f64) -> Option<Point> {
        for _ in 0..4 {
            let before = self.last.as_ref()?.alpha;
            let flow = self.problem.carry(self.last.as_ref()?, before);
            if !self.try_from(flow, Aim::Lift(cl), MOST) {
                return None;
            }
            if (self.last.as_ref()?.alpha - before).abs() < 1e-5 {
                return Some(self.point());
            }
        }
        None
    }

    fn point(&self) -> Point {
        let flow = self.last.as_ref().unwrap();
        let (f, _) = self.problem.forces(flow);
        let [lower, upper] = flow.xtr;
        Point { alpha: flow.alpha.to_degrees(), cl: f.cl, cd: f.cd, cdp: f.cd - f.cd_friction, cm: f.cm, xtr: [upper, lower], ok: true }
    }

    pub fn layers(&self) -> Option<Layers> {
        let flow = self.last.as_ref()?;
        let p = &self.problem;
        let outer = p.outer_cp(flow);
        let foil = p.body.nodes.len();
        let layer = |side: usize| {
            let mut out = Layer::default();
            for i in flow.side(side) {
                let [x, y] = if i < foil { p.body.nodes[i] } else { flow.wake.nodes[i - foil] };
                let [theta, delta, sa, ue] = flow.u[i];
                out.x.push(x);
                out.y.push(y);
                out.cp.push(p.gas.cp(ue)[0]);
                out.cp_inviscid.push(outer[i]);
                out.delta.push(delta);
                out.theta.push(theta);
                out.shape.push(p.shape_factor(flow, i));
                out.cf.push(if i < foil { p.wall_stress(flow, i) } else { 0.0 });
                if !flow.turbulent[i] {
                    out.n.push(sa);
                }
            }
            out
        };
        Some(Layers { lower: layer(0), upper: layer(1), wake: layer(2) })
    }
}

/// A polar, one point per call: from the angle with the least drag upwards, then downwards, then once more what failed.
pub struct Sweep {
    solver: Option<Solver>,
    guess: Vec<Point>,
    order: VecDeque<usize>,
    tried: Vec<u8>,
    found: Vec<Option<Flow>>,
}

impl Sweep {
    pub fn new(shape: &Shape, op: &Op, alpha: &[f64]) -> Sweep {
        let mut angles = alpha.to_vec();
        angles.sort_by(f64::total_cmp);
        let guess: Vec<Point> = estimate(shape, op, &angles).into_iter().map(|p| Point { ok: false, ..p }).collect();
        let n = guess.len();
        let start = (0..n).min_by(|&i, &j| guess[i].cd.total_cmp(&guess[j].cd)).unwrap_or(0);
        Sweep { solver: Solver::new(shape, op), order: (start..n).chain((0..start).rev()).collect(), tried: vec![0; n], found: vec![None; n], guess }
    }

    pub fn left(&self) -> usize {
        self.order.len()
    }

    fn neighbours(&self, i: usize) -> [Option<&Flow>; 2] {
        let below = self.found[..i].iter().rev().flatten().next();
        let above = self.found[i + 1..].iter().flatten().next();
        let mut both = [below, above];
        let at = self.guess[i].alpha.to_radians();
        let far = |f: Option<&Flow>| f.map_or(f64::MAX, |f| (f.alpha - at).abs());
        if far(above) < far(below) {
            both.swap(0, 1);
        }
        both
    }

    fn lost_before(&self, i: usize) -> usize {
        let lost = |j: &usize| self.found[*j].is_none();
        let below = (0..i).rev().take_while(lost).filter(|&j| self.tried[j] > 0).count();
        let above = (i + 1..self.found.len()).take_while(lost).filter(|&j| self.tried[j] > 0).count();
        below.max(above)
    }

    fn solve(&mut self, i: usize) -> Option<Point> {
        let alpha = self.guess[i].alpha;
        let from = self.neighbours(i).map(|f| f.cloned());
        // past the last point that converged there is mostly nothing more
        if from[0].is_some() && from[1].is_none() && self.lost_before(i) >= GIVE_UP {
            return None;
        }
        let solver = self.solver.as_mut()?;
        let [near, other] = from;
        let alone = near.is_none();
        solver.last = near;
        let angle = alpha.to_radians();
        let good = if self.tried[i] > 0 {
            false
        } else if alone {
            solver.at(alpha).is_some()
        } else {
            solver.walk(angle) || solver.try_from(solver.fresh(angle), Aim::Alpha, MOST) || solver.around(angle)
        };
        let good = good || other.is_some() && {
            solver.last = other;
            solver.walk(angle)
        };
        let p = good.then(|| Point { alpha, ..solver.point() });
        if p.is_some() {
            self.found[i] = solver.last.clone();
        }
        p
    }
}

impl Iterator for Sweep {
    type Item = Point;

    /// `ok` is false and the numbers are the network's where the solver finds nothing.
    fn next(&mut self) -> Option<Point> {
        loop {
            let i = self.order.pop_front()?;
            if let Some(p) = self.solve(i) {
                return Some(p);
            }
            self.tried[i] += 1;
            if self.tried[i] == 2 {
                return Some(self.guess[i]);
            }
            self.order.push_back(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: Op = Op { reynolds: 1e6, mach: 0.0, ncrit: 9.0, trip: [1.0; 2] };

    fn shape() -> Shape {
        Shape::new(crate::naca::four("2412", 100))
    }

    #[test]
    fn a_given_lift_is_the_point_at_its_angle() {
        for cl in [-0.2, 0.7, 1.1] {
            let p = Solver::new(&shape(), &FREE).unwrap().at_cl(cl).unwrap();
            assert!((p.cl - cl).abs() < 1e-6, "{p:?}");
            let q = Solver::new(&shape(), &FREE).unwrap().reach(p.alpha).unwrap();
            assert!((q.cl - cl).abs() < 1e-3 && (q.cd / p.cd - 1.0).abs() < 1e-3, "{p:?} {q:?}");
        }
    }

    #[test]
    fn a_trip_forces_transition() {
        let free = Solver::new(&shape(), &FREE).unwrap().reach(2.0).unwrap();
        for trip in [[0.1, 1.0], [1.0, 0.3], [0.05, 0.05]] {
            let p = Solver::new(&shape(), &Op { trip, ..FREE }).unwrap().reach(2.0).unwrap();
            for ((x, t), natural) in p.xtr.iter().zip(trip).zip(free.xtr) {
                if t < natural {
                    assert!((x - t).abs() < 1e-3, "{trip:?} {p:?}");
                } else {
                    assert!((x - natural).abs() < 0.05, "{trip:?} {p:?}");
                }
            }
            assert!(p.cd > free.cd, "{p:?} {free:?}");
        }
    }

    #[test]
    fn compressibility_raises_the_lift() {
        let slow = Solver::new(&shape(), &FREE).unwrap().reach(2.0).unwrap();
        let fast = Solver::new(&shape(), &Op { mach: 0.4, ..FREE }).unwrap().reach(2.0).unwrap();
        // Prandtl and Glauert: 1.09
        assert!((1.05..1.18).contains(&(fast.cl / slow.cl)), "{}", fast.cl / slow.cl);
    }
}
