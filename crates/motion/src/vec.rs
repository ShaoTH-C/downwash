use lift::V3;

pub type M3 = [V3; 3];

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, f: f64) -> V3 {
    a.map(|v| v * f)
}

pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub fn times(m: &M3, v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

pub fn inverse(m: &M3) -> M3 {
    let c = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
    let d = 1.0 / dot(m[0], c[0]);
    std::array::from_fn(|i| std::array::from_fn(|j| c[j][i] * d))
}

pub fn stability(alpha: f64) -> M3 {
    let (s, c) = alpha.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

pub fn transpose(m: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| m[j][i]))
}

pub fn product(a: &M3, b: &M3) -> M3 {
    let b = transpose(b);
    std::array::from_fn(|i| std::array::from_fn(|j| dot(a[i], b[j])))
}

/// w x y z
pub type Quat = [f64; 4];

pub fn turn(q: Quat, v: V3) -> V3 {
    let u = [q[1], q[2], q[3]];
    let t = scale(cross(u, v), 2.0);
    add(add(v, scale(t, q[0])), cross(u, t))
}

pub fn turn_back(q: Quat, v: V3) -> V3 {
    turn([q[0], -q[1], -q[2], -q[3]], v)
}

pub fn spin(q: Quat, w: V3) -> Quat {
    let u = [q[1], q[2], q[3]];
    let v = add(scale(w, q[0]), cross(u, w));
    [-0.5 * dot(u, w), 0.5 * v[0], 0.5 * v[1], 0.5 * v[2]]
}
