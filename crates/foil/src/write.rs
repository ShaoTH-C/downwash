use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Selig,
    Lednicer,
}

pub fn write(name: &str, points: &[[f64; 2]], layout: Layout) -> String {
    let mut out = format!("{}\n", name.trim());
    let mut rows = |p: &mut dyn Iterator<Item = &[f64; 2]>| {
        for p in p {
            // six digits is what readers of fixed columns expect
            writeln!(out, " {:9.6}  {:9.6}", p[0], p[1]).unwrap();
        }
    };
    match layout {
        Layout::Selig => rows(&mut points.iter()),
        Layout::Lednicer => {
            let nose = (0..points.len()).min_by(|&a, &b| points[a][0].total_cmp(&points[b][0])).unwrap_or(0);
            rows(&mut [[(nose + 1) as f64, (points.len() - nose) as f64]].iter());
            rows(&mut points[..=nose].iter().rev());
            rows(&mut points[nose..].iter());
        }
    }
    out
}
