use crate::Error;

const SIDE: usize = 81;

/// The trailing edge is open as published.
pub fn naca(code: &str) -> Result<Vec<[f64; 2]>, Error> {
    ordinates(code, SIDE)
}

pub fn ordinates(code: &str, n: usize) -> Result<Vec<[f64; 2]>, Error> {
    let unknown = || Error::UnknownNaca { naca: code.to_string() };
    let (digits, suffix) = match code.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (code, None),
    };
    if !digits.is_ascii() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(unknown());
    }
    let digit = |i: usize| (digits.as_bytes()[i] - b'0') as f64;
    let (mean, t): (Box<dyn Fn(f64) -> [f64; 2]>, f64) = match digits.len() {
        4 => (four(digit(0) / 100.0, digit(1) / 10.0), digit(2) * 10.0 + digit(3)),
        5 => (five(&digits[..3]).ok_or_else(unknown)?, digit(3) * 10.0 + digit(4)),
        _ => return Err(unknown()),
    };
    if t == 0.0 {
        return Err(Error::NoThickness);
    }
    let half: Box<dyn Fn(f64) -> f64> = match suffix.map(str::as_bytes) {
        None => Box::new(standard),
        Some([i @ b'0'..=b'9', m @ b'2'..=b'6']) => modified((i - b'0') as f64, (m - b'0') as f64 / 10.0),
        _ => return Err(unknown()),
    };
    let side = |sign: f64| {
        let (mean, half) = (&mean, &half);
        move |k: usize| {
            let x = 0.5 * (1.0 - (std::f64::consts::PI * k as f64 / (n - 1) as f64).cos());
            let y = t / 100.0 * half(x);
            let [c, m] = mean(x);
            let (sin, cos) = m.atan().sin_cos();
            [x - sign * y * sin, c + sign * y * cos]
        }
    };
    Ok((0..n).rev().map(side(1.0)).chain((1..n).map(side(-1.0))).collect())
}

// half thickness of a section of thickness 1, NACA report 460
fn standard(x: f64) -> f64 {
    5.0 * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1015 * x.powi(4))
}

// Stack and von Doenhoff, NACA report 492; coefficients as in NASA TM-4741
fn modified(index: f64, m: f64) -> Box<dyn Fn(f64) -> f64> {
    let d1 = match (m * 10.0).round() as u32 {
        2 => 0.200,
        3 => 0.234,
        4 => 0.315,
        5 => 0.465,
        _ => 0.700,
    };
    let nose = if index > 8.0 { 10.3933 / 6.0 } else { index / 6.0 };
    let r = 1.0 - m;
    let d2 = (0.294 - 2.0 * r * d1) / (r * r);
    let d3 = (-0.196 + r * d1) / r.powi(3);
    let a0 = 0.296904 * nose;
    let rho = 0.2 * r * r / (0.588 - 2.0 * d1 * r);
    let a1 = 0.3 / m - 15.0 / 8.0 * a0 / m.sqrt() - m / (10.0 * rho);
    let a2 = -0.3 / (m * m) + 5.0 / 4.0 * a0 / m.powf(1.5) + 1.0 / (5.0 * rho);
    let a3 = 0.1 / m.powi(3) - 0.375 * a0 / m.powf(2.5) - 1.0 / (10.0 * rho * m);
    Box::new(move |x| {
        let u = 1.0 - x;
        5.0 * if x < m { a0 * x.sqrt() + x * (a1 + x * (a2 + x * a3)) } else { 0.002 + u * (d1 + u * (d2 + u * d3)) }
    })
}

pub(crate) fn four(m: f64, p: f64) -> Box<dyn Fn(f64) -> [f64; 2]> {
    if m == 0.0 || p == 0.0 {
        return Box::new(|_| [0.0; 2]);
    }
    Box::new(move |x| {
        if x < p {
            [m / (p * p) * (2.0 * p * x - x * x), 2.0 * m / (p * p) * (p - x)]
        } else {
            let r = (1.0 - p) * (1.0 - p);
            [m / r * (1.0 - 2.0 * p + 2.0 * p * x - x * x), 2.0 * m / r * (p - x)]
        }
    })
}

#[allow(clippy::approx_constant)] // 0.3180 is r of the 241 line
fn five(line: &str) -> Option<Box<dyn Fn(f64) -> [f64; 2]>> {
    // position of the camber, r, k1: NASA TM-4741 p. 8
    let (p, r, k1): (f64, f64, f64) = match line {
        "210" => (0.05, 0.0580, 361.400),
        "220" => (0.10, 0.1260, 51.640),
        "230" => (0.15, 0.2025, 15.957),
        "240" => (0.20, 0.2900, 6.643),
        "250" => (0.25, 0.3910, 3.230),
        "221" => (0.10, 0.1300, 51.990),
        "231" => (0.15, 0.2170, 15.793),
        "241" => (0.20, 0.3180, 6.520),
        "251" => (0.25, 0.4410, 3.191),
        _ => return None,
    };
    let r3 = r.powi(3);
    let k = k1 / 6.0;
    if line.ends_with('0') {
        return Some(Box::new(move |x| {
            if x < r {
                [k * (x.powi(3) - 3.0 * r * x * x + r * r * (3.0 - r) * x), k * (3.0 * x * x - 6.0 * r * x + r * r * (3.0 - r))]
            } else {
                [k * r3 * (1.0 - x), -k * r3]
            }
        }));
    }
    let ratio = (3.0 * (r - p).powi(2) - r3) / (1.0 - r).powi(3);
    let slope = -ratio * (1.0 - r).powi(3) - r3;
    Some(Box::new(move |x| {
        let c = if x < r { 1.0 } else { ratio };
        [k * (c * (x - r).powi(3) + slope * x + r3), k * (3.0 * c * (x - r).powi(2) + slope)]
    }))
}
