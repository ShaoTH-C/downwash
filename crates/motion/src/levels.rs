use crate::linear::{Mode, Name};

// MIL-F-8785C, Class I, Category B, limits for level 1, 2, 3
const SHORT_PERIOD: [[f64; 2]; 3] = [[0.30, 2.0], [0.20, 2.0], [0.15, f64::INFINITY]]; // 3.2.2.1.2, table IV
const PHUGOID: [f64; 2] = [0.04, 0.0]; // 3.2.1.2
const PHUGOID_DOUBLE: f64 = 55.0; // 3.2.1.2 c, s
const DUTCH: [[f64; 3]; 3] = [[0.08, 0.15, 0.4], [0.02, 0.05, 0.4], [0.0, f64::NEG_INFINITY, 0.4]]; // 3.3.1.1, table VI: zeta, zeta wn, wn
const ROLL: [f64; 3] = [1.4, 3.0, 10.0]; // 3.3.1.2, table VII, time constant in s
const SPIRAL: [f64; 3] = [20.0, 8.0, 4.0]; // 3.3.1.3, table VIII, time to double in s

pub fn level(m: &Mode) -> Option<u8> {
    let first = |ok: [bool; 3]| ok.iter().position(|v| *v).map(|i| i as u8 + 1);
    let doubles = if m.half < 0.0 { -m.half } else { f64::INFINITY };
    match m.name {
        Name::ShortPeriod => first(SHORT_PERIOD.map(|[lo, hi]| (lo..=hi).contains(&m.zeta))),
        Name::Phugoid => first([m.zeta >= PHUGOID[0], m.zeta >= PHUGOID[1], doubles >= PHUGOID_DOUBLE]),
        Name::DutchRoll => first(DUTCH.map(|[z, zw, w]| m.zeta >= z && m.zeta * m.wn >= zw && m.wn >= w)),
        Name::Roll => first(ROLL.map(|t| m.value.re < 0.0 && -1.0 / m.value.re <= t)),
        Name::Spiral => first(SPIRAL.map(|t| doubles >= t)),
        Name::Other => None,
    }
}
