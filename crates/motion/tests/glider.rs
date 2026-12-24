use model::{Air, ControlRole, FlightModel, Input, InputShape, Project, Study};
use motion::{Error, Name, Setup, linearise, margin, trim_speed};
use std::rc::Rc;
use viscous::PolarSet;

fn project() -> Project {
    serde_json::from_str(include_str!("../../model/fixtures/glider.json")).unwrap()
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

#[test]
fn balance() {
    let s = setup(false);
    let b = &s.case.body;
    assert!((b.mass - 1.06).abs() < 1e-9);
    assert!((b.cg[0] - 0.0556).abs() < 1e-3 && b.cg[1].abs() < 1e-12, "{:?}", b.cg);
    assert!(b.inertia[0][1].abs() < 1e-12 && b.inertia[0][0] + b.inertia[1][1] > b.inertia[2][2]);
    let m = margin(&s.case, 0.05, 10.0);
    assert!(m.margin > 0.1 && m.margin < 0.4, "{m:?}");
}

#[test]
fn modes() {
    let s = setup(true);
    let t = trim_speed(&s.case, 12.0).unwrap();
    let l = linearise(&s.case, &t);
    let names: Vec<Name> = l.modes().iter().map(|m| m.name).collect();
    for name in [Name::ShortPeriod, Name::Phugoid, Name::Roll, Name::DutchRoll, Name::Spiral] {
        assert!(names.contains(&name), "{names:?}");
    }
    let d = &l.derivatives;
    let [elevator, aileron, rudder] = [1, 0, 2].map(|k| d.controls[k]);
    assert!(elevator[4] < 0.0 && elevator[0] > 0.0);
    assert!(aileron[3] > 0.0);
    assert!(rudder[5] < 0.0 && rudder[2] > 0.0);
    assert!(d.motion[4][1] < 0.0 && d.motion[3][2] < 0.0 && d.motion[5][2] > 0.0 && d.rates[3][0] < 0.0 && d.rates[5][2] < 0.0);
}

/// AVL 3.40 without sections and fuselage in the same glide, bench/motion_avl.json. It counts the apparent mass too.
#[test]
fn modes_of_avl() {
    let mut s = setup(false);
    let p = project();
    let g = lift::geometry(&model::Aircraft { bodies: vec![], ..p.aircraft[0].clone() }, &p.foils).unwrap();
    s.case.aero = Rc::new(motion::Steady { lattice: Rc::new(lift::Lattice::tilted(&g.flattened(), &g, 1.0)), polars: None });
    let modes = linearise(&s.case, &trim_speed(&s.case, 12.0).unwrap()).modes();
    let want = [
        (Name::ShortPeriod, -10.994, 8.821, 0.05),
        (Name::Phugoid, 0.0025, 0.794, 0.01),
        (Name::Roll, -24.978, 0.0, 0.01),
        (Name::DutchRoll, -0.830, 4.507, 0.02),
        (Name::Spiral, 0.0221, 0.0, 0.03),
    ];
    for (name, re, im, tolerance) in want {
        let m = modes.iter().find(|m| m.name == name).unwrap();
        let off = (m.value.re - re).hypot(m.value.im - im) / re.hypot(im);
        println!("{name:?} {:.4}, AVL {re} {im}, off {off:.3}", m.value);
        assert!(off < tolerance);
    }
}

#[test]
fn too_slow_to_fly() {
    let s = setup(true);
    for speed in [2.0, 4.0, 5.0] {
        let Err(Error::NotEnoughLift { share, speed: Some(lowest) }) = trim_speed(&s.case, speed) else { panic!("{:?}", trim_speed(&s.case, speed)) };
        println!("{speed} m/s carries {share:.3} of the weight, {lowest:.2} m/s all of it");
        assert!(share < 1.0 && lowest > 5.0 && lowest < 8.0);
        assert!(trim_speed(&s.case, 1.15 * lowest).is_ok());
    }
}

#[test]
fn a_gust_from_the_document() {
    let Some(Study::Flight { inputs, wind, .. }) = project().studies.into_iter().find(|s| matches!(s, Study::Flight { .. })) else { panic!() };
    let s = setup(true);
    let height = |step: f64| {
        let (_, mut f) = s.flight(12.0, FlightModel::Lattice, &inputs, &wind).unwrap();
        f.step = step;
        while f.time() < 6.0 - 1e-9 {
            f.advance().unwrap();
        }
        f.frame().position[2]
    };
    let (a, b) = (height(0.005), height(0.0025));
    assert!(a < -1.0 && (a - b).abs() < 0.02, "{a} {b}");
}

#[test]
fn stall() {
    let s = setup(true);
    let pull = Input { control: ControlRole::Elevator, shape: InputShape::Step, at: 0.5, duration: 1.0, size: -20.0 };
    let (_, mut f) = s.flight(11.0, FlightModel::Lattice, &[pull], &[]).unwrap();
    let (mut stalled, mut roll) = (0.0f64, 0.0f64);
    while f.time() < 6.0 {
        let x = f.frame();
        stalled = stalled.max(x.stalled);
        roll = roll.max(x.rates[0].abs());
        (0..4).for_each(|_| f.advance().unwrap());
    }
    assert!(stalled > 0.5 && roll > 15.0, "{stalled} {roll}");
}

#[test]
fn flies_in_its_own_wake() {
    let s = setup(true);
    let (t, mut f) = s.flight(12.0, FlightModel::Wake, &[], &[]).unwrap();
    f.step = 0.02;
    for _ in 0..25 {
        f.advance().unwrap();
    }
    let x = f.frame();
    assert!((x.load - 1.0).abs() < 0.05 && (x.alpha - t.point.alpha.to_degrees()).abs() < 0.3, "{x:?}");
}
