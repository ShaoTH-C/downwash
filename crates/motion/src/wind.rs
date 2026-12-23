use crate::vec::*;
use lift::V3;
use model::{Direction, Wind};
use std::f64::consts::{PI, TAU};

/// Moving air: gusts stand in space, turbulence is laid out along the path that the aircraft has flown.
pub struct Weather {
    gusts: Vec<(Direction, f64, f64, f64)>,
    turbulence: Vec<Turbulence>,
}

impl Weather {
    pub fn new(wind: &[Wind], span: f64) -> Weather {
        let mut w = Weather { gusts: vec![], turbulence: vec![] };
        for entry in wind {
            match *entry {
                Wind::Gust { direction, size, length, at } => w.gusts.push((direction, size, length.max(1e-3), at)),
                Wind::Turbulence { size, scale, seed } => w.turbulence.push(Turbulence::new(size, scale, span, seed)),
            }
        }
        w
    }

    pub fn still(&self) -> bool {
        self.gusts.is_empty() && self.turbulence.is_empty()
    }

    pub fn reach(&mut self, path: f64) {
        self.turbulence.iter_mut().for_each(|t| t.reach(path));
    }

    /// Velocity of the air in earth axes (north east down) `ahead` metres along the first heading.
    pub fn gust(&self, ahead: f64) -> V3 {
        let mut v = [0.0; 3];
        for &(direction, size, length, at) in &self.gusts {
            let x = (ahead - at) / length;
            if (0.0..=1.0).contains(&x) {
                let now = size / 2.0 * (1.0 - (TAU * x).cos());
                match direction {
                    Direction::Up => v[2] -= now,
                    Direction::Side => v[1] -= now,
                    Direction::Head => v[0] -= now,
                }
            }
        }
        v
    }

    /// Body axes, `side` metres to the right of the centre line.
    pub fn rough(&self, path: f64, side: f64) -> V3 {
        self.turbulence.iter().fold([0.0; 3], |v, t| add(v, t.at(path, side)))
    }
}

const BEFORE: f64 = 20.0;

/// Dryden spectra, MIL-F-8785C 3.7.1.2 and 3.7.5 for the rolling part.
pub struct Turbulence {
    size: f64,
    scale: f64,
    step: f64,
    roll: [f64; 2],
    state: [f64; 6],
    random: Random,
    rows: Vec<[f64; 4]>,
}

impl Turbulence {
    pub fn new(size: f64, scale: f64, span: f64, seed: u32) -> Turbulence {
        let scale = scale.max(0.1);
        // S(k) = size^2 / scale * 0.8 (pi scale / 4 b)^(1/3) / (1 + (4 b k / pi)^2)
        let reach = 4.0 * span / PI;
        let peak = size * size / scale * 0.8 * (PI * scale / (4.0 * span)).cbrt();
        let mut t = Turbulence {
            size,
            scale,
            step: (scale / 40.0).min(span / 8.0),
            roll: [reach, (peak * PI / (2.0 * reach)).sqrt()],
            state: [0.0; 6],
            random: Random(seed as u64 ^ 0x9e37_79b9_7f4a_7c15),
            rows: vec![],
        };
        let n: [f64; 6] = std::array::from_fn(|_| t.random.normal());
        t.state = [n[0], n[1], 0.5 * (n[1] + n[2]), n[3], 0.5 * (n[3] + n[4]), n[5]];
        t
    }

    fn reach(&mut self, path: f64) {
        let need = ((path.max(0.0) + 2.0 * BEFORE) / self.step) as usize + 2;
        let d = self.step / self.scale;
        let a = (-d).exp();
        let r = (-self.step / self.roll[0]).exp();
        let xx = 1.0 - a * a;
        let xy = 0.5 - a * a * (0.5 + d);
        let yy = 0.5 - a * a * (0.5 + d + d * d);
        let l = [xx.sqrt(), xy / xx.sqrt()];
        let rest = (yy - l[1] * l[1]).max(0.0).sqrt();
        while self.rows.len() < need {
            let s = &mut self.state;
            let cross = |x: f64, y: f64| (3f64.sqrt() * x + (1.0 - 3f64.sqrt()) * y) / 2f64.sqrt();
            self.rows.push([self.size * s[0], self.size * cross(s[1], s[2]), self.size * cross(s[3], s[4]), self.roll[1] * s[5]]);
            let n: [f64; 6] = std::array::from_fn(|_| self.random.normal());
            s[0] = a * s[0] + xx.sqrt() * n[0];
            for (k, n) in [(1, [n[1], n[2]]), (3, [n[3], n[4]])] {
                let (x, y) = (s[k], s[k + 1]);
                s[k] = a * x + l[0] * n[0];
                s[k + 1] = a * (y + d * x) + l[1] * n[0] + rest * n[1];
            }
            s[5] = r * s[5] + (1.0 - r * r).sqrt() * n[5];
        }
    }

    fn at(&self, path: f64, side: f64) -> V3 {
        let x = ((path + BEFORE) / self.step).clamp(0.0, (self.rows.len() - 2) as f64);
        let i = x as usize;
        let f = x - i as f64;
        let v: [f64; 4] = std::array::from_fn(|k| self.rows[i][k] * (1.0 - f) + self.rows[i + 1][k] * f);
        let grow = (path / (0.2 * self.scale)).clamp(0.0, 1.0);
        scale([v[0], v[1], v[2] + v[3] * side], grow)
    }
}

struct Random(u64);

impl Random {
    // splitmix64
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        (-2.0 * (1.0 - self.next()).ln()).sqrt() * (TAU * self.next()).cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dryden() {
        let (size, scale, span) = (1.5, 20.0, 2.0);
        let mut t = Turbulence::new(size, scale, span, 7);
        t.reach(400_000.0);
        let n = t.rows.len() as f64;
        for k in 0..3 {
            let rms = (t.rows.iter().map(|r| r[k] * r[k]).sum::<f64>() / n).sqrt();
            assert!((rms / size - 1.0).abs() < 0.03, "{k}: {rms}");
        }
        let lag = (scale / t.step).round() as usize;
        let corr = |k: usize| t.rows.iter().zip(&t.rows[lag..]).map(|(a, b)| a[k] * b[k]).sum::<f64>() / n / size / size;
        let e = (-1f64).exp();
        assert!((corr(0) - e).abs() < 0.03, "{}", corr(0));
        assert!((corr(2) - e / 2.0).abs() < 0.03, "{}", corr(2));
    }

    #[test]
    fn same_seed_same_weather() {
        let w = [Wind::Turbulence { size: 1.0, scale: 50.0, seed: 3 }];
        let (mut a, mut b) = (Weather::new(&w, 2.0), Weather::new(&w, 2.0));
        a.reach(10.0);
        a.reach(100.0);
        b.reach(100.0);
        assert_eq!(a.rough(77.7, 0.4), b.rough(77.7, 0.4));
        assert_ne!(a.rough(77.7, 0.4), a.rough(77.0, 0.4));
    }

    #[test]
    fn gust_stands_in_space() {
        let w = Weather::new(&[Wind::Gust { direction: Direction::Up, size: 2.0, length: 10.0, at: 60.0 }], 2.0);
        assert_eq!(w.gust(59.0), [0.0; 3]);
        assert!((w.gust(65.0)[2] + 2.0).abs() < 1e-12);
        assert!((w.gust(62.5)[2] + 1.0).abs() < 1e-12);
    }
}
