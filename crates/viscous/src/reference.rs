//! Stage by stage against mfoil, on the same nodes. The files come from data/mfoil_reference.py.

use std::collections::HashMap;

use foil::Shape;
use serde::Deserialize;


use crate::{Op, Point};
use crate::closures::{Gas, Regime, Station, friction, growth_rate, shear_at_transition};
use crate::coupled::{Aim, Flow, Pace, Problem, pressure_forces};
use crate::dual::Dual;
use crate::panels::{Body, Vec2};
use crate::solver::{Solver, Sweep};
use crate::station::{State, Wide, interval};

#[derive(Deserialize)]
struct Closure {
    mach: f64,
    turb: bool,
    wake: bool,
    u: State,
    f: HashMap<String, [f64; 5]>,
    u2: State,
    r: [f64; 3],
    r_u: [[f64; 8]; 3],
    r_x: [[f64; 2]; 3],
}

#[derive(Deserialize)]
struct Inviscid {
    gamma: Vec<[f64; 2]>,
    cl: f64,
    cm: f64,
}

#[derive(Deserialize)]
struct Trail {
    x: Vec<Vec2>,
    t: Vec<Vec2>,
    s: Vec<f64>,
    ue: Vec<[f64; 2]>,
    gap: Vec<f64>,
}

#[derive(Deserialize)]
struct Start {
    u: Vec<State>,
    turb: Vec<u8>,
}

#[derive(Deserialize)]
struct Moved {
    u: Vec<State>,
    istag: [usize; 2],
    xi: Vec<f64>,
}

#[derive(Deserialize)]
struct Residual {
    r: Vec<[f64; 3]>,
    slope: Vec<[f64; 3]>,
}

#[derive(Deserialize)]
struct Next {
    istag: [usize; 2],
}

#[derive(Deserialize)]
struct End {
    converged: bool,
    cl: f64,
    cd: f64,
    cm: f64,
    cdf: f64,
    xtr: [f64; 2],
}

#[derive(Deserialize)]
struct Stage {
    naca: String,
    alpha: f64,
    reynolds: f64,
    mach: f64,
    nodes: Vec<Vec2>,
    s: Vec<f64>,
    inviscid: Inviscid,
    wake: Trail,
    ue_sigma: Option<Vec<Vec<f64>>>,
    start: Start,
    moved: Moved,
    residual: Residual,
    step: Vec<State>,
    next: Next,
    end: End,
}

fn worst(name: &str, pairs: impl Iterator<Item = (f64, f64)>) -> f64 {
    let (e, at) = pairs.enumerate().map(|(i, (a, b))| ((a - b).abs() / b.abs().max(1.0), i)).fold((0.0, 0), |m, e| if e.0 > m.0 || e.0.is_nan() { e } else { m });
    println!("  {name:<28} {e:.1e}  at {at}");
    e
}

fn states<'a>(a: &'a [State], b: &'a [State], k: usize) -> impl Iterator<Item = (f64, f64)> + 'a {
    let size = b.iter().map(|u| u[k].abs()).fold(0.0, f64::max);
    a.iter().zip(b).map(move |(a, b)| (a[k] / size, b[k] / size))
}

fn compare(name: &str, a: &[State], b: &[State]) -> f64 {
    assert_eq!(a.len(), b.len());
    ["theta", "delta*", "n, c", "ue"].iter().enumerate().map(|(k, q)| worst(&format!("{name} {q}"), states(a, b, k))).fold(0.0, f64::max)
}

#[test]
#[allow(clippy::needless_range_loop)]
fn closures() {
    let rows: Vec<Closure> = serde_json::from_str(include_str!("../tests/closures.json")).unwrap();
    let mut bad = vec![];
    let mut check = |name: &str, i: usize, got: f64, want: f64, size: f64| {
        let e = (got - want).abs() / size.max(want.abs()).max(1e-30);
        if e.is_nan() || e > 1e-10 {
            bad.push(format!("{name} row {i}: {got} {want}"));
        }
    };
    for (i, c) in rows.iter().enumerate() {
        let gas = Gas::new(&Op { reynolds: 5e5, mach: c.mach, ncrit: 9.0, trip: [1.0; 2] });
        let regime = match (c.turb, c.wake) {
            (false, _) => Regime::Laminar,
            (_, false) => Regime::Turbulent,
            _ => Regime::Wake,
        };
        let u: [Dual<4>; 4] = std::array::from_fn(|k| Dual::var(c.u[k], k));
        let s = Station::new(&gas, regime, &u, 0.0);
        for (name, want) in &c.f {
            let got = match name.as_str() {
                "Hk" => s.hk,
                "Hs" => s.hs,
                "Hss" => s.hss(),
                "Ret" => s.ret,
                "Mach2" => s.m2,
                "cDi" => s.cdi,
                "cf" => friction(&gas, regime, &u, 0.0),
                "damp" => growth_rate(&gas, &u),
                "de" if regime != Regime::Laminar => s.de,
                "Us" if regime != Regime::Laminar => s.us,
                "cteq" if regime != Regime::Laminar => s.cteq,
                "cttr" if regime == Regime::Turbulent => shear_at_transition(&gas, &u),
                _ => continue,
            };
            check(name, i, got.v, want[0], 0.0);
            let size = (0..4).map(|k| (want[k + 1] * c.u[k]).abs()).fold(0.0, f64::max);
            for k in 0..4 {
                check(&format!("{name} slope {k}"), i, got.d[k] * c.u[k], want[k + 1] * c.u[k], size);
            }
        }
        let gap = if c.wake { [0.1 * c.u[0], 0.05 * c.u[0]] } else { [0.0; 2] };
        let make = |u: &State, gap: f64| Station::new(&gas, regime, &std::array::from_fn(|k| Dual::<4>::var(u[k], k)), gap);
        let r: [Wide; 3] = interval(&gas, &make(&c.u, gap[0]).lift(0), &make(&c.u2, gap[1]).lift(4), [Dual::var(0.3, 8), Dual::var(0.31, 9)]);
        for e in 0..3 {
            check(&format!("residual {e}"), i, r[e].v, c.r[e], 1e-3);
            for k in 0..8 {
                let u = if k < 4 { c.u[k] } else { c.u2[k - 4] };
                let size = (0..4).map(|k| (c.r_u[e][k] * c.u[k]).abs()).fold(0.0, f64::max);
                check(&format!("residual {e} slope {k}"), i, r[e].d[k] * u, c.r_u[e][k] * u, size);
            }
            for k in 0..2 {
                check(&format!("residual {e} distance {k}"), i, r[e].d[8 + k], c.r_x[e][k], 1e-3);
            }
        }
    }
    assert!(bad.is_empty(), "{} differ\n{}", bad.len(), bad[..bad.len().min(30)].join("\n"));
}

fn probe(e: &crate::newton::Equation, flow: &Flow, k: usize) -> f64 {
    let p = |i: usize, j: usize| (1.0 + 0.7 * (4 * i + j) as f64).sin();
    let own: f64 = e.blocks.iter().map(|(i, b)| (0..4).map(|j| b[k][j] * p(*i, j)).sum::<f64>()).sum();
    own + e.shift[k] * (0..2).map(|s| flow.stag_slope[s] * p(flow.stag[s], 3)).sum::<f64>()
}

#[test]
fn stages() {
    let stages: Vec<Stage> = serde_json::from_str(include_str!("../tests/stages.json")).unwrap();
    let mut bad = vec![];
    for c in &stages {
        println!("NACA {} alpha {} Re {} M {}", c.naca, c.alpha, c.reynolds, c.mach);
        let mut limit = |e: f64, most: f64, what: &str| {
            if e.is_nan() || e > most {
                bad.push(format!("NACA {} {what}: {e:.1e}", c.naca));
            }
        };
        let gas = Gas::new(&Op { reynolds: c.reynolds, mach: c.mach, ncrit: 9.0, trip: [1.0; 2] });
        let alpha = c.alpha.to_radians();
        let body = Body::new(c.nodes.clone(), Some(c.s.clone())).unwrap();
        let n = c.nodes.len();
        let g = |k: usize| body.gamma[k].iter().zip(&c.inviscid.gamma).map(move |(a, b)| (*a, b[k]));
        limit(worst("vorticity", g(0).chain(g(1))), 1e-9, "vorticity");
        let speed = body.speed(alpha);
        let (f, _) = pressure_forces(&body.nodes, &gas, &speed, alpha);
        limit(worst("cl, cm", [(f.cl, c.inviscid.cl), (f.cm, c.inviscid.cm)].into_iter()), 1e-9, "inviscid");

        let problem = Problem::new(body, gas, [1.0; 2]);
        let mut flow = problem.outer(alpha).unwrap();
        let w = &c.wake;
        limit(worst("wake nodes", flow.wake.nodes.iter().zip(&w.x).flat_map(|(a, b)| [(a[0], b[0]), (a[1], b[1])])), 1e-9, "wake");
        limit(worst("wake tangents", flow.wake.tangents.iter().zip(&w.t).flat_map(|(a, b)| [(a[0], b[0]), (a[1], b[1])])), 1e-9, "wake tangents");
        limit(worst("wake arc", flow.wake.arc.iter().zip(&w.s).map(|(a, b)| (*a, *b))), 1e-9, "wake arc");
        limit(worst("wake speed", (1..w.ue.len()).flat_map(|i| [0, 1].map(|k| (flow.wake.speed[k][i], w.ue[i][k])))), 1e-9, "wake speed");
        limit(worst("wake gap", flow.gap.iter().zip(&w.gap).map(|(a, b)| (*a, *b))), 1e-9, "wake gap");
        if let Some(m) = &c.ue_sigma {
            limit(worst("speed by source", flow.source_speed.iter().zip(m.iter().flatten()).map(|(a, b)| (*a, *b))), 1e-9, "speed by source");
        }

        problem.start(&mut flow);
        limit(compare("start", &flow.u, &c.start.u), 1e-7, "start");
        let same = |a: &[bool], b: &[u8]| a.iter().zip(b).all(|(a, b)| *a == (*b == 1));
        assert!(same(&flow.turbulent, &c.start.turb));

        flow.u.clone_from(&c.start.u);
        assert!(problem.follow_stagnation(&mut flow));
        assert_eq!(flow.stag, c.moved.istag);
        limit(compare("moved", &flow.u, &c.moved.u), 1e-9, "moved");
        limit(worst("distance", flow.xi.iter().zip(&c.moved.xi).map(|(a, b)| (*a, *b))), 1e-9, "distance");

        let equations = problem.equations(&mut flow);
        let nodes: Vec<usize> = [0, 1, 2].into_iter().flat_map(|s| flow.side(s)).collect();
        limit(worst("residual", equations.iter().zip(&nodes).flat_map(|(e, &i)| (0..3).map(move |k| (e.r[k], c.residual.r[i][k])))), 1e-9, "residual");
        let flow_ref = &flow;
        limit(
            worst("residual slope", equations.iter().zip(&nodes).flat_map(|(e, &i)| (0..3).map(move |k| (probe(e, flow_ref, k), c.residual.slope[i][k])))),
            1e-8,
            "residual slope",
        );

        let (step, _) = problem.step(&mut flow, &equations, Aim::Alpha).unwrap();
        limit(compare("newton step", &step, &c.step), 1e-6, "newton step");
        problem.update(&mut flow, &step, 0.0);
        assert!(problem.follow_stagnation(&mut flow));
        assert_eq!(flow.stag, c.next.istag);
        // transition moves by another rule from here on, only the end is the same
        problem.follow_transition(&mut flow, &mut Pace::default());

        let rounds = problem.iterate(&mut flow, Aim::Alpha, 50, 50);
        println!("  {rounds:?} iterations, mfoil converged: {}", c.end.converged);
        if rounds.is_some() && c.end.converged {
            let (f, _) = problem.forces(&flow);
            let e = &c.end;
            // mfoil leaves a zero where a side stays laminar
            let xtr = |k: usize| (flow.xtr[k], if e.xtr[k] == 0.0 { 1.0 } else { e.xtr[k] });
            let pairs = [(f.cl, e.cl), (f.cd / e.cd, 1.0), (f.cm, e.cm), (f.cd_friction / e.cdf, 1.0), xtr(0), xtr(1)];
            limit(worst("cl cd cm cdf xtr", pairs.into_iter()), 1e-6, "converged");
        } else {
            limit(f64::NAN, 0.0, "convergence");
        }
        assert_eq!(flow.u.len(), n + flow.gap.len());
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[derive(Deserialize)]
struct Target {
    alpha: f64,
    reynolds: f64,
    converged: bool,
    #[serde(default)]
    cl: f64,
    #[serde(default)]
    cd: f64,
    #[serde(default)]
    cm: f64,
}

#[derive(Deserialize)]
struct Table {
    naca: String,
    nodes: Vec<Vec2>,
    s: Vec<f64>,
    points: Vec<Target>,
}

#[test]
fn converged_points() {
    let mut most = [0.0f64; 3];
    for text in [include_str!("../tests/mfoil_0012.json"), include_str!("../tests/mfoil_2412.json"), include_str!("../tests/mfoil_4412.json")] {
        let table: Table = serde_json::from_str(text).unwrap();
        for points in table.points.chunk_by(|a, b| a.reynolds == b.reynolds) {
            let op = Op { reynolds: points[0].reynolds, mach: 0.0, ncrit: 9.0, trip: [1.0; 2] };
            let mut solver = Solver::from_body(Body::new(table.nodes.clone(), Some(table.s.clone())).unwrap(), &op);
            let mut before = points[0].alpha;
            for p in points {
                while p.alpha - before > 1.0 {
                    before += 1.0;
                    solver.at(before);
                }
                before = p.alpha;
                let name = format!("NACA {} Re {:.0e} alpha {:>2}", table.naca, p.reynolds, p.alpha);
                let q = solver.reach(p.alpha).unwrap_or_else(|| panic!("{name}"));
                let e = [(q.cl - p.cl).abs() / p.cl.abs().max(0.01), (q.cd / p.cd - 1.0).abs(), (q.cm - p.cm).abs()];
                println!("{name} cl {:.6} cd {:.7} cm {:.6}, off by {:.0e} {:.0e} {:.0e}, mfoil converged: {}", q.cl, q.cd, q.cm, e[0], e[1], e[2], p.converged);
                if p.converged {
                    most = std::array::from_fn(|k| most[k].max(e[k]));
                }
            }
        }
    }
    println!("worst cl {:.1e} cd {:.1e} cm {:.1e}", most[0], most[1], most[2]);
    assert!(most.iter().all(|e| *e < 1e-6));
}

#[derive(Deserialize)]
struct Xfoil {
    section: String,
    reynolds: f64,
    points: Vec<[f64; 7]>,
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

/// Another program with other closures, so this looks at the size of the differences only.
#[test]
#[ignore = "twelve polars"]
fn close_to_xfoil() {
    let tables: Vec<Xfoil> = serde_json::from_str(include_str!("../tests/xfoil.json")).unwrap();
    println!("section     Re   points   cl: median, worst   cd: median, worst, bias   xtr: median");
    let mut all = vec![];
    for t in tables {
        let text = match t.section.as_str() {
            "e387" => include_str!("../data/sections/e387.dat"),
            "sd7037" => include_str!("../data/sections/sd7037.dat"),
            _ => include_str!("../data/sections/s1223.dat"),
        };
        let shape = Shape::new(foil::read(text).unwrap().points);
        let op = Op { reynolds: t.reynolds, mach: 0.0, ncrit: 9.0, trip: [1.0; 2] };
        let angles: Vec<f64> = t.points.iter().map(|p| p[0]).collect();
        let found: Vec<Point> = Sweep::new(&shape, &op, &angles).filter(|p| p.ok).collect();
        let pairs: Vec<(Point, [f64; 7])> = found.iter().filter_map(|q| Some((*q, *t.points.iter().find(|p| p[0] == q.alpha)?))).collect();
        let cl: Vec<f64> = pairs.iter().map(|(q, p)| (q.cl - p[1]).abs()).collect();
        let cd: Vec<f64> = pairs.iter().map(|(q, p)| q.cd / p[2] - 1.0).collect();
        let xtr = median(pairs.iter().map(|(q, p)| (q.xtr[0] - p[5]).abs()).collect());
        let size: Vec<f64> = cd.iter().map(|e| e.abs()).collect();
        let max = |v: &[f64]| v.iter().fold(0.0f64, |m, e| m.max(*e));
        println!(
            "{:<8} {:>6.0} {:>3} of {}   {:.4} {:.4}   {:>5.1} % {:>5.1} % {:>5.1} %   {xtr:.3}",
            t.section, t.reynolds, pairs.len(), angles.len(), median(cl.clone()), max(&cl), 100.0 * median(size.clone()), 100.0 * max(&size), 100.0 * median(cd),
        );
        all.push((median(cl), median(size)));
    }
    assert!(median(all.iter().map(|a| a.0).collect()) < 0.02);
    assert!(median(all.iter().map(|a| a.1).collect()) < 0.05);
}

/// NASA TM-4062, table B1, runs 9, 10 and 13, Mach 0.06. Angle, lift, drag, moment.
const E387_MEASURED: [[f64; 4]; 17] = [
    [-2.84, 0.066, 0.0163, -0.0813],
    [-1.99, 0.156, 0.0133, -0.0814],
    [-0.99, 0.249, 0.0105, -0.0804],
    [0.01, 0.352, 0.0105, -0.0782],
    [1.04, 0.466, 0.0113, -0.0796],
    [2.04, 0.574, 0.0118, -0.0794],
    [2.99, 0.680, 0.0127, -0.0807],
    [3.99, 0.785, 0.0133, -0.0803],
    [5.00, 0.891, 0.0138, -0.0809],
    [6.03, 1.004, 0.0141, -0.0809],
    [7.02, 1.103, 0.0145, -0.0789],
    [7.57, 1.155, 0.0152, -0.0783],
    [8.01, 1.180, 0.0175, -0.0763],
    [9.01, 1.219, 0.0244, -0.0701],
    [10.02, 1.231, 0.0357, -0.0643],
    [11.04, 1.214, 0.0570, -0.0606],
    [12.09, 1.174, f64::NAN, -0.0593],
];

#[test]
#[ignore = "prints a comparison with a wind tunnel"]
fn e387_in_the_tunnel() {
    let shape = Shape::new(foil::read(include_str!("../data/sections/e387.dat")).unwrap().points);
    let op = Op { reynolds: 2e5, mach: 0.06, ncrit: 9.0, trip: [1.0; 2] };
    let mut found: Vec<Point> = Sweep::new(&shape, &op, &E387_MEASURED.map(|m| m[0])).collect();
    found.sort_by(|a, b| a.alpha.total_cmp(&b.alpha));
    println!("alpha   cl measured, solved   cd measured, solved   cm measured, solved");
    for (m, p) in E387_MEASURED.iter().zip(&found) {
        println!("{:>5}   {:.3} {:.3}   {:.4} {:.4}   {:.4} {:.4} {}", m[0], m[1], p.cl, m[2], p.cd, m[3], p.cm, if p.ok { "" } else { "network" });
    }
    let linear = || E387_MEASURED.iter().zip(&found).filter(|(m, _)| m[0] < 7.5);
    let cl = median(linear().map(|(m, p)| (p.cl - m[1]).abs()).collect());
    let cd = median(linear().map(|(m, p)| (p.cd / m[2] - 1.0).abs()).collect());
    let solved = linear().filter(|(_, p)| p.ok).count();
    assert!(solved >= 9, "{solved}");
    println!("below 7.5 degrees, median: cl {cl:.3}, cd {:.1} %", 100.0 * cd);
    assert!(cl < 0.05 && cd < 0.15);
}

/// These failed once: the start converged, the next two points did not, and the rest was given up.
#[test]
fn a_bad_start_does_not_end_the_polar() {
    let shape = Shape::new(foil::read(include_str!("../data/sections/e387.dat")).unwrap().points);
    let op = Op { reynolds: 2e5, mach: 0.06, ncrit: 9.0, trip: [1.0; 2] };
    let good = Sweep::new(&shape, &op, &[-2.84, -1.99, -0.99, 0.01, 1.04, 2.04, 2.99, 3.99]).filter(|p| p.ok).count();
    assert!(good >= 7, "{good}");
}
