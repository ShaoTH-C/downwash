use lift::{Condition, Lattice, Panels, geometry};
use model::{Aircraft, BodySection, Project};

fn glider() -> Project {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../model/fixtures/glider.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn near(got: f64, want: f64, by: f64) {
    assert!((got - want).abs() < by, "{got} instead of {want}");
}

#[test]
fn spheroid() {
    let p = glider();
    let mut a = p.aircraft[0].clone();
    a.surfaces.truncate(1);
    a.surfaces[0].position[0] = 300.0;
    let body = &mut a.bodies[0];
    body.position = [0.0; 3];
    body.sections = (0..=60)
        .map(|i| {
            let x = -(std::f64::consts::PI * i as f64 / 60.0).cos();
            let d = 0.2 * (1.0 - x * x).max(0.0).sqrt();
            BodySection { x: 0.5 + 0.5 * x, z: 0.0, width: d, height: d, square: 2.0 }
        })
        .collect();
    let g = geometry(&a, &p.foils).unwrap();
    let panels = Panels::with(&g, 1.5);
    let (_, skin) = panels.solve(&Condition::new(panels.lattice(), 0.0, 10.0), None);
    let lowest = (0..skin.cp.len()).filter(|&i| skin.positions[3 * i] < 10.0).map(|i| skin.cp[i] as f64).fold(0.0, f64::min);
    // five to one: the air at the waist is faster by the coefficient of virtual mass, 0.0591
    near(lowest, 1.0 - 1.0591f64.powi(2), 0.004);
}

#[test]
fn thickness_adds_lift() {
    let p = glider();
    let a = Aircraft { bodies: vec![], ..p.aircraft[0].clone() };
    let g = geometry(&a, &p.foils).unwrap();
    let (panels, lattice) = (Panels::new(&g), Lattice::new(&g));
    let at = |alpha: f64, beta: f64| {
        let c = Condition { beta, ..Condition::new(&lattice, alpha, 10.0) };
        (panels.solve(&c, None).0.coefficients, lattice.solve(&c, None).coefficients)
    };
    let ((p0, l0), (p5, l5), (ps, ls)) = (at(0.0, 0.0), at(0.09, 0.0), at(0.09, 0.05));
    let slope = (p5.lift - p0.lift) / (l5.lift - l0.lift);
    assert!(slope > 1.03 && slope < 1.09, "{slope}");
    near(p5.induced / p5.lift.powi(2), l5.induced / l5.lift.powi(2), 0.001);
    near(p5.side, 0.0, 1e-9);
    near(ps.roll / ls.roll, 1.05, 0.15);
    near(ps.side / ls.side, 1.1, 0.2);
}

#[test]
fn mirrored_or_not() {
    let p = glider();
    let mut a = Aircraft { bodies: vec![], ..p.aircraft[0].clone() };
    let c = |l: &Lattice| Condition { beta: 0.1, controls: vec![0.1, -0.05, 0.1, 0.0][..l.controls().len()].to_vec(), ..Condition::new(l, 0.06, 10.0) };
    let half = Panels::new(&geometry(&a, &p.foils).unwrap());
    let one = half.solve(&c(half.lattice()), None).0;
    // something far away that is not symmetric
    let mut extra = a.surfaces[2].clone();
    extra.id = "extra".into();
    extra.controls.clear();
    extra.position = [900.0, 3.0, 0.0];
    a.surfaces.push(extra);
    let whole = Panels::new(&geometry(&a, &p.foils).unwrap());
    assert!(whole.size() > half.size());
    let c2 = c(whole.lattice());
    let two = whole.solve(&c2, None).0;
    near(two.coefficients.lift / one.coefficients.lift, 1.0, 2e-3);
    for (x, y) in one.strips.cl.iter().zip(&two.strips.cl) {
        near(*x as f64, *y as f64, 1e-3);
    }
}
