//! `cargo run --release -p motion --example motion [balance] [modes] [spiral] [flight] [wagner] [theodorsen] [kuessner] [wake]`, everything without a name.

use model::{Air, FlightModel, Project, Study, Wave};
use motion::{Derivatives, Linear, Name, Path, Setup, level, linearise, margin, trim_speed};
use std::rc::Rc;
use std::time::Instant;
use viscous::PolarSet;

#[path = "../crates/motion/tests/common/waves.rs"]
#[allow(dead_code)]
mod waves;
use waves::*;

fn project() -> Project {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../model/fixtures/glider.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn setup(sections: bool) -> Setup {
    let p = project();
    let polars = sections.then(|| {
        let mut set = PolarSet::new(9.0);
        p.foils.iter().for_each(|f| set.register(&foil::build(f, &p.foils).unwrap()));
        Rc::new(set)
    });
    Setup::new(&p.aircraft[0], &p.foils, Air::default(), polars).unwrap()
}

fn milliseconds(f: impl Fn()) -> f64 {
    (0..5)
        .map(|_| {
            let clock = Instant::now();
            f();
            clock.elapsed().as_secs_f64() * 1e3
        })
        .fold(f64::MAX, f64::min)
}

fn balance() {
    let s = setup(false);
    let (b, m) = (&s.case.body, margin(&s.case, 0.05, 10.0));
    println!("mass {:.3} kg, cg {:.4} m, neutral point {:.4} m, static margin {:.1} %", b.mass, b.cg[0], m.neutral, 100.0 * m.margin);
    let p = project();
    let i = &b.inertia;
    println!("for motion_avl.py: {} {} {} {} {} {} {}", b.mass, b.cg[0], b.cg[2], i[0][0], i[1][1], i[2][2], -i[0][2]);
    println!("weigh {:.2} ms, geometry and lattice {:.2} ms", milliseconds(|| drop(motion::weigh(&p.aircraft[0], &s.geometry))), milliseconds(|| drop(setup(false))));
    let again = || {
        let s = Setup::with(&p.aircraft[0], s.geometry.clone(), s.lattice.clone(), Air::default(), None).unwrap();
        margin(&s.case, 0.05, 10.0)
    };
    println!("balance after moving a mass {:.2} ms", milliseconds(|| assert!(again().margin > 0.0)));
}

fn modes() {
    for sections in [false, true] {
        let s = setup(sections);
        for speed in [8.0, 12.0, 18.0] {
            let t = trim_speed(&s.case, speed).unwrap();
            println!("{speed} m/s, sections {sections}: alpha {:.3}, elevator {:.3}, path {:.3} deg", t.point.alpha.to_degrees(), t.elevator.unwrap().to_degrees(), t.path.to_degrees());
            for m in linearise(&s.case, &t).modes() {
                println!("  {:<12} {:>9.4} {:>+9.4}i  wn {:.3} zeta {:.3} level {:?}", format!("{:?}", m.name), m.value.re, m.value.im, m.wn, m.zeta, level(&m));
            }
        }
        println!("  trim and modes {:.1} ms", milliseconds(|| drop(linearise(&s.case, &trim_speed(&s.case, 12.0).unwrap()).modes())));
    }
}

/// The sheets alone, as in the AVL input, with the mass of the whole aircraft. `tilted`: the vortices where AVL has them.
fn bare(tilted: bool) -> Setup {
    let p = project();
    let mut s = setup(false);
    let g = lift::geometry(&model::Aircraft { bodies: vec![], ..p.aircraft[0].clone() }, &p.foils).unwrap();
    let l = if tilted { lift::Lattice::tilted(&g.flattened(), &g, 1.0) } else { lift::Lattice::new(&g) };
    s.case.aero = Rc::new(motion::Steady { lattice: Rc::new(l), polars: None });
    s
}

fn cell(d: &mut Derivatives, row: usize, by: usize) -> &mut f64 {
    match by {
        0 => &mut d.motion[row][2],
        1 => &mut d.rates[row][0],
        _ => &mut d.rates[row][2],
    }
}

/// From our spiral root to that of AVL, one difference at a time.
fn spiral() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bench/motion_avl.json");
    let avl: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let names = [(2, ["CYb", "CYp", "CYr"]), (3, ["Clb", "Clp", "Clr"]), (5, ["Cnb", "Cnp", "Cnr"])];
    let cases = [setup(false), bare(false), bare(true)];
    let root = |d: &Derivatives, path: f64| Linear::new(&cases[0].case, d.clone(), path).modes().iter().find(|m| m.name == Name::Spiral).map_or(f64::NAN, |m| m.value.re);
    for speed in [8.0, 12.0, 18.0] {
        let at = &avl[speed.to_string()];
        let slowest = |key: &str| at[key].as_array().unwrap().iter().filter(|r| r[1] == 0.0).map(|r| r[0].as_f64().unwrap()).fold(f64::MIN, f64::max);
        let [(whole, down), (mut sheets, glide), (tilted, sink)] = cases.each_ref().map(|s| {
            let t = trim_speed(&s.case, speed).unwrap();
            (s.case.derivatives(&t.point), t.path)
        });
        let mut theirs = sheets.clone();
        println!("{speed} m/s            AVL     ours  no fuselage  root with this one from AVL");
        for (row, names) in names {
            for (by, name) in names.into_iter().enumerate() {
                let want = at["lateral"][name].as_f64().unwrap();
                let mut one = sheets.clone();
                *cell(&mut one, row, by) = want;
                *cell(&mut theirs, row, by) = want;
                println!("  {name:<12} {want:9.5} {:8.5} {:12.5} {:9.4}", cell(&mut whole.clone(), row, by), cell(&mut sheets, row, by), root(&one, glide));
            }
        }
        let zero = -at["alpha"].as_f64().unwrap().to_radians();
        println!("  root, ours                                         {:.4}", root(&whole, down));
        println!("  without fuselage                                   {:.4}", root(&sheets, glide));
        println!("  and with the vortices where AVL has them           {:.4}", root(&tilted, sink));
        println!("  derivatives of AVL in our matrices                 {:.4}", root(&theirs, glide));
        println!("  AVL                                                {:.4}", slowest("roots"));
        println!("  derivatives of AVL in our matrices, pitch angle 0  {:.4}", root(&theirs, zero));
        println!("  AVL, pitch angle 0                                 {:.4}", slowest("unpitched"));
        let modes = cases.each_ref().map(|s| linearise(&s.case, &trim_speed(&s.case, speed).unwrap()).modes());
        println!("  mode                  AVL             ours             no fuselage      vortices as AVL");
        for (k, m) in modes[2].iter().enumerate() {
            let off = |r: &serde_json::Value| (r[0].as_f64().unwrap() - m.value.re).hypot(r[1].as_f64().unwrap() - m.value.im);
            let want = at["roots"].as_array().unwrap().iter().min_by(|a, b| off(a).total_cmp(&off(b))).unwrap();
            print!("  {:<12} {:9.4} {:+7.4}i", format!("{:?}", m.name), want[0].as_f64().unwrap(), want[1].as_f64().unwrap());
            println!("{}", modes.each_ref().map(|m| format!("{:9.4} {:+7.4}i", m[k].value.re, m[k].value.im)).concat());
        }
    }
}

fn flight() {
    let Some(Study::Flight { inputs, wind, .. }) = project().studies.into_iter().find(|s| matches!(s, Study::Flight { .. })) else { return };
    let s = setup(true);
    let track = |model, step: Option<f64>, seconds: f64| {
        let clock = Instant::now();
        let (_, mut f) = s.flight(12.0, model, &inputs, &wind).unwrap();
        if let Some(step) = step {
            f.step = step;
        }
        let mut out = vec![];
        while f.time() < seconds - 1e-9 {
            if f.count % (0.5 / f.step).round() as usize == 0 {
                out.push(f.frame());
            }
            f.advance().unwrap();
        }
        println!("{model:?} step {} s: {seconds} s of flight in {:.2} s", f.step, clock.elapsed().as_secs_f64());
        out
    };
    let linear = track(FlightModel::Linear, None, 12.0);
    let lattice = track(FlightModel::Lattice, None, 12.0);
    let fine = track(FlightModel::Lattice, Some(0.00125), 12.0);
    let wake = track(FlightModel::Wake, None, 3.0);
    println!("   t   height: linear lattice  (step/4)    wake | alpha: linear lattice    wake | load: linear lattice wake");
    for (i, ((a, b), c)) in linear.iter().zip(&lattice).zip(&fine).enumerate() {
        let [height, alpha, load] = wake.get(i).map_or([f64::NAN; 3], |d| [d.position[2], d.alpha, d.load]);
        println!(
            "{:5.1} {:14.3} {:7.3} {:9.3} {:7.3} | {:13.2} {:7.2} {:7.2} | {:11.2} {:7.2} {:4.2}",
            a.t, a.position[2], b.position[2], c.position[2], height, a.alpha, b.alpha, alpha, a.load, b.load, load
        );
    }
}

fn wagner() {
    let at = STEPS.map(|r| r[0]);
    println!("lift over final lift after a sudden start, chords travelled {at:?}");
    let show = |name: &str, v: Vec<f64>| println!("{name:<24} {}", v.iter().map(|v| format!("{v:7.4}")).collect::<String>());
    for (aspect, m, n) in [(2000.0, 16, 2), (20.0, 8, 10), (8.0, 8, 8), (6.0, 8, 8), (4.0, 8, 8), (3.0, 8, 8)] {
        show(&format!("aspect ratio {aspect}"), start(aspect, m, n, &at));
    }
    show("Wagner", STEPS.map(|r| r[1]).to_vec());
    for (i, name) in ["Jones 6, elliptic", "Jones 3, elliptic"].iter().enumerate() {
        show(name, at.iter().map(|c| jones(2.0 * c)[i]).collect());
    }
    for aspect in [4.0, 8.0, 20.0] {
        let g = wing(aspect, 8, 10);
        let c = lift::Condition { alpha: 0.01, beta: 0.0, speed: U, omega: [0.0; 3], controls: vec![], about: [0.0; 3], air: AIR };
        let steady = lift::Lattice::new(&g).loads(&c, None).force[2] / (0.5 * U * U * g.reference.area) / 0.01;
        println!("aspect ratio {aspect}: settled lift slope {:.4}, steady lattice {steady:.4}", slope(&g));
    }
}

fn kuessner_table() {
    let at = STEPS.map(|r| r[0]);
    println!("lift over final lift in a sharp-edged gust, chords travelled {at:?}");
    for (aspect, m, n) in [(2000.0, 16, 2), (2000.0, 32, 2), (20.0, 8, 10)] {
        println!("aspect ratio {aspect:<4} m {m:<4} {}", gust(aspect, m, n, &at).iter().map(|v| format!("{v:7.4}")).collect::<String>());
    }
    println!("Kuessner                {}", STEPS.map(|r| format!("{:7.4}", r[2])).concat());
}

fn theodorsen_table() {
    println!("amplitude over Theodorsen's and phase error, pitching about the quarter chord | plunging");
    for (aspect, m, n) in [(2000.0, 16, 2), (20.0, 6, 6)] {
        let g = wing(aspect, m, n);
        for k in [0.1, 0.2, 0.5, 1.0] {
            let [a, b] = [true, false].map(|p| against(swing(&g, m, k, p), theory(k, p)));
            println!("aspect ratio {aspect:<5} k {k}: {:.3} {:+.1} deg | {:.3} {:+.1} deg", a[0], a[1], b[0], b[1]);
        }
    }
}

fn wake() {
    let s = setup(false);
    for free in [false, true] {
        let path = Path { speed: 12.0, alpha: 4.0, pitch: Some(Wave { amplitude: 4.0, frequency: 2.0 }), plunge: None, duration: 0.5 };
        let mut w = s.sweep(path, &[]);
        w.vortices.options.free = free;
        let clock = Instant::now();
        let frames: Vec<_> = std::iter::from_fn(|| w.advance()).collect();
        let n = frames.len();
        println!("free {free}: {n} steps of {:.4} s, {:.1} ms each, {} rings and {} wake nodes", w.step, clock.elapsed().as_secs_f64() * 1e3 / n as f64, w.vortices.size(), w.vortices.wake().map(|w| w.1.len()).sum::<usize>());
        for f in frames.iter().step_by(n / 8) {
            println!("  {:.3} alpha {:5.2} CL {:.4} CD {:.4} Cm {:+.4}", f.t, f.alpha, f.lift, f.drag, f.pitch);
        }
    }
}

fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let all: [(&str, fn()); 8] =
        [("balance", balance), ("modes", modes), ("spiral", spiral), ("wagner", wagner), ("kuessner", kuessner_table), ("theodorsen", theodorsen_table), ("wake", wake), ("flight", flight)];
    for (name, f) in all {
        if names.is_empty() || names.iter().any(|n| n == name) {
            println!("\n{name}");
            f();
        }
    }
}
