use nalgebra::{DMatrix, Schur};

pub type C = nalgebra::Complex<f64>;

#[derive(Clone, Debug)]
pub struct Eigen {
    pub value: C,
    pub vector: Vec<C>,
}

/// Eigenvalues and vectors of a real matrix stored row by row, pairs next to each other with the positive imaginary part first.
pub fn eigen(a: &[f64], n: usize) -> Option<Vec<Eigen>> {
    assert_eq!(a.len(), n * n);
    if a.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let schur = Schur::try_new(DMatrix::from_row_slice(n, n, a), f64::EPSILON, 200 * n)?;
    let mut values: Vec<C> = schur.complex_eigenvalues().iter().copied().collect();
    values.sort_by(|x, y| {
        (x.re, x.im.abs(), -x.im).partial_cmp(&(y.re, y.im.abs(), -y.im)).unwrap()
    });
    Some(values.into_iter().enumerate().map(|(k, value)| Eigen { value, vector: vector(a, n, value, k) }).collect())
}

fn vector(a: &[f64], n: usize, value: C, seed: usize) -> Vec<C> {
    let size = a.iter().fold(0.0f64, |m, v| m.max(v.abs())).max(f64::MIN_POSITIVE);
    let shift = value + C::new(1.0, 1.0) * (size * 1e-13);
    let mut x: Vec<C> = (0..n).map(|i| C::new(if i == seed { 2.0 } else { 0.3 / (1 + i) as f64 }, 0.0)).collect();
    for _ in 0..3 {
        let mut m: Vec<C> = a.iter().map(|v| C::new(*v, 0.0)).collect();
        for i in 0..n {
            m[i * n + i] -= shift;
        }
        solve(&mut m, &mut x, n, size * 1e-17);
        let length = x.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt();
        x.iter_mut().for_each(|v| *v /= length);
    }
    x
}

fn solve(m: &mut [C], b: &mut [C], n: usize, tiny: f64) {
    for k in 0..n {
        let p = (k..n).max_by(|i, j| m[i * n + k].norm().total_cmp(&m[j * n + k].norm())).unwrap();
        for j in 0..n {
            m.swap(k * n + j, p * n + j);
        }
        b.swap(k, p);
        if m[k * n + k].norm() < tiny {
            m[k * n + k] = C::new(tiny, 0.0);
        }
        for i in k + 1..n {
            let f = m[i * n + k] / m[k * n + k];
            for j in k..n {
                let v = m[k * n + j];
                m[i * n + j] -= f * v;
            }
            let v = b[k];
            b[i] -= f * v;
        }
    }
    for i in (0..n).rev() {
        for j in i + 1..n {
            let v = b[j];
            b[i] -= m[i * n + j] * v;
        }
        b[i] /= m[i * n + i];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn residual(a: &[f64], n: usize, e: &Eigen) -> f64 {
        (0..n)
            .map(|i| ((0..n).map(|j| e.vector[j] * a[i * n + j]).sum::<C>() - e.value * e.vector[i]).norm())
            .fold(0.0, f64::max)
    }

    #[track_caller]
    fn check(a: &[f64], want: &[(f64, f64)], tol: f64) {
        let n = want.len();
        let got = eigen(a, n).unwrap();
        for (e, w) in got.iter().zip(want) {
            assert!((e.value - C::new(w.0, w.1)).norm() < tol, "{} wanted {w:?}", e.value);
            let size = a.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            assert!(residual(a, n, e) <= 1e-7 * size, "vector of {}: {}", e.value, residual(a, n, e));
        }
    }

    #[test]
    fn known_spectra() {
        check(&[2.0, 0.0, 0.0, 0.0, 3.0, 4.0, 0.0, 4.0, 9.0], &[(1.0, 0.0), (2.0, 0.0), (11.0, 0.0)], 1e-12);
        check(&[0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0], &[(-0.5, 0.75f64.sqrt()), (-0.5, -0.75f64.sqrt()), (1.0, 0.0)], 1e-12);
        let mut a = vec![0.0; 25];
        a[..5].copy_from_slice(&[15.0, -85.0, 225.0, -274.0, 120.0]);
        for i in 1..5 {
            a[i * 5 + i - 1] = 1.0;
        }
        check(&a, &[(1.0, 0.0), (2.0, 0.0), (3.0, 0.0), (4.0, 0.0), (5.0, 0.0)], 1e-9);
    }

    #[test]
    fn repeated_values() {
        check(&[2.0, 1.0, 0.0, 2.0], &[(2.0, 0.0), (2.0, 0.0)], 1e-7);
        check(&[2.0, 1.0, 0.0, 0.0, 2.0, 1.0, 0.0, 0.0, 2.0], &[(2.0, 0.0); 3], 1e-4);
        let same = eigen(&[3.0, 0.0, 0.0, 3.0], 2).unwrap();
        let (a, b) = (&same[0].vector, &same[1].vector);
        assert!((a[0] * b[1] - a[1] * b[0]).norm() > 0.1);
        check(&[0.0; 9], &[(0.0, 0.0); 3], 1e-12);
    }

    #[test]
    fn not_finite() {
        assert!(eigen(&[1.0, f64::NAN, 0.0, 1.0], 2).is_none());
    }

    // Etkin and Reid, Dynamics of Flight, 6.2 and 6.7: Boeing 747, Mach 0.8, 40 000 ft, units ft and s
    #[test]
    #[allow(clippy::approx_constant)]
    fn jumbo() {
        let long = [
            -0.006868, 0.01395, 0.0, -32.2, -0.09055, -0.3151, 773.98, 0.0, 0.0001187, -0.001026, -0.4285, 0.0, 0.0, 0.0, 1.0, 0.0,
        ];
        check(&long, &[(-0.3719, 0.8875), (-0.3719, -0.8875), (-0.003289, 0.06723), (-0.003289, -0.06723)], 2e-4);
        let lat = [
            -0.0558, 0.0, -774.0, 32.2, -0.003865, -0.4342, 0.4136, 0.0, 0.001086, -0.006112, -0.1458, 0.0, 0.0, 1.0, 0.0, 0.0,
        ];
        check(&lat, &[(-0.56248, 0.0), (-0.033011, 0.94655), (-0.033011, -0.94655), (-0.0072973, 0.0)], 2e-4);
    }
}
