//! cargo run --release -p lift --example lift

use lift::{Case, Condition, Geometry, Lattice, Panels, geometry};
use model::{Air, Aircraft, Foil, FoilBase, Mesh, Project, Station, Surface, SurfaceRole};
use std::f64::consts::PI;
use std::time::Instant;

fn wing(stations: &[[f64; 3]], mesh: [u32; 2]) -> Geometry {
    let foils = [Foil { id: "flat".into(), name: "NACA 0009".into(), base: FoilBase::Naca { code: "0009".into() }, edits: vec![] }];
    let stations = stations.iter().map(|&[y, chord, offset]| Station { y, chord, offset, dihedral: 0.0, twist: 0.0, foil: "flat".into() });
    let surface = Surface {
        id: "wing".into(),
        name: "Wing".into(),
        role: SurfaceRole::Wing,
        position: [0.0; 3],
        incidence: 0.0,
        mirrored: true,
        stations: stations.collect(),
        controls: vec![],
        mesh: Some(Mesh { chordwise: mesh[0], spanwise: mesh[1] }),
        mass: 0.0,
    };
    geometry(&Aircraft { surfaces: vec![surface], ..Default::default() }, &foils).unwrap()
}

fn line(name: &str, got: f64, want: f64) {
    println!("{name:<44} {got:>10.5} {want:>10.5} {:>8.2} %", 100.0 * (got / want - 1.0));
}

struct Slope {
    lift: f64,
    pitch: f64,
}

fn slope(l: &Lattice, about: [f64; 3]) -> Slope {
    let h = 1e-3;
    let at = |alpha: f64| l.solve(&Condition { about, ..Condition::new(l, alpha, 10.0) }, None).coefficients;
    let (a, b) = (at(-h), at(h));
    Slope { lift: (b.lift - a.lift) / (2.0 * h), pitch: (b.pitch - a.pitch) / (2.0 * h) }
}

fn wings() {
    let warren = [[0.0, 1.5, 0.0], [2f64.sqrt(), 0.5, 2f64.sqrt() * 53.54f64.to_radians().tan()]];
    for mesh in [[6, 16], [12, 40]] {
        let g = wing(&warren, mesh);
        let s = slope(&Lattice::new(&g), [0.0; 3]);
        line(&format!("Warren 12, {mesh:?}, lift slope"), s.lift, 2.743);
        line("  moment slope about the apex", s.pitch * g.reference.mac, -3.10);
    }
    let l = Lattice::with(&wing(&[[0.0, 0.2, 0.0], [0.5, 0.2, 0.5]], [1, 4]), 1.0, true);
    line("Bertin and Smith, 4 x 1, lift slope", slope(&l, [0.0; 3]).lift, 3.443);

    let n = 60;
    // root chord for an aspect ratio of 8 at a span of 2, quarter chord line straight
    let c0 = 2.0 * 4.0 / (PI * 8.0);
    let ellipse: Vec<[f64; 3]> = (0..=n)
        .map(|i| {
            let y = (0.5 * PI * i as f64 / n as f64).sin();
            let c = c0 * (1.0 - y * y).max(0.0).sqrt().max(0.01);
            [y, c, 0.25 * (c0 - c)]
        })
        .collect();
    let g = wing(&ellipse, [8, 60]);
    let l = Lattice::new(&g);
    let aspect = g.reference.span.powi(2) / g.reference.area;
    line("elliptic planform, lift slope", slope(&l, [0.0; 3]).lift, 2.0 * PI * aspect / (aspect + 2.0));
    let c = l.solve(&Condition::new(&l, 0.1, 10.0), None).coefficients;
    line("  span efficiency, far wake", c.e, 1.0);
    line("  span efficiency, bound vortices", c.lift * c.lift / (PI * aspect * c.near), 1.0);
}

/// Forces and derivatives named like AVL names them: stability axes, rates over 2 V, controls per degree.
fn table(l: &Lattice, alpha: f64) -> Vec<(&'static str, f64)> {
    let base = Condition::new(l, alpha, 10.0);
    let r = l.reference();
    let (sa, ca) = alpha.sin_cos();
    let run = |c: &Condition| {
        let s = l.solve(c, None);
        let k = s.coefficients;
        let side = s.loads.force[1] / (0.5 * c.air.density * c.speed * c.speed * r.area);
        [k.lift, side, k.roll * ca + k.yaw * sa, k.pitch, k.yaw * ca - k.roll * sa]
    };
    let slope = |h: f64, unit: f64, change: &dyn Fn(&mut Condition, f64)| {
        let at = |h: f64| {
            let mut c = base.clone();
            change(&mut c, h);
            run(&c)
        };
        let (a, b) = (at(-h), at(h));
        [0, 1, 2, 3, 4].map(|i| (b[i] - a[i]) / (2.0 * h) * unit)
    };
    let k = l.solve(&base, None).coefficients;
    let a = slope(1e-3, 1.0, &|c, h| c.alpha += h);
    let b = slope(1e-3, 1.0, &|c, h| c.beta += h);
    let (span, chord) = (2.0 * base.speed / r.span, 2.0 * base.speed / r.mac);
    // stability axes: roll about the wind, x and z against the axes of the geometry
    let p = slope(1e-3, span, &|c, h| c.omega = [-h * ca, 0.0, -h * sa]);
    let q = slope(1e-3, chord, &|c, h| c.omega = [0.0, h, 0.0]);
    let y = slope(1e-3, span, &|c, h| c.omega = [h * sa, 0.0, -h * ca]);
    let d = [0, 1, 2].map(|i| slope(1e-3, PI / 180.0, &|c, h| c.controls[i] += h));
    // and gives the moments of the controls in body axes
    let body = |d: [f64; 5]| [d[2] * ca - d[4] * sa, d[4] * ca + d[2] * sa];
    vec![
        ("CLtot", k.lift),
        ("CDff", k.induced),
        ("CDind", k.near),
        ("Cmtot", k.pitch),
        ("e", k.e),
        ("CLa", a[0]),
        ("Cma", a[3]),
        ("CYb", b[1]),
        ("Clb", b[2]),
        ("Cnb", b[4]),
        ("CYp", p[1]),
        ("Clp", p[2]),
        ("Cnp", p[4]),
        ("CLq", q[0]),
        ("Cmq", q[3]),
        ("CYr", y[1]),
        ("Clr", y[2]),
        ("Cnr", y[4]),
        // AVL turns aileron and rudder the other way
        ("Cld01", -body(d[0])[0]),
        ("Cnd01", -body(d[0])[1]),
        ("CLd02", d[1][0]),
        ("Cmd02", d[1][3]),
        ("CYd03", -d[2][1]),
        ("Cnd03", -body(d[2])[1]),
    ]
}

fn glider() -> Project {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../model/fixtures/glider.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn against_avl(lattices: [Lattice; 2], case: &str, avl_case: &str) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bench/lift_avl.json");
    let avl: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for alpha in ["0", "5"] {
        println!("\n{case} at {alpha} deg: {} panels, {} panels, AVL 3.40", lattices[0].size(), lattices[1].size());
        let at = alpha.parse::<f64>().unwrap().to_radians();
        let [coarse, fine] = [0, 1].map(|i| table(&lattices[i], at));
        for ((name, a), (_, b)) in coarse.into_iter().zip(fine) {
            let want = avl[avl_case][alpha][name].as_f64().unwrap();
            println!("{name:<8} {a:>11.6} {b:>11.6} {want:>11.6} {:>8.2} % {:>8.2} %", 100.0 * (a / want - 1.0), 100.0 * (b / want - 1.0));
        }
    }
}

/// Reynolds number 3e5, section polars of the network.
fn stall(name: &str, a: &Aircraft, foils: &[Foil]) {
    let case = Case::new(a, foils).unwrap();
    let set = case.polars(9.0);
    let air = Air::default();
    let v = 3e5 * air.viscosity / 0.2;
    println!("\n{name}\nalpha      CL     CDi     CDv      Cm stalled");
    let (mut last, mut step, mut open) = (0.0, 0.0f64, 0);
    for i in 0..=56 {
        let alpha = 0.5 * i as f64;
        let s = case.lattice.solve(&case.condition(alpha.to_radians(), 0.0, v, air), Some(&set));
        let k = s.coefficients;
        if i % 4 == 0 {
            println!("{alpha:5.1} {:7.3} {:7.4} {:7.4} {:7.4} {:7.2}", k.lift, k.induced, k.viscous, k.pitch, s.loads.stalled);
        }
        if i > 0 && k.lift < last {
            step = step.max(last - k.lift);
        }
        last = k.lift;
        open += !s.settled as usize;
    }
    println!("largest loss of CL in half a degree {step:.3}, {open} of 57 not settled");
    let c = case.condition(0.08, 0.0, v, air);
    time("condition with polars", 200, || std::hint::black_box(case.lattice.loads(&c, Some(&set))).stalled = 0.0);
    let c = case.condition(0.33, 0.0, v, air);
    time("condition with polars, stalled", 200, || std::hint::black_box(case.lattice.loads(&c, Some(&set))).stalled = 0.0);
}

/// A wing of aspect ratio 200 against the section solver, then the glider with both methods.
fn panels(plain: &Aircraft, p: &Project) {
    let mut long = plain.clone();
    long.surfaces[0].stations[1].y = 20.0;
    long.surfaces[0].mesh = Some(Mesh { chordwise: 8, spanwise: 10 });
    let q = Panels::new(&geometry(&long, &p.foils).unwrap());
    let shape = foil::build(&p.foils[0], &p.foils).unwrap();
    println!("\npanel method");
    for alpha in [0.0f64, 4.0, 8.0] {
        let (s, _) = q.solve(&Condition::new(q.lattice(), alpha.to_radians(), 10.0), None);
        let m = s.strips.cl.len() / 2;
        let at = alpha + s.strips.alpha_i[m].to_degrees() as f64;
        line(&format!("section lift at {at:.2} deg"), s.strips.cl[m] as f64, viscous::inviscid(&shape, at).unwrap().cl);
    }
    let a = &p.aircraft[0];
    let bare = Aircraft { bodies: vec![], ..a.clone() };
    for (name, a) in [("glider without fuselage", &bare), ("glider", a)] {
        let case = Case::new(a, &p.foils).unwrap();
        let set = case.polars(9.0);
        let start = Instant::now();
        let q = Panels::new(&case.geometry);
        let mut c = Condition { beta: 0.05, ..case.condition(0.07, 0.0, 12.0, Air::default()) };
        q.solve(&c, None);
        println!("{name}: {} panels, built in {:.0} ms", q.size(), start.elapsed().as_secs_f64() * 1e3);
        time("condition with polars", 20, || drop(q.solve(&c, Some(&set))));
        for alpha in [0.0, 0.07, 0.14] {
            c.alpha = alpha;
            for (method, s) in [("panels", q.solve(&c, None).0), ("lattice", case.lattice.solve(&c, None)), ("panels, polars", q.solve(&c, Some(&set)).0), ("lattice, polars", case.lattice.solve(&c, Some(&set)))] {
                let k = s.coefficients;
                println!("{alpha:5.2} {method:16} CL {:7.4} CDi {:7.5} Cm {:7.4} CY {:7.4} Cl {:7.4} Cn {:7.4}", k.lift, k.induced, k.pitch, k.side, k.roll, k.yaw);
            }
        }
    }
}

fn time(name: &str, n: usize, mut f: impl FnMut()) {
    let best = (0..5)
        .map(|_| {
            let t = Instant::now();
            (0..n).for_each(|_| f());
            t.elapsed().as_secs_f64() / n as f64
        })
        .fold(f64::MAX, f64::min);
    println!("{name:<44} {:>10.3} ms", 1e3 * best);
}

fn main() {
    let short = std::env::args().any(|a| a == "avl");
    let p = glider();
    let g = geometry(&p.aircraft[0], &p.foils).unwrap();
    let bare = geometry(&Aircraft { bodies: vec![], ..p.aircraft[0].clone() }, &p.foils).unwrap();
    wings();
    let both = |g: &Geometry| [1.0, 2.0].map(|fine| Lattice::with(g, fine, false));
    against_avl(both(&bare), "glider", "glider");
    let level = bare.flattened();
    against_avl([1.0, 2.0].map(|fine| Lattice::tilted(&level, &bare, fine)), "glider, vortices as in AVL", "glider");
    let mut flat = p.aircraft[0].clone();
    flat.bodies.clear();
    for s in &mut flat.surfaces {
        s.incidence = 0.0;
        for q in &mut s.stations {
            (q.twist, q.foil) = (0.0, "tail".into());
        }
    }
    against_avl(both(&geometry(&flat, &p.foils).unwrap()), "flat", "flat");
    if short {
        return;
    }
    println!();
    time("geometry", 50, || drop(geometry(&p.aircraft[0], &p.foils)));
    for level in 0..3 {
        let n: usize = g.parts(level).iter().map(|p| p.indices.len() / 3).sum();
        time(&format!("parts({level}), {n} triangles"), 10, || drop(g.parts(level)));
    }
    let l = Lattice::new(&g);
    time(&format!("lattice, {} panels", l.size()), 5, || drop(Lattice::new(&g)));
    let c = Condition { beta: 0.05, ..Condition::new(&l, 0.05, 12.0) };
    time("condition", 200, || std::hint::black_box(l.loads(&c, None)).stalled = 0.0);
    stall("glider", &p.aircraft[0], &p.foils);
    let mut plain = Aircraft { bodies: vec![], ..p.aircraft[0].clone() };
    plain.surfaces.truncate(1);
    let w = &mut plain.surfaces[0];
    w.incidence = 0.0;
    w.controls.clear();
    w.stations.truncate(2);
    for s in &mut w.stations {
        (s.chord, s.offset, s.dihedral) = (0.2, 0.0, 0.0);
    }
    stall("rectangular, aspect ratio 6, NACA 2412", &plain, &p.foils);
    panels(&plain, &p);
}
