/// Sum of products, eight lanes wide so that the compiler vectorises it.
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mut lanes = [0.0; 8];
    let ((x, xr), (y, yr)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let rest: f64 = xr.iter().zip(yr).map(|(p, q)| p * q).sum();
    for (p, q) in x.iter().zip(y) {
        for k in 0..8 {
            lanes[k] += p[k] * q[k];
        }
    }
    rest + lanes.iter().sum::<f64>()
}

const BLOCK: usize = 48;
const WIDTH: usize = 384;

fn reduce(row: &mut [f64], above: &[f64], from: usize, to: usize, range: std::ops::Range<usize>, n: usize) {
    let (factors, rest) = row.split_at_mut(range.start);
    let out = &mut rest[..range.len()];
    let line = |k: usize| &above[k * n + range.start..k * n + range.end];
    let mut k = from;
    while k + 4 <= to {
        let [f0, f1, f2, f3] = [factors[k], factors[k + 1], factors[k + 2], factors[k + 3]];
        let (a, b, c, d) = (line(k), line(k + 1), line(k + 2), line(k + 3));
        for ((((x, a), b), c), d) in out.iter_mut().zip(a).zip(b).zip(c).zip(d) {
            *x -= f0 * a + f1 * b + f2 * c + f3 * d;
        }
        k += 4;
    }
    for (f, k) in factors[k..to].iter().zip(k..) {
        out.iter_mut().zip(line(k)).for_each(|(x, y)| *x -= f * y);
    }
}

/// LU with partial pivoting of a dense matrix stored row by row.
pub struct Lu {
    n: usize,
    a: Vec<f64>,
    piv: Vec<usize>,
}

impl Lu {
    pub fn new(mut a: Vec<f64>, n: usize) -> Option<Lu> {
        assert_eq!(a.len(), n * n);
        let scale = a.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let mut piv = vec![0; n];
        for from in (0..n).step_by(BLOCK) {
            let to = (from + BLOCK).min(n);
            for k in from..to {
                let mut p = k;
                for i in k + 1..n {
                    if a[i * n + k].abs() > a[p * n + k].abs() {
                        p = i;
                    }
                }
                if a[p * n + k].abs() <= 1e-14 * scale {
                    return None;
                }
                piv[k] = p;
                if p != k {
                    let (top, bottom) = a.split_at_mut(p * n);
                    top[k * n..(k + 1) * n].swap_with_slice(&mut bottom[..n]);
                }
                let d = 1.0 / a[k * n + k];
                let (top, bottom) = a.split_at_mut((k + 1) * n);
                let pivot = &top[k * n + k + 1..k * n + to];
                for row in bottom.chunks_exact_mut(n) {
                    row[k] *= d;
                    let f = row[k];
                    row[k + 1..to].iter_mut().zip(pivot).for_each(|(x, y)| *x -= f * y);
                }
            }
            // the rest of the pivot rows, then everything below them, in pieces that stay in the cache
            let (top, bottom) = a.split_at_mut(to * n);
            for start in (to..n).step_by(WIDTH) {
                let end = (start + WIDTH).min(n);
                for i in from + 1..to {
                    let (above, row) = top.split_at_mut(i * n);
                    reduce(&mut row[..n], above, from, i, start..end, n);
                }
                for row in bottom.chunks_exact_mut(n) {
                    reduce(row, top, from, to, start..end, n);
                }
            }
        }
        Some(Lu { n, a, piv })
    }

    pub fn n(&self) -> usize {
        self.n
    }

    pub fn solve(&self, b: &mut [f64]) {
        let n = self.n;
        assert_eq!(b.len(), n);
        for (k, &p) in self.piv.iter().enumerate() {
            b.swap(k, p);
        }
        for i in 1..n {
            let row = &self.a[i * n..i * n + i];
            b[i] -= dot(row, &b[..i]);
        }
        for i in (0..n).rev() {
            let row = &self.a[i * n + i + 1..(i + 1) * n];
            b[i] = (b[i] - dot(row, &b[i + 1..])) / self.a[i * n + i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix(n: usize) -> Vec<f64> {
        let mut seed = 12345u64;
        (0..n * n)
            .map(|_| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                ((seed >> 11) as f64 / (1u64 << 53) as f64) - 0.5
            })
            .collect()
    }

    #[test]
    fn solves_what_it_factored() {
        for n in [1, 2, 7, 60] {
            let a = matrix(n);
            let x: Vec<f64> = (0..n).map(|i| (i as f64 * 0.7).sin() + 2.0).collect();
            let mut b: Vec<f64> = (0..n).map(|i| (0..n).map(|j| a[i * n + j] * x[j]).sum()).collect();
            Lu::new(a, n).unwrap().solve(&mut b);
            for (got, want) in b.iter().zip(&x) {
                assert!((got - want).abs() < 1e-9, "{n}: {got} {want}");
            }
        }
    }

    #[test]
    fn needs_the_pivot() {
        let mut b = vec![2.0, 3.0];
        Lu::new(vec![0.0, 1.0, 1.0, 0.0], 2).unwrap().solve(&mut b);
        assert_eq!(b, [3.0, 2.0]);
    }

    #[test]
    fn refuses_a_singular_matrix() {
        assert!(Lu::new(vec![1.0, 2.0, 2.0, 4.0], 2).is_none());
    }
}
