const BLOCK: usize = 4;

/// Sums in four lanes, the compiler keeps to the order of a plain sum and then does one number at a time.
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    let (a4, a_rest) = a.as_chunks::<4>();
    let (b4, b_rest) = b[..a.len()].as_chunks::<4>();
    let mut lanes = [0.0; 4];
    for (x, y) in a4.iter().zip(b4) {
        for k in 0..4 {
            lanes[k] += x[k] * y[k];
        }
    }
    lanes.iter().sum::<f64>() + a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum::<f64>()
}

pub struct Lu {
    n: usize,
    a: Vec<f64>,
    order: Vec<usize>,
}

impl Lu {
    /// Four columns at a time, about twice as fast as one by one at the 230 unknowns of a section.
    pub fn new(mut a: Vec<f64>, n: usize) -> Option<Lu> {
        assert_eq!(a.len(), n * n);
        let least = 1e-15 * a.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let mut order: Vec<usize> = (0..n).collect();
        let mut k = 0;
        while k < n {
            let end = (k + BLOCK).min(n);
            for c in k..end {
                let p = (c..n).max_by(|&i, &j| a[i * n + c].abs().total_cmp(&a[j * n + c].abs()))?;
                let pivot = a[p * n + c];
                if pivot.abs() <= least || !pivot.is_finite() {
                    return None;
                }
                if p != c {
                    let (top, bottom) = a.split_at_mut(p * n);
                    top[c * n..(c + 1) * n].swap_with_slice(&mut bottom[..n]);
                    order.swap(p, c);
                }
                for i in c + 1..n {
                    let f = a[i * n + c] / pivot;
                    a[i * n + c] = f;
                    for j in c + 1..end {
                        a[i * n + j] -= f * a[c * n + j];
                    }
                }
            }
            for i in k + 1..end {
                let (top, bottom) = a.split_at_mut(i * n);
                for c in k..i {
                    let f = bottom[c];
                    bottom[end..n].iter_mut().zip(&top[c * n + end..(c + 1) * n]).for_each(|(x, y)| *x -= f * y);
                }
            }
            let (top, bottom) = a.split_at_mut(end * n);
            if end - k == BLOCK {
                let rows: [&[f64]; BLOCK] = std::array::from_fn(|r| &top[(k + r) * n + end..(k + r + 1) * n]);
                for row in bottom.chunks_exact_mut(n) {
                    let (left, right) = row.split_at_mut(end);
                    take(right, std::array::from_fn(|r| left[k + r]), rows);
                }
            }
            k = end;
        }
        Some(Lu { n, a, order })
    }

    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.n;
        let mut x: Vec<f64> = self.order.iter().map(|&i| b[i]).collect();
        for i in 1..n {
            x[i] -= dot(&self.a[i * n..i * n + i], &x[..i]);
        }
        for i in (0..n).rev() {
            x[i] = (x[i] - dot(&self.a[i * n + i + 1..(i + 1) * n], &x[i + 1..])) / self.a[i * n + i];
        }
        x
    }

    pub fn solve_columns(&self, b: &[f64], m: usize) -> Vec<f64> {
        let n = self.n;
        let mut x: Vec<f64> = self.order.iter().flat_map(|&i| &b[i * m..(i + 1) * m]).copied().collect();
        for i in 1..n {
            let (above, row) = x.split_at_mut(i * m);
            clear(&mut row[..m], &self.a[i * n..i * n + i], above);
        }
        for i in (0..n).rev() {
            let (above, below) = x.split_at_mut((i + 1) * m);
            let row = &mut above[i * m..];
            clear(row, &self.a[i * n + i + 1..(i + 1) * n], below);
            let d = 1.0 / self.a[i * n + i];
            row.iter_mut().for_each(|v| *v *= d);
        }
        x
    }
}

fn take(to: &mut [f64], f: [f64; BLOCK], [r0, r1, r2, r3]: [&[f64]; BLOCK]) {
    for ((((x, a), b), c), d) in to.iter_mut().zip(r0).zip(r1).zip(r2).zip(r3) {
        *x -= f[0] * a + f[1] * b + f[2] * c + f[3] * d;
    }
}

fn clear(row: &mut [f64], f: &[f64], others: &[f64]) {
    let m = row.len();
    let (blocks, rest) = f.as_chunks::<BLOCK>();
    for (f, rows) in blocks.iter().zip(others.chunks_exact(BLOCK * m)) {
        take(row, *f, std::array::from_fn(|r| &rows[r * m..(r + 1) * m]));
    }
    for (f, other) in rest.iter().zip(others[blocks.len() * BLOCK * m..].chunks_exact(m)) {
        row.iter_mut().zip(other).for_each(|(x, y)| *x -= f * y);
    }
}

#[cfg(test)]
mod tests {
    use super::Lu;

    #[test]
    fn solves_every_size_around_a_block() {
        for n in 1..14 {
            let at = |i: usize, j: usize| ((1 + i * 37 + j * 91 + i * j * 13) as f64).sin();
            let lu = Lu::new((0..n * n).map(|k| at(k / n, k % n)).collect(), n).unwrap();
            let x = |i: usize, c: usize| 1.0 + (i + 2 * c) as f64;
            let b: Vec<f64> = (0..3 * n).map(|k| (0..n).map(|j| at(k / 3, j) * x(j, k % 3)).sum()).collect();
            let many = lu.solve_columns(&b, 3);
            assert!((0..3 * n).all(|k| (many[k] - x(k / 3, k % 3)).abs() < 1e-8), "{n}: {many:?}");
            let first: Vec<f64> = b.iter().step_by(3).copied().collect();
            assert!(lu.solve(&first).iter().enumerate().all(|(i, v)| (v - x(i, 0)).abs() < 1e-8));
        }
        assert!(Lu::new(vec![1.0, 2.0, 2.0, 4.0], 2).is_none());
    }
}
