pub fn rk4<const N: usize>(t: f64, y: &[f64; N], h: f64, mut f: impl FnMut(f64, &[f64; N]) -> [f64; N]) -> [f64; N] {
    let ahead = |k: &[f64; N], h: f64| -> [f64; N] { std::array::from_fn(|i| y[i] + h * k[i]) };
    let a = f(t, y);
    let b = f(t + h / 2.0, &ahead(&a, h / 2.0));
    let c = f(t + h / 2.0, &ahead(&b, h / 2.0));
    let d = f(t + h, &ahead(&c, h));
    std::array::from_fn(|i| y[i] + h / 6.0 * (a[i] + 2.0 * (b[i] + c[i]) + d[i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fourth_order() {
        let error = |n: usize| {
            let h = 2.0 / n as f64;
            let mut y = [1.0, 0.0];
            for i in 0..n {
                y = rk4(i as f64 * h, &y, h, |_, y| [-y[1], y[0]]);
            }
            (y[0] - 2.0f64.cos()).hypot(y[1] - 2.0f64.sin())
        };
        let order = (error(20) / error(40)).log2();
        assert!((order - 4.0).abs() < 0.1, "{order}");
    }
}
