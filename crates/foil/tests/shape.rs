use foil::{Error, Layout, Shape, build, fit, naca::ordinates, read, write};
use std::hint::black_box;
use std::time::Instant;
use model::{Foil, FoilBase, FoilEdit};

fn naca(code: &str, edits: Vec<FoilEdit>) -> Shape {
    build(&Foil { id: "a".into(), name: code.into(), base: FoilBase::Naca { code: code.into() }, edits }, &[]).unwrap()
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} against {b}");
}

#[test]
fn a_2412_measures_what_its_name_says() {
    let m = naca("2412", vec![]).measures();
    println!("{m:?}");
    close(m.thickness[0], 0.12, 2e-4, "thickness");
    close(m.thickness[1], 0.30, 2e-3, "at");
    close(m.camber[0], 0.02, 2e-4, "camber");
    close(m.camber[1], 0.40, 5e-3, "at");
    close(m.nose_radius, 1.1019 * 0.0144, 5e-4, "nose radius");
    close(m.gap, 0.00252, 2e-5, "gap");
    close(m.area, 0.0822, 3e-4, "area");
}

#[test]
fn the_mean_line_comes_back() {
    for (code, slope0) in [("4412", 0.2), ("6409", 0.3)] {
        let (m, p) = if code == "4412" { (0.04, 0.4) } else { (0.06, 0.4) };
        let s = naca(code, vec![]);
        let mut worst = [0.0_f64; 2];
        for k in 1..100 {
            let x = k as f64 / 100.0;
            let r = if x < p { p * p } else { (1.0 - p) * (1.0_f64 - p) };
            let c = if x < p { m / r * (2.0 * p * x - x * x) } else { m / r * (1.0 - 2.0 * p + 2.0 * p * x - x * x) };
            worst[0] = worst[0].max((s.camber(x) - c).abs());
            worst[1] = worst[1].max((s.camber_slope(x) - 2.0 * m / r * (p - x)).abs());
        }
        println!("{code} camber {:.1e} slope {:.1e} at 0 {}", worst[0], worst[1], s.camber_slope(0.0));
        assert!(worst[0] < 3e-5 && worst[1] < 3e-3);
        close(s.camber_slope(0.0), slope0, 0.01, "slope at the nose");
    }
}

#[test]
fn thickness_and_camber_edits_land_on_the_other_section() {
    let thin = naca("2412", vec![FoilEdit::Thickness { max: 0.1, at: None }]);
    let flat = naca("4412", vec![FoilEdit::Camber { max: 0.02, at: None }]);
    let bent = naca("0012", vec![FoilEdit::Camber { max: 0.04, at: Some(0.4) }]);
    for (a, b, tol) in [(thin, "2410", 1e-4), (flat, "2412", 1e-4), (bent, "4412", 1e-9)] {
        let worst = a.points.iter().zip(naca(b, vec![]).points).map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1])).fold(0.0, f64::max);
        println!("{b} {worst:.1e}");
        assert!(worst < tol, "{b}: {worst}");
    }
    let m = naca("2412", vec![FoilEdit::Thickness { max: 0.09, at: Some(0.4) }, FoilEdit::Camber { max: 0.03, at: Some(0.5) }]).measures();
    close(m.thickness[0], 0.09, 1e-4, "thickness");
    close(m.thickness[1], 0.40, 3e-3, "thickness at");
    close(m.camber[0], 0.03, 1e-4, "camber");
    close(m.camber[1], 0.50, 3e-3, "camber at");
}

#[test]
fn upper_and_lower_follow_the_formula_between_the_points() {
    let s = naca("0012", vec![]);
    for x in [1e-4, 0.003, 0.0217, 0.3, 0.777, 0.9995] {
        let y = 0.6 * (0.2969 * f64::sqrt(x) - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1015 * x.powi(4));
        close(s.upper(x), y, 1e-5, "upper");
        close(s.lower(x), -y, 1e-5, "lower");
    }
    close(s.upper(1.0), 0.00126, 1e-9, "upper end");
    close(s.lower(1.0), -0.00126, 1e-9, "lower end");
    close(s.upper(0.0), 0.0, 1e-9, "nose");
}

fn text(p: &[[f64; 2]]) -> String {
    p.iter().map(|p| format!("{:.9} {:.9}\n", p[0], p[1])).collect()
}

fn matches(r: &foil::Read, s: &Shape, tol: f64) {
    assert_eq!(r.points.len(), s.points.len());
    for (a, b) in r.points.iter().zip(&s.points) {
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) < tol, "{a:?} {b:?}");
    }
}

#[test]
fn layouts_and_damage() {
    let s = naca("2412", vec![]);
    let p = &s.points;
    let mut upper = p[..=80].to_vec();
    upper.reverse();
    let lower = p[80..].to_vec();
    let mut back = p.clone();
    back.reverse();
    let none: &[&str] = &[];
    let percent: Vec<[f64; 2]> = p.iter().map(|p| [100.0 * p[0], 100.0 * p[1]]).collect();
    let cases = [
        ("selig", format!("NACA 2412\n{}", text(p)), none),
        ("no name", text(p), none),
        ("lednicer", format!("NACA 2412\n 81. 81.\n\n{}\n{}", text(&upper), text(&lower)), none),
        ("wrong counts", format!("NACA 2412\n 80. 80.\n\n{}\n{}", text(&upper), text(&lower)), none),
        ("two surfaces, no counts", format!("NACA 2412\nUpper surface\n{}Lower surface\n{}", text(&upper), text(&lower)), none),
        ("lower side first", format!("x\n{}\n{}", text(&lower), text(&upper)), &["reversed"]),
        ("reversed", format!("NACA 2412\n{}", text(&back)), &["reversed"]),
        ("percent", format!("NACA 2412\r\n{}", text(&percent).replace('\n', "\r\n")), &["scaled"]),
        ("commas and tabs", format!("\u{feff}NACA 2412\nby somebody\n\n{}", text(p).replace(' ', ",\t")), none),
        ("decimal comma", format!("NACA 2412\n{}", text(p).replace('.', ",")), none),
        ("exponents", p.iter().map(|p| format!("{:.9E}  {:.9E}  0.0\n", p[0], p[1])).collect(), none),
        ("table", format!("t\n{}", upper.iter().zip(&lower).map(|(u, l)| format!("{:.9} {:.9} {:.9} {:.9}\n", u[0], u[1], l[0], l[1])).collect::<String>()), none),
        ("starts at the nose", format!("n\n{}{}", text(&upper), text(&{ let mut l = lower.clone(); l.reverse(); l })), none),
        ("doubled", format!("d\n{}", text(p).lines().map(|l| format!("{l}\n{l}\n")).collect::<String>()), &["deduped"]),
        ("remark", format!("NACA 2412\n{}\nend of file\n", text(p)), none),
    ];
    for (what, text, notes) in cases {
        let r = read(&text).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        println!("{what}: {} {:?}", r.name, r.notes);
        assert_eq!(r.notes, notes, "{what}");
        matches(&r, &s, 2e-9);
    }
}

#[test]
fn a_tilted_section_is_put_on_its_chord() {
    let s = naca("0012", vec![]);
    let (sin, cos) = 0.1_f64.sin_cos();
    let p: Vec<[f64; 2]> = s.points.iter().map(|p| [3.0 + 250.0 * (cos * p[0] + sin * p[1]), 7.0 + 250.0 * (cos * p[1] - sin * p[0])]).collect();
    let r = read(&text(&p)).unwrap();
    assert_eq!(r.notes, ["scaled", "rotated"]);
    matches(&r, &s, 1e-6);
}

#[test]
fn errors_name_the_line() {
    let good = text(&naca("2412", vec![]).points);
    let bad = format!("NACA\n{}0.5 0.1x\n{}", good, good);
    assert_eq!(read(&bad), Err(Error::BadLine { line: 163, text: "0.5 0.1x".into() }));
    assert_eq!(read(""), Err(Error::Empty));
    assert_eq!(read("NACA 2412\n"), Err(Error::Empty));
    assert_eq!(read("a\n1 0\n0 0\n1 0\n"), Err(Error::TooFewPoints { count: 3 }));
    assert_eq!(read(&"0.5 0.5\n".repeat(30)), Err(Error::NotASection));
}

#[test]
fn a_built_section_keeps_its_points_and_its_key() {
    let points = naca("4412", vec![]).points;
    let s = build(&Foil { id: "p".into(), name: "p".into(), base: FoilBase::Points { points: points.clone(), file: None }, edits: vec![] }, &[]).unwrap();
    assert_eq!(s.points, points);
    assert_eq!(s.key(), naca("4412", vec![]).key());
    assert_ne!(s.key(), naca("4411", vec![]).key());
    assert_eq!(naca("0012", vec![]).key(), 929906420075719259);
}

#[test]
fn blends_resolve_and_loops_do_not() {
    let f = |id: &str, base| Foil { id: id.into(), name: id.into(), base, edits: vec![] };
    let all = [
        f("a", FoilBase::Naca { code: "0010".into() }),
        f("b", FoilBase::Naca { code: "0020".into() }),
        f("m", FoilBase::Blend { a: "a".into(), b: "b".into(), t: 0.5 }),
        f("x", FoilBase::Blend { a: "y".into(), b: "a".into(), t: 0.5 }),
        f("y", FoilBase::Blend { a: "x".into(), b: "a".into(), t: 0.5 }),
        f("z", FoilBase::Blend { a: "a".into(), b: "gone".into(), t: 0.5 }),
    ];
    close(build(&all[2], &all).unwrap().measures().thickness[0], 0.15, 5e-4, "blend");
    assert_eq!(build(&all[3], &all), Err(Error::Cycle { id: "x".into() }));
    assert_eq!(build(&all[5], &all), Err(Error::UnknownFoil { id: "gone".into() }));
}

fn crossings(p: &[[f64; 2]]) -> usize {
    let side = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut n = 0;
    for i in 0..p.len() - 1 {
        for j in i + 2..p.len() - 1 {
            let (a, b, c, d) = (p[i], p[i + 1], p[j], p[j + 1]);
            if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn flaps() {
    let area = |code| naca(code, vec![]).measures().area;
    for code in ["0009", "2412", "4415", "23012"] {
        for (x, y, deg) in [(0.75, 0.5, 20.0), (0.75, 0.0, -20.0), (0.7, 1.0, 20.0), (0.6, 0.5, 30.0), (0.8, 0.5, -30.0), (0.75, 1.0, -30.0)] {
            let s = naca(code, vec![FoilEdit::Flap { x, y, angle: deg }]);
            let d = s.camber_slope(x + 0.12) - naca(code, vec![]).camber_slope(x + 0.12);
            println!("{code} {x} {y} {deg}: area {:+.3} % slope {:.4} n {}", 100.0 * (s.measures().area / area(code) - 1.0), d, s.points.len());
            assert_eq!(crossings(&s.points), 0, "{code} {x} {y} {deg}");
            assert_eq!(crossings(&s.panels(200)), 0, "{code} {x} {y} {deg} panels");
            if deg == 20.0 && y == 0.5 {
                close(s.measures().area / area(code), 1.0, 0.005, "area");
                if code == "0009" {
                    close(d, -20.0_f64.to_radians().tan(), 0.0036, "slope");
                }
            }
            let s = naca(code, vec![FoilEdit::NoseFlap { x: 0.2, y, angle: deg }]);
            assert_eq!(crossings(&s.points), 0, "nose {code} {y} {deg}");
        }
    }
    let s = naca("0012", vec![FoilEdit::NoseFlap { x: 0.2, y: 0.5, angle: 20.0 }]);
    close(s.points.iter().map(|p| p[1]).fold(0.0, f64::min), -0.085, 0.002, "nose");
}

#[test]
fn a_flap_adds_camber() {
    let m = |code, edits| naca(code, edits).measures();
    let flap = |angle| vec![FoilEdit::Flap { x: 0.75, y: 0.5, angle }];
    // two straight lines that meet at the hinge
    let bent = m("0012", flap(10.0));
    let (a, b) = (0.75, 0.25);
    let (s, c) = 10.0_f64.to_radians().sin_cos();
    close(bent.camber[0], a * b * s / (a * a + b * b + 2.0 * a * b * c), 1.5e-3, "camber");
    close(bent.camber[1], 0.75, 0.02, "place");
    close(bent.thickness[0], 0.12, 1e-3, "thickness");
    let (plain, down, up) = (m("2412", vec![]).camber, m("2412", flap(10.8)).camber, m("2412", flap(-10.8)).camber);
    println!("{plain:?} {down:?} {up:?}");
    assert!(down[0] > plain[0] + 0.02 && down[1] < 0.8 && up[0] < plain[0]);
    assert_eq!(m("0009", vec![]).camber, [0.0; 2]);
    let nose = m("0012", vec![FoilEdit::NoseFlap { x: 0.2, y: 0.5, angle: 15.0 }]);
    println!("{nose:?}");
    assert!(nose.camber[0] > 0.02 && nose.camber[1] < 0.35);
}

#[test]
fn panels_are_smooth_and_dense_where_it_bends() {
    for code in ["0012", "4412", "0006"] {
        let p = naca(code, vec![]).panels(160);
        assert_eq!(p.len(), 160);
        let h: Vec<f64> = p.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).collect();
        let worst = h.windows(2).map(|w| (w[1] / w[0]).max(w[0] / w[1])).fold(0.0, f64::max);
        println!("{code} edge {:.5} nose {:.5} largest {:.5} ratio {:.3}", h[0], h[79], h.iter().cloned().fold(0.0, f64::max), worst);
        assert!(worst < 1.35);
    }
}

#[test]
fn control_points_hold_a_section() {
    for code in ["0012", "2412", "4415", "6409", "23012", "0006", "0024"] {
        let s = Shape::new(ordinates(code, 400).unwrap());
        for n in [8, 10, 12, 16] {
            let f = fit(&s, n);
            let base = FoilBase::Spline { upper: f.upper.clone(), lower: f.lower };
            let b = build(&Foil { id: "s".into(), name: "s".into(), base, edits: vec![] }, &[]).unwrap();
            println!("{code} {n}: {:.1e} radius {:.5} against {:.5}", b.distance(&s), b.measures().nose_radius, s.measures().nose_radius);
            assert!(b.distance(&s) < if n == 8 { 4e-4 } else { 2e-4 });
            close(b.measures().nose_radius / s.measures().nose_radius, 1.0, 0.25, "radius");
            assert_eq!(f.upper[0][0], f.upper[1][0]);
        }
    }
}

#[test]
fn smoothing_takes_the_noise_and_leaves_the_section() {
    let clean = naca("2412", vec![]);
    let mut seed = 1_u32;
    let rough = clean.points.iter().map(|p| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        [p[0], p[1] + 4e-4 * (seed as f64 / u32::MAX as f64 - 0.5)]
    });
    let base = FoilBase::Points { points: rough.collect(), file: None };
    let f = |amount| build(&Foil { id: "r".into(), name: "r".into(), base: base.clone(), edits: vec![FoilEdit::Smooth { amount }] }, &[]).unwrap();
    let bumps = |s: &Shape| {
        let slope: Vec<f64> = (4..=18).map(|k| k as f64 * 0.05).map(|x| (s.upper(x + 0.01) - s.upper(x - 0.01)) / 0.02).collect();
        slope.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f64::max)
    };
    for amount in [0.0, 0.3, 1.0] {
        let s = f(amount);
        println!("{amount}: off {:.1e} bumps {:.1e} clean {:.1e} radius {:.4}", s.distance(&clean), bumps(&s), bumps(&clean), s.measures().nose_radius);
    }
    assert!(bumps(&f(1.0)) < 0.25 * bumps(&f(0.0)));
    assert!(f(1.0).distance(&clean) < 3e-4);
}

#[test]
fn nose_radius_and_trailing_gap() {
    let was = naca("0012", vec![]).measures();
    for factor in [0.5, 2.0] {
        let m = naca("0012", vec![FoilEdit::NoseRadius { factor, blend: 0.1 }]).measures();
        println!("{factor} {}", m.nose_radius / was.nose_radius);
        close(m.nose_radius / was.nose_radius, factor, 0.08 * factor, "radius");
    }
    for (code, gap) in [("0012", 0.0), ("4412", 0.01)] {
        let s = naca(code, vec![FoilEdit::TrailingGap { gap, blend: 0.5 }]);
        close(s.measures().gap, gap, 1e-9, "gap");
        close(s.upper(0.4), naca(code, vec![]).upper(0.4), 1e-9, "ahead of the blend");
        close(naca(code, vec![FoilEdit::TrailingGap { gap: 0.0, blend: 0.5 }, FoilEdit::TrailingGap { gap, blend: 0.5 }]).measures().gap, gap, 1e-6, "opened again");
    }
}

#[test]
fn four_digits_with_a_nose_and_a_maximum() {
    for (code, nose, at) in [("0012-64", 1.0, 0.4), ("0012-63", 1.0, 0.3), ("0010-35", 0.25, 0.5)] {
        let m = naca(code, vec![]).measures();
        println!("{code} {m:?}");
        let t = m.thickness[0];
        close(m.thickness[1], at, 6e-3, "position");
        close(m.nose_radius, 1.1019 * t * t * nose, 6e-4, "nose radius");
        close(m.gap, 0.02 * t, 1e-5, "gap");
    }
}

#[test]
fn written_files_read_back() {
    let s = naca("4412", vec![]);
    for layout in [Layout::Selig, Layout::Lednicer] {
        let r = read(&write("NACA 4412", &s.points, layout)).unwrap();
        assert_eq!((r.name.as_str(), r.notes.len()), ("NACA 4412", 0));
        matches(&r, &s, 1e-6);
    }
}

#[test]
fn quick_enough_for_every_mouse_move() {
    let points = Shape::new(ordinates("2412", 100).unwrap()).points;
    let edits = vec![FoilEdit::Thickness { max: 0.1, at: None }, FoilEdit::Camber { max: 0.03, at: Some(0.45) }];
    let f = Foil { id: "a".into(), name: "a".into(), base: FoilBase::Points { points, file: None }, edits };
    let shot = || {
        let t = Instant::now();
        let s = build(&f, &[]).unwrap();
        black_box((s.measures(), s.key(), s.mean_line()));
        t.elapsed()
    };
    let best = (0..50).map(|_| shot()).min().unwrap();
    let plain = Shape::new(ordinates("2412", 100).unwrap());
    let part = |f: &dyn Fn(&Shape)| (0..50).map(|_| { let s = Shape::new(plain.points.clone()); let t = Instant::now(); f(&s); t.elapsed() }).min().unwrap();
    println!("199 points, two edits: {best:?}, outline {:?}, with mean line {:?}, panels {:?}", part(&|s| { black_box(s.upper(0.5)); }), part(&|s| { black_box(s.camber(0.5)); }), part(&|s| { black_box(s.panels(200)); }));
    assert!(best.as_millis() < 5);
}

/// Reference from `bench/foil_naca.py`.
#[test]
fn ordinates_agree_with_wakelab() {
    let text = include_str!("../../../bench/foil_naca.json");
    let all: std::collections::BTreeMap<String, Vec<[f64; 2]>> = serde_json::from_str(text).unwrap();
    assert_eq!(all.len(), 10);
    let mut worst = 0.0f64;
    for (code, points) in &all {
        let ours = ordinates(code, points.len() / 2 + 1).unwrap();
        assert_eq!(ours.len(), points.len());
        for (a, b) in ours.iter().zip(points) {
            worst = worst.max((a[0] - b[0]).abs()).max((a[1] - b[1]).abs());
        }
    }
    println!("worst {worst:.1e}");
    assert!(worst < 1e-12);
}
