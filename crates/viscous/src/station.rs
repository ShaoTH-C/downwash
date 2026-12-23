//! Residuals of the boundary layer equations between two stations: momentum, shape parameter, amplification or shear lag.

use crate::closures::{Gas, Lag, Regime, Station, friction, growth_rate, shear_at_transition};
use crate::dual::Dual;

/// theta, delta*, amplification or root of the shear stress coefficient, edge speed
pub type State = [f64; 4];

/// Unknowns of an interval: both states, then both distances from the stagnation point.
pub type Wide = Dual<10>;

fn mean<const N: usize>(a: Dual<N>, b: Dual<N>) -> Dual<N> {
    0.5 * (a + b)
}

fn upwinding<const N: usize>(a: &Station<N>, b: &Station<N>) -> Dual<N> {
    let c = if b.regime == Regime::Wake { 1.0 } else { 5.0 };
    let ratio = (b.hk - 1.0) / (a.hk - 1.0);
    let l = if ratio.v < 0.0 { (-ratio).ln() } else { ratio.ln() };
    let mut l2 = l.sq();
    if l2.v > 15.0 {
        l2 = Dual::num(15.0);
    }
    1.0 - 0.5 * (-c * l2 / b.hk.sq()).exp()
}

pub fn interval<const N: usize>(gas: &Gas, a: &Station<N>, b: &Station<N>, x: [Dual<N>; 2]) -> [Dual<N>; 3] {
    let dx = x[1] - x[0];
    let logs = [(b.th / a.th).ln(), (b.hs / a.hs).ln(), (b.uk / a.uk).ln(), (x[1] / x[0]).ln()];
    let last = if b.regime == Regime::Laminar {
        b.sa - a.sa - mean(a.growth, b.growth) * dx
    } else {
        let upw = upwinding(a, b);
        let up = |p: Dual<N>, q: Dual<N>| p + upw * (q - p);
        Lag {
            us: mean(a.us, b.us),
            cteq: up(a.cteq, b.cteq),
            cf: up(a.cf, b.cf),
            hk: up(a.hk, b.hk),
            ret: mean(a.ret, b.ret),
            ds: mean(a.ds, b.ds),
            de: mean(a.de, b.de),
            sa: up(a.sa, b.sa),
        }
        .residual(b.regime == Regime::Wake, dx, (b.sa / a.sa).ln(), logs[2])
    };
    let [momentum, shape] = balance(gas, a, b, x, logs);
    [momentum, shape, last]
}

fn balance<const N: usize>(gas: &Gas, a: &Station<N>, b: &Station<N>, x: [Dual<N>; 2], [th, hs, ue, dist]: [Dual<N>; 4]) -> [Dual<N>; 2] {
    let upw = upwinding(a, b);
    let h = mean(a.h, b.h);
    let hw = 0.5 * (a.gap / a.th + b.gap / b.th);
    let [fa, fb] = [a.cf * x[0] / a.th, b.cf * x[1] / b.th];
    let mid = [mean(a.th, b.th), mean(a.ds, b.ds), mean(a.sa, b.sa), mean(a.ue, b.ue)];
    let fm = friction(gas, b.regime, &mid, 0.0) * mean(x[0], x[1]) / mid[0];
    let momentum = th + (2.0 + h + hw - mean(a.m2, b.m2)) * ue - 0.5 * dist * (0.25 * (fa + fb) + 0.5 * fm);

    let [da, db] = [a.cdi * x[0] / a.th, b.cdi * x[1] / b.th];
    let (pa, pb) = (0.5 * fa - da, 0.5 * fb - db);
    let shape = hs + (2.0 * mean(a.hss(), b.hss()) / mean(a.hs, b.hs) + 1.0 - h - hw) * ue + dist * (pa + upw * (pb - pa));
    [momentum, shape]
}

/// The first station: a wedge flow with speed proportional to distance, all changes known.
pub fn similarity<const N: usize>(gas: &Gas, u: &[Dual<N>; 4], x: f64) -> [Dual<N>; 3] {
    let s = Station::new(gas, Regime::Laminar, u, 0.0);
    let (zero, one, x) = (Dual::num(0.0), Dual::num(1.0), Dual::num(x));
    let [momentum, shape] = balance(gas, &s, &s, [x, x], [zero, zero, one, one]);
    [momentum, shape, 2.0 * s.sa]
}

pub const START: f64 = 1e-6;

pub fn stagnation(u: [&[Wide; 4]; 2], x: [Wide; 2]) -> [Wide; 4] {
    let dx = x[1] - x[0];
    let (w1, w2) = (x[1] / dx, -x[0] / dx);
    let ratio = x[1] / x[0];
    let slope = u[0][3] * ratio / dx - u[1][3] / (ratio * dx);
    [w1 * u[0][0] + w2 * u[1][0], w1 * u[0][1] + w2 * u[1][1], w1 * u[0][2] + w2 * u[1][2], slope * START]
}

fn between(u: [&[Wide; 4]; 2], x: [Wide; 2], at: Wide, n: f64) -> [Wide; 4] {
    let w = (at - x[0]) / (x[1] - x[0]);
    let mut s: [Wide; 4] = std::array::from_fn(|k| u[0][k] + w * (u[1][k] - u[0][k]));
    s[2] = Dual::num(n);
    s
}

fn transition_point(gas: &Gas, u: [&[Wide; 4]; 2], x: [Wide; 2]) -> Option<Wide> {
    const TRIES: usize = 20;
    let ends = [u[0].map(|q| q.v), u[1].map(|q| q.v)];
    let (x1, dx) = (x[0].v, x[1].v - x[0].v);
    let first = growth_rate(gas, &ends[0].map(Dual::<0>::num)).v;
    let miss = |t: Dual<1>| {
        let w = (t - x1) / dx;
        let mut s: [Dual<1>; 4] = std::array::from_fn(|k| ends[0][k] + w * (ends[1][k] - ends[0][k]));
        s[2] = Dual::num(gas.ncrit);
        gas.ncrit - ends[0][2] - 0.5 * (t - x1) * (first + growth_rate(gas, &s))
    };
    let mut t = x1 + 0.5 * dx;
    let mut slope = 0.0;
    let mut found = false;
    for k in 0..TRIES {
        let r = miss(Dual::var(t, 0));
        slope = r.d[0];
        if r.v.abs() < 1e-10 {
            found = true;
            break;
        }
        let most = 0.2 * dx * (1.1 - k as f64 / TRIES as f64);
        t -= (r.v / slope).clamp(-most, most);
    }
    if !found || !t.is_finite() {
        return None;
    }
    let at = Dual::num(t);
    let s = between(u, x, at, gas.ncrit);
    let r = gas.ncrit - u[0][2] - 0.5 * (at - x[0]) * (growth_rate(gas, u[0]) + growth_rate(gas, &s));
    Some(at - (r - r.v) / slope)
}

pub fn turns(gas: &Gas, u: [&State; 2], x: [f64; 2]) -> Option<f64> {
    let [a, b] = u.map(|u| u.map(Dual::num));
    transition_point(gas, [&a, &b], x.map(Dual::num)).map(|t| t.v).filter(|t| *t <= x[1])
}

pub struct Change {
    pub r: [Wide; 3],
    pub at: f64,
    pub real: bool,
}

/// A laminar and a turbulent part, with the point between them. `trip` is a distance at which transition is forced.
pub fn transition(gas: &Gas, u: [&[Wide; 4]; 2], x: [Wide; 2], trip: Option<f64>) -> Change {
    let free = transition_point(gas, u, x).filter(|t| trip.is_none_or(|trip| t.v < trip));
    let edge = 1e-3 * (x[1].v - x[0].v);
    let at = free.unwrap_or_else(|| Dual::num(trip.unwrap_or(f64::MAX).clamp(x[0].v + edge, x[1].v - edge)));
    let mut front = between(u, x, at, gas.ncrit);
    let mut back = front;
    if free.is_none() {
        front[2] = u[0][2] + growth_rate(gas, u[0]) * (at - x[0]);
    }
    back[2] = shear_at_transition(gas, &back);
    let station = |regime, u| Station::new(gas, regime, u, 0.0);
    let laminar = interval(gas, &station(Regime::Laminar, u[0]), &station(Regime::Laminar, &front), [x[0], at]);
    let turbulent = interval(gas, &station(Regime::Turbulent, &back), &station(Regime::Turbulent, u[1]), [at, x[1]]);
    // the amplification equation has already given the point, or does not matter when it is forced
    let lag = if free.is_some() { laminar[2] + turbulent[2] } else { turbulent[2] };
    Change { r: [laminar[0] + turbulent[0], laminar[1] + turbulent[1], lag], at: at.v, real: free.is_some() || trip.is_some() }
}
