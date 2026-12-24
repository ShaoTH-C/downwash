use lift::vector::{norm, sub};
use lift::{Coefficients, Condition, Lattice, geometry};
use model::{Aircraft, Mesh, Project};

fn glider() -> Project {
    serde_json::from_str(include_str!("../../model/fixtures/glider.json")).unwrap()
}

fn lattice(a: &Aircraft, p: &Project) -> Lattice {
    Lattice::new(&geometry(a, &p.foils).unwrap())
}

fn solve(l: &Lattice, c: &Condition) -> Coefficients {
    l.solve(c, None).coefficients
}

#[test]
fn warren_12() {
    let p = glider();
    let mut a = p.aircraft[0].clone();
    a.surfaces.truncate(1);
    let w = &mut a.surfaces[0];
    w.incidence = 0.0;
    w.controls.clear();
    w.stations.truncate(2);
    w.mesh = Some(Mesh { chordwise: 6, spanwise: 16 });
    let half = 2f64.sqrt();
    for (s, (y, chord, offset)) in w.stations.iter_mut().zip([(0.0, 1.5, 0.0), (half, 0.5, half * 53.54f64.to_radians().tan())]) {
        (s.y, s.chord, s.offset, s.dihedral, s.foil) = (y, chord, offset, 0.0, "tail".into());
    }
    let l = lattice(&a, &p);
    let c = solve(&l, &Condition { about: [0.0; 3], ..Condition::new(&l, 1e-3, 10.0) });
    assert!((c.lift / 1e-3 / 2.743 - 1.0).abs() < 0.01, "{c:?}");
    assert!((c.pitch * l.reference().mac / 1e-3 / -3.10 - 1.0).abs() < 0.01, "{c:?}");
}

#[test]
fn split_into_halves_is_exact() {
    let p = glider();
    let a = lattice(&p.aircraft[0], &p);
    let mut moved = p.aircraft[0].clone();
    // off the centre line by nothing that counts, but enough to solve everything at once
    moved.surfaces[2].position[1] = 1e-8;
    let b = lattice(&moved, &p);
    let c = Condition { beta: 0.1, omega: [0.3, 0.5, -0.4], controls: vec![0.1, -0.05, 0.2], ..Condition::new(&a, 0.08, 12.0) };
    let wind = |r: [f64; 3]| [0.1 * r[1], r[0], 0.5 * r[1] + r[0]];
    let (x, y) = (a.loads_in(&c, &wind, None), b.loads_in(&c, &wind, None));
    assert!(norm(sub(x.force, y.force)) < 1e-5 * norm(x.force), "{x:?} {y:?}");
    assert!(norm(sub(x.moment, y.moment)) < 1e-5 * norm(x.moment), "{x:?} {y:?}");
    let (s, t) = (a.solve_in(&c, &wind, None), b.solve_in(&c, &wind, None));
    assert_eq!(s.dcp.len(), a.size());
    assert_eq!(s.corners.len(), 12 * a.size());
    for (s, t) in [(&s.dcp, &t.dcp), (&s.corners, &t.corners), (&s.strips.cl, &t.strips.cl), (&s.strips.y, &t.strips.y), (&s.strips.alpha_i, &t.strips.alpha_i)] {
        assert!(s.iter().zip(t).all(|(a, b)| (a - b).abs() < 1e-4), "{s:?}\n{t:?}");
    }
}

#[test]
fn signs() {
    let p = glider();
    let l = lattice(&p.aircraft[0], &p);
    let base = Condition::new(&l, 0.05, 12.0);
    let zero = solve(&l, &base);
    assert!(zero.lift > 0.0 && zero.induced > 0.0 && zero.side.abs() < 1e-9 && zero.roll.abs() < 1e-9 && zero.yaw.abs() < 1e-9);
    let with = |i: usize| {
        let mut c = base.clone();
        c.controls[i] = 0.1;
        solve(&l, &c)
    };
    let roles: Vec<&str> = l.controls().iter().map(|c| c.id.as_str()).collect();
    assert_eq!(roles, ["aileron", "elevator", "rudder"]);
    assert!(with(0).roll > 0.01);
    assert!(with(1).pitch < zero.pitch - 0.05 && with(1).lift > zero.lift);
    assert!(with(2).yaw < -0.002 && with(2).side > 0.005);
    // wind from the right pushes to the left, lifts the right wing and turns the nose into the wind
    let slip = solve(&l, &Condition { beta: 0.1, ..base.clone() });
    assert!(slip.side < 0.0 && slip.roll < 0.0 && slip.yaw > 0.0, "{slip:?}");
    // right wing down, nose up, nose right
    let turn = |omega| solve(&l, &Condition { omega, ..base.clone() });
    assert!(turn([-0.5, 0.0, 0.0]).roll < 0.0);
    assert!(turn([0.0, 0.5, 0.0]).pitch < zero.pitch);
    assert!(turn([0.0, 0.0, -0.5]).yaw < 0.0);
    let up = l.loads_in(&base, &|_| [0.0, 0.0, 1.0], None);
    assert!(up.force[2] > l.loads(&base, None).force[2]);
}

#[test]
fn force_scales_with_dynamic_pressure() {
    let p = glider();
    let l = lattice(&p.aircraft[0], &p);
    let a = solve(&l, &Condition::new(&l, 0.05, 10.0));
    let b = solve(&l, &Condition::new(&l, 0.05, 25.0));
    assert!((a.lift - b.lift).abs() < 1e-12 && (a.pitch - b.pitch).abs() < 1e-12);
}

#[test]
fn slender_body_moment() {
    let p = glider();
    let mut a = p.aircraft[0].clone();
    let body = &mut a.bodies[0];
    // so far ahead that the wing does not reach it
    body.position = [-500.0, 1.0, 0.0];
    body.sections = (0..=40)
        .map(|i| {
            let x = -(std::f64::consts::PI * i as f64 / 40.0).cos();
            let d = 0.08 * (1.0 - x * x).max(0.0).sqrt();
            model::BodySection { x: 0.5 + 0.5 * x, z: 0.0, width: d, height: d, square: 2.0 }
        })
        .collect();
    let with = lattice(&a, &p);
    let volume = geometry(&a, &p.foils).unwrap().solids().pop().unwrap().volume;
    a.bodies.clear();
    let without = lattice(&a, &p);
    let c = Condition { beta: 0.01, ..Condition::new(&with, 0.01, 10.0) };
    let turn = sub(with.loads(&c, None).moment, without.loads(&c, None).moment);
    let munk = c.air.density * 100.0 * volume * 0.01;
    assert!((turn[1] / munk - 1.0).abs() < 0.03, "{turn:?} {munk}");
    assert!((turn[2] / munk - 1.0).abs() < 0.03, "{turn:?} {munk}");
}

#[test]
fn stalls_without_a_jump() {
    let p = glider();
    let case = lift::Case::new(&p.aircraft[0], &p.foils).unwrap();
    let set = case.polars(9.0);
    let at = |degrees: f64| case.lattice.solve(&case.condition(degrees.to_radians(), 0.0, 20.0, model::Air::default()), Some(&set));
    let mut last = at(10.0);
    let mut top = 0.0f64;
    for i in 1..=60 {
        let next = at(10.0 + 0.2 * i as f64);
        assert!(next.settled);
        assert!((next.coefficients.lift - last.coefficients.lift).abs() < 0.05, "at {}", 10.0 + 0.2 * i as f64);
        top = top.max(next.coefficients.lift);
        last = next;
    }
    assert!(last.coefficients.lift < 0.9 * top);
    assert_eq!(at(5.0).loads.stalled, 0.0);
    assert!(at(17.0).loads.stalled > 0.3);
}

#[test]
fn level_and_trimmed() {
    let p = glider();
    let case = lift::Case::new(&p.aircraft[0], &p.foils).unwrap();
    let set = case.polars(9.0);
    let air = model::Air::default();
    let q = case.point(model::PolarMode::Trim, 0.07, 0.0, 12.0, air, Some(&set));
    assert_eq!(q.note, None);
    let k = q.solution.coefficients;
    let lift = k.lift * 0.5 * air.density * q.condition.speed.powi(2) * case.lattice.reference().area;
    assert!((lift / (case.mass * 9.80665) - 1.0).abs() < 1e-3, "{lift}");
    assert!(k.pitch.abs() < 1e-4, "{k:?}");
    let sunk = case.point(model::PolarMode::Level, -0.2, 0.0, 12.0, air, Some(&set));
    assert_eq!(sunk.note, Some(lift::Note::NoLift));
    let needs = case.needs(model::PolarMode::Level, model::Range { from: -3.0, to: 14.0, step: 0.5 }, 0.0, 12.0, air, 9.0);
    assert!(needs.iter().any(|n| n.foil == "root") && needs.len() < 40, "{needs:?}");
}

/// AVL 3.40 at 5 deg, bench/lift_avl.json, all in stability axes; its own Cntot differenced for the aileron.
#[test]
fn dihedral_effect_and_adverse_yaw_of_avl() {
    let p = glider();
    let g = geometry(&Aircraft { bodies: vec![], ..p.aircraft[0].clone() }, &p.foils).unwrap();
    let l = Lattice::tilted(&g.flattened(), &g, 1.0);
    let alpha = 5f64.to_radians();
    let (s, c) = alpha.sin_cos();
    let at = |beta: f64, aileron: f64| {
        let k = solve(&l, &Condition { beta, controls: vec![aileron, 0.0, 0.0], ..Condition::new(&l, alpha, 10.0) });
        [k.roll * c + k.yaw * s, k.yaw * c - k.roll * s]
    };
    let roll = at(0.01, 0.0)[0] / 0.01;
    assert!((roll / -0.0947 - 1.0).abs() < 0.01, "{roll}");
    let yaw = at(0.0, 0.01)[1] / 0.01 * 1f64.to_radians();
    let avl = 0.000107 * c - 0.005235 * s;
    assert!((yaw / avl - 1.0).abs() < 0.05, "{yaw} {avl}");
}
