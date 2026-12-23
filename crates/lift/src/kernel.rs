use crate::V3;
use crate::vector::*;
use std::f64::consts::PI;

const FOUR_PI: f64 = 4.0 * PI;

/// Velocity at `p` from a straight vortex of unit strength from `a` to `b`. `core` is a squared length that keeps it finite.
pub fn segment(p: V3, a: V3, b: V3, core: f64) -> V3 {
    let (r, s) = (sub(p, a), sub(p, b));
    let c = cross(r, s);
    let (nr, ns) = ((dot(r, r) + core).sqrt(), (dot(s, s) + core).sqrt());
    let d = nr * ns * (nr * ns + dot(r, s));
    if d <= 1e-14 * (nr * ns) * (nr * ns) {
        return [0.0; 3];
    }
    scale(c, (nr + ns) / (FOUR_PI * d))
}

pub fn leg(p: V3, a: V3, core: f64) -> V3 {
    let r = sub(p, a);
    let h = r[1] * r[1] + r[2] * r[2] + core;
    let n = (r[0] * r[0] + h).sqrt();
    let gap = if r[0] > 0.0 { h / (n + r[0]) } else { n - r[0] };
    if gap <= 1e-14 * n {
        return [0.0; 3];
    }
    let k = 1.0 / (FOUR_PI * n * gap);
    [0.0, -r[2] * k, r[1] * k]
}

/// Solid angle of a flat or slightly twisted quadrilateral seen from `p`, positive on the side its normal points to
/// (van Oosterom and Strackee, IEEE Trans. Biomed. Eng. 30 (1983) 125), and the integral of 1 / r over it.
pub fn quad(p: V3, corners: &[V3; 4], normal: V3) -> (f64, f64) {
    let r = corners.map(|c| sub(c, p));
    let n = r.map(norm);
    let angle = |a: usize, b: usize, c: usize| {
        let top = dot(r[a], cross(r[b], r[c]));
        let bottom = n[a] * n[b] * n[c] + dot(r[a], r[b]) * n[c] + dot(r[a], r[c]) * n[b] + dot(r[b], r[c]) * n[a];
        if top == 0.0 { 0.0 } else { -2.0 * top.atan2(bottom) }
    };
    let omega = angle(0, 1, 2) + angle(0, 2, 3);
    let mut sum = 0.0;
    for k in 0..4 {
        let j = (k + 1) % 4;
        let edge = sub(r[j], r[k]);
        let length = norm(edge);
        if length < 1e-14 {
            continue;
        }
        let away = dot(r[k], cross(edge, normal)) / length;
        let near = (n[k] + n[j] - length).max(1e-14 * length);
        sum += away * ((n[k] + n[j] + length) / near).ln();
    }
    let height = -0.25 * dot(add(add(r[0], r[1]), add(r[2], r[3])), normal);
    (omega, sum - height * omega)
}
