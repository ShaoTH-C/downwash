use crate::outline::Outline;

const SAMPLES: usize = 600;

pub fn panels(o: &Outline, n: usize) -> Vec<[f64; 2]> {
    assert!(n >= 10);
    let end = o.curve.end();
    let h = end / SAMPLES as f64;
    let at = |k: usize| k as f64 * h;
    let mean = end / (n - 1) as f64;

    // wanted nodes per length, relative to even spacing: by curvature, and more at both ends
    let mut want: Vec<f64> = (0..=SAMPLES)
        .map(|k| {
            let s = at(k);
            let bend = o.curve.curvature(s).abs().min(400.0);
            let edge = s.min(end - s) / end;
            0.45 + 0.6 * (bend.sqrt() * 0.75) + 3.0 * (-edge / 0.025).exp()
        })
        .collect();
    let reach = 1.5 * mean.max(0.006);
    let r = (reach / h).powi(2);
    let mut up = vec![0.0; SAMPLES + 1];
    for k in 0..=SAMPLES {
        let ends = k == 0 || k == SAMPLES;
        let mid = 1.0 + if ends { r } else { 2.0 * r };
        let (prev, back) = if k == 0 { (0.0, 0.0) } else { (up[k - 1], want[k - 1]) };
        let lo = if k == 0 { 0.0 } else { -r };
        let w = mid - lo * prev;
        up[k] = if k == SAMPLES { 0.0 } else { -r / w };
        want[k] = (want[k] - lo * back) / w;
    }
    for k in (0..SAMPLES).rev() {
        want[k] -= up[k] * want[k + 1];
    }

    let mut sum = vec![0.0; SAMPLES + 1];
    for k in 1..=SAMPLES {
        sum[k] = sum[k - 1] + 0.5 * (want[k - 1] + want[k]);
    }
    let mut s: Vec<f64> = (0..n)
        .map(|i| {
            let v = sum[SAMPLES] * i as f64 / (n - 1) as f64;
            let k = sum.partition_point(|&q| q <= v).clamp(1, SAMPLES);
            at(k - 1) + h * (v - sum[k - 1]) / (sum[k] - sum[k - 1])
        })
        .collect();
    s[n - 1] = end;
    for &c in &o.corners {
        let k = (1..n - 1).min_by(|&a, &b| (s[a] - c).abs().total_cmp(&(s[b] - c).abs())).unwrap();
        s[k] = c;
    }
    s.iter().map(|&s| o.curve.point(s)).collect()
}
