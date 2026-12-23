//! Four-digit sections for the tests, so that they do not lean on another crate.

pub(crate) fn four(digits: &str, n: usize) -> Vec<[f64; 2]> {
    let d: Vec<f64> = digits.bytes().map(|b| (b - b'0') as f64).collect();
    let (m, p, t) = (d[0] / 100.0, d[1] / 10.0, (10.0 * d[2] + d[3]) / 100.0);
    let at = |i: usize, side: f64| {
        let x = 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / n as f64).cos());
        let half = 5.0 * t * (0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1015 * x.powi(4));
        let camber = if m == 0.0 {
            0.0
        } else if x < p {
            m / (p * p) * (2.0 * p * x - x * x)
        } else {
            m / (1.0 - p).powi(2) * (1.0 - 2.0 * p + 2.0 * p * x - x * x)
        };
        [x, camber + side * half]
    };
    (0..=n).rev().map(|i| at(i, 1.0)).chain((1..=n).map(|i| at(i, -1.0))).collect()
}
