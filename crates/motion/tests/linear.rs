use lift::Reference;
use model::{Air, ControlRole};
use motion::{Case, Derivatives, Error, G, Inertial, Linear, Name, Point, Table, level, linearise, trim_at, trim_speed};

use std::rc::Rc;

mod common;
use common::{case, glider, levers};

const FT: f64 = 0.3048;
const SLUG: f64 = 14.593903;

// Etkin and Reid, Dynamics of Flight, tables 6.1 and 6.6: Boeing 747-100, Mach 0.8 at 40 000 ft, stability axes
fn jumbo() -> (Table, Inertial, Air) {
    let (cl, cd) = (0.654, 0.0430);
    let derivatives = Derivatives {
        speed: 774.0 * FT,
        alpha: 0.0,
        settings: vec![],
        base: [cl, cd, 0.0, 0.0, 0.0, 0.0],
        motion: [
            [0.1060, 4.920 - cd, 0.0],
            [0.1080 - 2.0 * cd, cl - 0.2193, 0.0],
            [0.0, 0.0, -0.8771],
            [0.0, 0.0, -0.2797],
            [0.1043, -1.023, 0.0],
            [0.0, 0.0, 0.1946],
        ],
        rates: [
            [0.0, 5.921, 0.0],
            [0.0; 3],
            [0.0; 3],
            [-0.3295, 0.0, 0.304],
            [0.0, -23.92, 0.0],
            [-0.04073, 0.0, -0.2737],
        ],
        controls: vec![],
        lag: [-5.896, -6.314],
    };
    let area = 5500.0 * FT * FT;
    let reference = Reference { area, span: 195.68 * FT, mac: 27.31 * FT, at: [0.0; 3] };
    let i = SLUG * FT * FT;
    let (ix, iy, iz, ixz) = (0.183e8 * i, 0.331e8 * i, 0.497e8 * i, -0.156e7 * i);
    let body = Inertial { mass: 636_636.0 / 32.2 * SLUG, cg: [0.0; 3], inertia: [[ix, 0.0, -ixz], [0.0, iy, 0.0], [-ixz, 0.0, iz]] };
    let air = Air { density: 0.0005909 * SLUG / FT.powi(3), viscosity: 5e-5 };
    (Table { derivatives, reference, like: levers(&[]), tail: 0.0, about: [0.0; 3] }, body, air)
}

#[test]
fn jumbo_modes() {
    let (table, body, air) = jumbo();
    let case = Case { body, apparent: [[0.0; 6]; 6], reference: table.reference, air, settings: vec![], aero: Rc::new(table) };
    let book = jumbo().0.derivatives;
    let mut d = case.derivatives(&Point { speed: 774.0 * FT, alpha: 0.0, beta: 0.0, rates: [0.0; 3], controls: vec![] });
    for (row, want) in d.motion.iter().zip(&book.motion).chain(d.rates.iter().zip(&book.rates)) {
        for (a, b) in row.iter().zip(want) {
            assert!((a - b).abs() < 2e-3 * b.abs().max(0.1), "{a} {b}");
        }
    }
    d.lag = book.lag;
    let modes = Linear::new(&case, d, 0.0).modes();
    let want = [
        (Name::ShortPeriod, -0.3719, 0.8875, Some(1)),
        (Name::Phugoid, -0.003289, 0.06723, Some(1)),
        (Name::Roll, -0.56248, 0.0, Some(2)),
        (Name::DutchRoll, -0.033011, 0.94655, Some(3)),
        (Name::Spiral, -0.0072973, 0.0, Some(1)),
    ];
    assert_eq!(modes.len(), 5);
    for (name, re, im, grade) in want {
        let m = modes.iter().find(|m| m.name == name).unwrap_or_else(|| panic!("{name:?} missing in {modes:?}"));
        let off = (m.value.re - re).hypot(m.value.im - im) / re.hypot(im);
        println!("{name:?} {:.6} book {re} {im} off {off:.1e}", m.value);
        assert!(off < 5e-3);
        assert_eq!(level(m), grade, "{name:?}");
    }
}

#[test]
fn glide() {
    let (table, body) = glider();
    let case = case(table, body);
    let t = trim_speed(&case, 11.0).unwrap();
    let e = t.elevator.unwrap();
    let a = t.point.alpha - 0.05;
    let cl = 0.45 + 5.3 * a + 0.5 * e;
    let cd = 0.025 + 0.25 * a + 0.01 * e;
    assert!((-0.02 - 0.9 * a - 1.6 * e).abs() < 1e-8);
    assert!((t.path.tan() + cd / cl).abs() < 1e-8);
    let q = 0.5 * 1.225 * 121.0 * 0.34;
    assert!((q * cl.hypot(cd) / (1.1 * G) - 1.0).abs() < 1e-7);
    let back = trim_at(&case, t.point.alpha, 15.0).unwrap();
    assert!((back.point.speed - 11.0).abs() < 1e-5, "{}", back.point.speed);

    // the table has no stall: the way to a very low speed ends at the elevator
    assert!(matches!(trim_speed(&case, 4.0), Err(Error::ElevatorLimit { .. }) | Err(Error::NotEnoughLift { .. })));
    assert!(matches!(trim_at(&case, -0.2, 11.0), Err(Error::NotEnoughLift { share, .. }) if share < 0.0));
}

#[test]
fn a_glider_without_elevator_finds_its_own_speed() {
    let (mut table, body) = glider();
    table.like = levers(&[ControlRole::Aileron, ControlRole::Rudder]);
    table.derivatives.controls.remove(0);
    table.derivatives.settings.pop();
    let case = case(table, body);
    let t = trim_speed(&case, 20.0).unwrap();
    let a = -0.02 / 0.9;
    assert!((t.point.alpha - 0.05 - a).abs() < 1e-6);
    assert_eq!(t.elevator, None);
    let lift = (0.45f64 + 5.3 * a).hypot(0.025 + 0.25 * a);
    assert!((t.point.speed - (1.1 * G / (0.5 * 1.225 * 0.34 * lift)).sqrt()).abs() < 1e-4);
}

#[test]
fn response_settles_where_the_matrices_say() {
    let (table, body) = glider();
    let case = case(table, body);
    let l = linearise(&case, &trim_speed(&case, 12.0).unwrap());
    let end = *l.response(900.0, 0.01, [0.0; 8], |_| vec![0.01, 0.0, 0.0]).last().unwrap();
    let rate = |i: usize| (0..4).map(|j| l.along[i][j] * end[j]).sum::<f64>() + l.along_input[0][i] * 0.01;
    assert!((0..4).all(|i| rate(i).abs() < 1e-4), "{:?}", [rate(0), rate(1), rate(2), rate(3)]);
    assert!(end[0].abs() > 0.05);
}

#[test]
fn a_locus_keeps_the_speeds_that_do_not_fly() {
    let (table, body) = glider();
    let case = case(table, body);
    let l = motion::locus(&case, &[3.0, 10.0, 15.0]);
    assert!(l[0].1.is_err());
    let wn = |i: usize| l[i].1.as_ref().unwrap().iter().find(|m| m.name == Name::ShortPeriod).unwrap().wn;
    assert!((wn(2) / wn(1) - 1.5).abs() < 0.1, "{} {}", wn(1), wn(2));
    assert_eq!(case.aero.controls().len(), 3);
}
