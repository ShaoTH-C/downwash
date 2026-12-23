//! Closure relations of the integral boundary layer, after mfoil (Fidkowski 2022), which follows Drela and Giles 1987 and XFOIL's paper of 1989.

use crate::Op;
use crate::dual::Dual;

const GAMMA: f64 = 1.4;
/// Sutherland's constant over the stagnation temperature
const SUTHERLAND: f64 = 0.35;
// G = GA sqrt(1 + GB beta) + GC / (H Re_theta sqrt(cf / 2))
const GA: f64 = 6.7;
const GB: f64 = 0.75;
const GC: f64 = 18.0;
const LAG: f64 = 5.6;
/// dissipation length in the wake over the one at a wall
const WAKE_LENGTH: f64 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regime {
    Laminar,
    Turbulent,
    Wake,
}

#[derive(Clone, Copy, Debug)]
pub struct Gas {
    pub mach: f64,
    pub beta: f64,
    pub lambda: f64,
    pub enthalpy: f64,
    pub viscosity: f64,
    pub density: f64,
    pub ncrit: f64,
}

impl Gas {
    pub fn new(op: &Op) -> Gas {
        let m2 = op.mach * op.mach;
        let g = GAMMA - 1.0;
        let beta = (1.0 - m2).sqrt();
        let mut gas = Gas {
            mach: op.mach,
            beta,
            lambda: m2 / (1.0 + beta).powi(2),
            enthalpy: 0.0,
            viscosity: 1.0 / op.reynolds,
            density: (1.0 + 0.5 * g * m2).powf(1.0 / g),
            ncrit: op.ncrit,
        };
        if op.mach > 0.0 {
            gas.enthalpy = (1.0 + 0.5 * g * m2) / (g * m2);
            let t = 1.0 - 0.5 / gas.enthalpy;
            gas.viscosity /= t.powf(1.5) * (1.0 + SUTHERLAND) / (t + SUTHERLAND);
        }
        gas
    }

    /// Karman-Tsien: compressible from incompressible speed.
    pub fn speed<const N: usize>(&self, u: Dual<N>) -> Dual<N> {
        if self.mach == 0.0 {
            return u;
        }
        u * (1.0 - self.lambda) / (1.0 - self.lambda * u.sq())
    }

    pub fn cp(&self, u: f64) -> [f64; 2] {
        let cp = 1.0 - u * u;
        let k = 0.5 * self.lambda * (1.0 + self.beta);
        let den = self.beta + k * cp;
        [cp / den, -2.0 * u * self.beta / (den * den)]
    }

    pub fn mach2<const N: usize>(&self, uk: Dual<N>) -> Dual<N> {
        if self.mach == 0.0 {
            return Dual::num(0.0);
        }
        uk.sq() / ((GAMMA - 1.0) * (self.enthalpy - 0.5 * uk.sq()))
    }

    pub fn rho(&self, uk: f64) -> f64 {
        let m2 = self.mach2::<0>(Dual::num(uk)).v;
        self.density / (1.0 + 0.5 * (GAMMA - 1.0) * m2).powf(1.0 / (GAMMA - 1.0))
    }

    fn re_theta<const N: usize>(&self, th: Dual<N>, uk: Dual<N>, m2: Dual<N>) -> Dual<N> {
        if self.mach == 0.0 {
            return th * uk * (self.density / self.viscosity);
        }
        let g = GAMMA - 1.0;
        let t = 1.0 - uk.sq() * (0.5 / self.enthalpy);
        let mu = t.powf(1.5) * (1.0 + SUTHERLAND) / (t + SUTHERLAND) * self.viscosity;
        let rho = (1.0 + 0.5 * g * m2).powf(-1.0 / g) * self.density;
        rho * uk * th / mu
    }
}

fn floor(regime: Regime) -> f64 {
    if regime == Regime::Wake { 1.00005 } else { 1.05 }
}

fn hs_laminar<const N: usize>(hk: Dual<N>) -> Dual<N> {
    let a = hk - 4.35;
    if hk.v < 4.35 {
        (0.0111 * a.sq() - 0.0278 * a.sq() * a) / (hk + 1.0) + 1.528 - 0.0002 * (a * hk).sq()
    } else {
        0.015 * a.sq() / hk + 1.528
    }
}

fn hs_turbulent<const N: usize>(hk: Dual<N>, ret: Dual<N>, m2: Dual<N>) -> Dual<N> {
    const LOW: f64 = 1.5;
    let ho = if ret.v > 400.0 { 3.0 + 400.0 / ret } else { Dual::num(4.0) };
    let reb = ret.at_least(200.0);
    let hs = if hk.v < ho.v {
        let hr = (ho - hk) / (ho - 1.0);
        LOW + 4.0 / reb + (2.0 - LOW - 4.0 / reb) * hr.sq() * 1.5 / (hk + 0.5)
    } else {
        let lr = reb.ln();
        let a = hk - ho + 4.0 / lr;
        let b = 0.007 * lr / a.sq() + 0.015 / hk;
        LOW + 4.0 / reb + (hk - ho).sq() * b
    };
    (hs + 0.028 * m2) / (1.0 + 0.014 * m2)
}

fn cf_laminar<const N: usize>(hk: Dual<N>, ret: Dual<N>) -> Dual<N> {
    let num = if hk.v < 5.5 {
        let a = 5.5 - hk;
        0.0727 * a.sq() * a / (hk + 1.0) - 0.07
    } else {
        0.015 * (1.0 - 1.0 / (hk - 4.5)).sq() - 0.07
    };
    num / ret
}

fn cf_turbulent<const N: usize>(hk: Dual<N>, ret: Dual<N>, m2: Dual<N>) -> Dual<N> {
    let fc = (1.0 + 0.5 * (GAMMA - 1.0) * m2).sqrt();
    let mut a = -1.33 * hk;
    if a.v < -17.0 {
        a = 3.0 * ((a + 17.0) / 3.0).exp() - 20.0;
    }
    let b = (ret / fc).ln().at_least(3.0) / std::f64::consts::LN_10;
    let c = -1.74 - 0.31 * hk;
    let d = (4.0 - hk / 0.875).tanh();
    (0.3 * (a + c * b.ln()).exp() + 1.1e-4 * (d - 1.0)) / fc
}

fn cdi_laminar<const N: usize>(hk: Dual<N>, ret: Dual<N>) -> Dual<N> {
    let num = if hk.v < 4.0 {
        0.00205 * (4.0 - hk).powf(5.5) + 0.207
    } else {
        let a = (hk - 4.0).sq();
        0.207 - 0.0016 * a / (1.0 + 0.02 * a)
    };
    num / ret
}

fn slip<const N: usize>(hs: Dual<N>, hk: Dual<N>, h: Dual<N>, regime: Regime) -> Dual<N> {
    let us = 0.5 * hs * (1.0 - (hk.at_least(floor(regime)) - 1.0) / h / GB);
    if regime != Regime::Wake && us.v > 0.95 { Dual::num(0.98) } else { us }
}

fn equilibrium<const N: usize>(hk: Dual<N>, hs: Dual<N>, h: Dual<N>, ret: Dual<N>, us: Dual<N>, regime: Regime) -> Dual<N> {
    let hk = hk.at_least(floor(regime));
    let hkc = if regime == Regime::Wake { hk - 1.0 } else { (hk - 1.0 - GC / ret).at_least(0.01) };
    let k = 0.5 / (GA * GA * GB);
    (k * hs * (hk - 1.0) * hkc.sq() / ((1.0 - us) * h * hk.sq())).sqrt()
}

/// dn/dx, Drela and Giles 1987 with a ramp at the critical Reynolds number.
fn growth<const N: usize>(th: Dual<N>, sa: Dual<N>, hk: Dual<N>, ret: Dual<N>, ncrit: f64) -> Dual<N> {
    const RAMP: f64 = 0.1;
    let hk = hk.at_least(1.05);
    let hmi = 1.0 / (hk - 1.0);
    let onset = 2.492 * hmi.powf(0.43) + 0.7 * ((14.0 * hmi - 9.24).tanh() + 1.0);
    let lr = ret.ln() / std::f64::consts::LN_10;
    // keeps dn/dx positive around the critical amplification
    let extra = ((5.0 * (sa - ncrit)).tanh() + 1.0) * 0.001 / th;
    if lr.v < onset.v - RAMP {
        return extra;
    }
    let rn = (lr - onset + RAMP) / (2.0 * RAMP);
    let rf = if rn.v >= 1.0 { Dual::num(1.0) } else { rn.sq() * (3.0 - 2.0 * rn) };
    let da = 0.028 * (hk - 1.0) - 0.0345 * (-(3.87 * hmi - 2.52).sq()).exp();
    let af = -0.05 + hmi * (2.7 + hmi * (-5.5 + 3.0 * hmi)) + 0.1 * (-20.0 * hmi).exp();
    rf * af * da / th + extra
}

/// Everything the equations need at one station. `gap` is the dead air behind a blunt trailing edge, `ds` without it.
#[derive(Clone, Copy, Debug)]
pub struct Station<const N: usize> {
    pub regime: Regime,
    pub th: Dual<N>,
    pub ds: Dual<N>,
    pub sa: Dual<N>,
    pub ue: Dual<N>,
    pub gap: f64,
    pub uk: Dual<N>,
    pub m2: Dual<N>,
    pub h: Dual<N>,
    pub hk: Dual<N>,
    pub ret: Dual<N>,
    pub hs: Dual<N>,
    pub cf: Dual<N>,
    pub cdi: Dual<N>,
    pub us: Dual<N>,
    pub de: Dual<N>,
    pub cteq: Dual<N>,
    pub growth: Dual<N>,
}

pub fn shape<const N: usize>(gas: &Gas, u: &[Dual<N>; 4], gap: f64) -> Dual<N> {
    let h = (u[1] - gap) / u[0];
    if gas.mach == 0.0 {
        return h;
    }
    let m2 = gas.mach2(gas.speed(u[3]));
    (h - 0.29 * m2) / (1.0 + 0.113 * m2)
}

pub fn friction<const N: usize>(gas: &Gas, regime: Regime, u: &[Dual<N>; 4], gap: f64) -> Dual<N> {
    if regime == Regime::Wake {
        return Dual::num(0.0);
    }
    let uk = gas.speed(u[3]);
    let m2 = gas.mach2(uk);
    let hk = shape(gas, u, gap);
    let ret = gas.re_theta(u[0], uk, m2);
    if regime == Regime::Laminar { cf_laminar(hk, ret) } else { cf_turbulent(hk, ret, m2) }
}

impl<const N: usize> Station<N> {
    pub fn new(gas: &Gas, regime: Regime, u: &[Dual<N>; 4], gap: f64) -> Station<N> {
        let zero = Dual::num(0.0);
        let [th, _, sa, ue] = *u;
        let ds = u[1] - gap;
        let uk = gas.speed(ue);
        let m2 = gas.mach2(uk);
        let h = ds / th;
        let hk = shape(gas, u, gap);
        let ret = gas.re_theta(th, uk, m2);
        let bounded = hk.at_least(floor(regime));
        let mut s = Station { regime, th, ds, sa, ue, gap, uk, m2, h, hk, ret, hs: zero, cf: zero, cdi: zero, us: zero, de: zero, cteq: zero, growth: zero };
        if regime == Regime::Laminar {
            s.hs = hs_laminar(bounded);
            s.cf = cf_laminar(hk, ret);
            s.cdi = cdi_laminar(hk, ret);
            s.growth = growth(th, sa, hk, ret, gas.ncrit);
            return s;
        }
        let wake = regime == Regime::Wake;
        s.hs = hs_turbulent(bounded, ret, m2);
        s.us = slip(s.hs, hk, h, regime);
        s.cteq = equilibrium(hk, s.hs, h, ret, s.us, regime);
        s.de = th * (3.15 + 1.72 / (hk - 1.0)) + ds;
        if s.de.v > 12.0 * th.v {
            s.de = 12.0 * th;
        }
        let rest = 0.995 - s.us;
        let mut cdi = (sa.sq() * rest * 2.0 + 0.3 * rest.sq() / ret) / s.hs;
        let laminar;
        if wake {
            laminar = 2.2 * (1.0 - 1.0 / hk).sq() / hk / (hs_laminar(bounded) * ret);
        } else {
            s.cf = cf_turbulent(hk, ret, m2);
            let low = 2.1 / ret.ln();
            cdi = cdi + s.cf * s.us / s.hs * (0.5 + 0.5 * ((hk - 1.0) / low).tanh());
            laminar = cdi_laminar(hk, ret);
        }
        if laminar.v > cdi.v {
            cdi = laminar;
        }
        s.cdi = if wake { 2.0 * cdi } else { cdi };
        s
    }

    pub fn lift<const M: usize>(&self, at: usize) -> Station<M> {
        Station {
            regime: self.regime,
            th: self.th.lift(at),
            ds: self.ds.lift(at),
            sa: self.sa.lift(at),
            ue: self.ue.lift(at),
            gap: self.gap,
            uk: self.uk.lift(at),
            m2: self.m2.lift(at),
            h: self.h.lift(at),
            hk: self.hk.lift(at),
            ret: self.ret.lift(at),
            hs: self.hs.lift(at),
            cf: self.cf.lift(at),
            cdi: self.cdi.lift(at),
            us: self.us.lift(at),
            de: self.de.lift(at),
            cteq: self.cteq.lift(at),
            growth: self.growth.lift(at),
        }
    }

    pub fn hss(&self) -> Dual<N> {
        self.m2 * (0.064 / (self.hk - 0.8) + 0.251)
    }
}

pub fn shear_at_transition<const N: usize>(gas: &Gas, u: &[Dual<N>; 4]) -> Dual<N> {
    let s = Station::new(gas, Regime::Turbulent, u, 0.0);
    let hk = s.hk.at_least(1.05);
    1.8 * (-3.3 / (hk - 1.0)).exp() * s.cteq
}

pub fn growth_rate<const N: usize>(gas: &Gas, u: &[Dual<N>; 4]) -> Dual<N> {
    let uk = gas.speed(u[3]);
    let m2 = gas.mach2(uk);
    growth(u[0], u[2], shape(gas, u, 0.0), gas.re_theta(u[0], uk, m2), gas.ncrit)
}

pub struct Lag<const N: usize> {
    pub us: Dual<N>,
    pub cteq: Dual<N>,
    pub cf: Dual<N>,
    pub hk: Dual<N>,
    pub ret: Dual<N>,
    pub ds: Dual<N>,
    pub de: Dual<N>,
    pub sa: Dual<N>,
}

impl<const N: usize> Lag<N> {
    /// `grown` is the change of ln(sa), `faster` the change of ln(ue).
    pub fn residual(&self, wake: bool, dx: Dual<N>, grown: Dual<N>, faster: Dual<N>) -> Dual<N> {
        let (a, c, length, low) = if wake { (GA * WAKE_LENGTH, 0.0, WAKE_LENGTH, 1.00005) } else { (GA, GC, 1.0, 1.05) };
        let hk = self.hk.at_least(low);
        let hkc = (hk - 1.0 - c / self.ret).at_least(0.01);
        // equilibrium due/dx / ue
        let uq = (0.5 * self.cf - (hkc / (a * hk)).sq()) / (GB * self.ds);
        LAG / GB / (1.0 + self.us) * (self.cteq - length * self.sa) * dx + 2.0 * self.de * (uq * dx - faster - grown)
    }
}
