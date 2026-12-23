use lift::{Geometry, Part, PartKind, V3, geometry};
use model::{Aircraft, Body, BodySection, Project};
use std::collections::HashMap;

fn glider() -> Project {
    serde_json::from_str(include_str!("../../model/fixtures/glider.json")).unwrap()
}

fn place(p: &Project) -> Geometry {
    geometry(&p.aircraft[0], &p.foils).unwrap()
}

fn volume(p: &Part) -> f64 {
    let at = |i: u32| -> V3 { std::array::from_fn(|k| p.positions[3 * i as usize + k] as f64) };
    p.indices.chunks(3).map(|f| lift::vector::dot(at(f[0]), lift::vector::cross(at(f[1]), at(f[2]))) / 6.0).sum()
}

/// Every edge is walked once in each direction, points that coincide count as one.
fn closed(p: &Part) {
    let mut ids = HashMap::new();
    let id: Vec<usize> = p
        .positions
        .chunks(3)
        .map(|c| {
            let n = ids.len();
            *ids.entry([0, 1, 2].map(|k| (c[k] + 0.0).to_bits())).or_insert(n)
        })
        .collect();
    let mut edges: HashMap<(usize, usize), i32> = HashMap::new();
    for f in p.indices.chunks(3) {
        for k in 0..3 {
            let (a, b) = (id[f[k] as usize], id[f[(k + 1) % 3] as usize]);
            assert_ne!(a, b, "{}: collapsed edge", p.id);
            *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
        }
    }
    let open = edges.values().filter(|&&v| v != 0).count();
    assert_eq!(open, 0, "{}: {open} of {} edges are open", p.id, edges.len());
    assert!(volume(p) > 0.0, "{} is inside out", p.id);
}

fn all_closed(g: &Geometry) {
    for level in 0..3 {
        for p in g.parts(level) {
            closed(&p);
        }
    }
}

#[test]
fn glider_parts_are_closed() {
    let g = place(&glider());
    all_closed(&g);
    let parts = g.parts(1);
    let ids: Vec<&str> = parts.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["wing", "aileron.left", "aileron.right", "tail", "elevator.left", "elevator.right", "fin", "rudder", "fuselage"]);
}

#[test]
fn cutting_keeps_the_volume() {
    let mut p = glider();
    let with = place(&p);
    for s in &mut p.aircraft[0].surfaces {
        s.controls.clear();
    }
    let without = place(&p);
    let sum = |g: &Geometry| g.parts(0).iter().filter(|p| p.kind != PartKind::Body).map(volume).sum::<f64>();
    assert!((sum(&with) / sum(&without) - 1.0).abs() < 5e-3, "{} {}", sum(&with), sum(&without));
}

#[test]
fn odd_layouts_stay_closed() {
    let mut p = glider();
    let wing = &mut p.aircraft[0].surfaces[0];
    let aileron = wing.controls[0].clone();
    // elevons over a flap boundary, up to the tip, on a V of 40 degrees with a winglet
    wing.controls = vec![
        model::Control { id: "flap".into(), role: model::ControlRole::Flap, from: 0.0, to: 0.5, hinge: 0.7, ..aileron.clone() },
        model::Control { id: "e".into(), role: model::ControlRole::Elevator, from: 0.5, to: 1.0, ..aileron.clone() },
        model::Control { id: "a".into(), from: 0.5, to: 1.0, ..aileron.clone() },
    ];
    wing.stations[0].dihedral = 40.0;
    all_closed(&place(&p));
    let wing = &mut p.aircraft[0].surfaces[0];
    wing.stations[1].dihedral = 85.0;
    wing.stations.push(model::Station { y: 1.0, chord: 0.05, ..wing.stations[2].clone() });
    wing.stations.push(model::Station { y: 1.1, chord: 0.0, ..wing.stations[2].clone() });
    wing.position[1] = 0.1;
    let g = place(&p);
    all_closed(&g);
    let e = g.parts(0).into_iter().find(|p| p.id == "e+a.left").unwrap();
    assert_eq!(e.moves, [("e".to_string(), 1.0), ("a".to_string(), 1.0)]);
}

#[test]
fn reference_of_a_tapered_wing() {
    let mut p = glider();
    p.aircraft[0].surfaces[0].stations.remove(1);
    let r = place(&p).reference;
    let c = 2f64.to_radians().cos();
    assert!((r.span - 2.0 * c).abs() < 1e-12);
    assert!((r.area - 0.31 * c).abs() < 1e-12);
    let taper: f64 = 0.55;
    let mac = 2.0 / 3.0 * 0.2 * (1.0 + taper + taper * taper) / (1.0 + taper);
    assert!((r.mac - mac).abs() < 1e-12);
    assert_eq!(r.at[1], 0.0);
}

fn solid_of(body: Body) -> lift::Solid {
    let p = glider();
    let a = Aircraft { bodies: vec![body], ..p.aircraft[0].clone() };
    geometry(&a, &p.foils).unwrap().solids().pop().unwrap()
}

fn near(got: f64, want: f64, scale: f64) {
    assert!((got - want).abs() < 1e-3 * scale, "{got} {want}");
}

#[test]
fn ellipsoid() {
    let (a, b, c): (f64, f64, f64) = (0.5, 0.1, 0.2);
    let n = 80;
    let sections = (0..=n)
        .map(|i| {
            let x = -(std::f64::consts::PI * i as f64 / n as f64).cos();
            let r = (1.0 - x * x).max(0.0).sqrt();
            BodySection { x: a * (1.0 + x), z: 0.0, width: 2.0 * b * r, height: 2.0 * c * r, square: 2.0 }
        })
        .collect();
    let s = solid_of(Body { id: "e".into(), name: String::new(), position: [1.0, 2.0, 3.0], sections, mass: 0.0 });
    // the ring of 48 corners has 0.29 % less area than its ellipse
    let ring = 48.0 / std::f64::consts::TAU * (std::f64::consts::TAU / 48.0).sin();
    let v = 4.0 / 3.0 * std::f64::consts::PI * a * b * c;
    near(s.volume, v * ring, v);
    for (k, want) in [1.0 + a, 2.0, 3.0].into_iter().enumerate() {
        near(s.centre[k], want, a);
    }
    for (k, h) in [a, b, c].into_iter().enumerate() {
        assert!((s.inertia[k] / (h * h / 5.0) - 1.0).abs() < 4e-3, "{k} {}", s.inertia[k]);
    }
}

#[test]
fn slab() {
    let mut p = glider();
    let a = &mut p.aircraft[0];
    a.surfaces.truncate(1);
    a.bodies.clear();
    let w = &mut a.surfaces[0];
    w.incidence = 0.0;
    w.stations.truncate(2);
    for s in &mut w.stations {
        (s.chord, s.offset, s.dihedral, s.foil) = (0.2, 0.0, 0.0, "tail".into());
    }
    let s = &place(&p).solids()[0];
    // an extruded section: length squared over twelve, whatever the outline
    near(s.inertia[1], 1.2 * 1.2 / 12.0, 0.12);
    near(s.centre[1], 0.0, 1.0);
    near(s.volume, 0.2 * 0.2 * 0.09 * 0.683 * 1.2, 0.02);
}
