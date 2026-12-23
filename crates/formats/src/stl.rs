use lift::Part;

/// Binary, in millimetres as printers and CAD programs expect.
pub fn write(parts: &[Part]) -> Vec<u8> {
    let count: usize = parts.iter().map(|p| p.indices.len() / 3).sum();
    let mut out = Vec::with_capacity(84 + 50 * count);
    out.extend([0; 80]);
    out.extend((count as u32).to_le_bytes());
    for p in parts {
        for f in p.indices.as_chunks::<3>().0 {
            let v = f.map(|i| std::array::from_fn::<f32, 3, _>(|k| 1000.0 * p.positions[3 * i as usize + k]));
            let (a, b): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| v[1][k] - v[0][k]), std::array::from_fn(|k| v[2][k] - v[0][k]));
            let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(f32::MIN_POSITIVE);
            for x in n.map(|c| c / l).into_iter().chain(v.into_iter().flatten()) {
                out.extend(x.to_le_bytes());
            }
            out.extend([0; 2]);
        }
    }
    out
}
