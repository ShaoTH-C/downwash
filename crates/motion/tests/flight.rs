use lift::V3;
use model::{ControlRole, Direction, Input, InputShape, Wind};
use motion::vec::*;
use motion::{Case, Flight, G, Source, Trim, linearise, trim_speed};

mod common;
use common::{case, glider, levers};

fn start(c: &Case, speed: f64) -> Trim {
    trim_speed(c, speed).unwrap()
}

#[test]
fn parabola_and_free_spin() {
    let (table, body) = glider();
    let full = case(table, body);
    let t = start(&full, 12.0);
    let c = Case { aero: levers(&[]), settings: vec![], ..full };
    let mut f = Flight::new(&c, &t, &[], &[], 0.005, Source::Direct);
    f.state[10..13].copy_from_slice(&[1.0, 2.0, 0.5]);
    let energy = |w: V3| 0.5 * dot(w, times(&body.inertia, w));
    let first = energy([1.0, 2.0, 0.5]);
    let v = flat(&f);
    for _ in 0..1000 {
        f.advance().unwrap();
    }
    let x = [v[0] * 5.0, 0.0, v[2] * 5.0 + 0.5 * G * 25.0];
    for k in 0..3 {
        assert!((f.state[k] - x[k]).abs() < 1e-9 * 125.0, "{k} {} {}", f.state[k], x[k]);
    }
    let w = [f.state[10], f.state[11], f.state[12]];
    assert!((energy(w) / first - 1.0).abs() < 1e-9);
}

fn flat(f: &Flight) -> V3 {
    let s = &f.state;
    turn([s[6], s[7], s[8], s[9]], [s[3], s[4], s[5]])
}

#[test]
fn stays_in_trim() {
    let (table, body) = glider();
    let c = case(table, body);
    let t = start(&c, 12.0);
    let mut f = Flight::new(&c, &t, &[], &[], 0.005, Source::Direct);
    for _ in 0..2400 {
        f.advance().unwrap();
    }
    let x = f.frame();
    assert!((norm(x.velocity) - 12.0).abs() < 1e-4);
    assert!((x.position[2] - 144.0 * t.path.sin()).abs() < 1e-3);
    assert!(x.position[0] < -140.0);
    assert!((x.load - t.path.cos() / t.point.alpha.cos()).abs() < 0.01, "{}", x.load);
}

#[test]
fn follows_the_linear_response() {
    let (table, body) = glider();
    let c = case(table, body);
    let t = start(&c, 12.0);
    let linear = linearise(&c, &t);
    let doublet = |control, size| Input { control, shape: InputShape::Doublet, at: 0.5, duration: 1.0, size };
    let inputs = [doublet(ControlRole::Elevator, 0.1), doublet(ControlRole::Aileron, 0.1), doublet(ControlRole::Rudder, 0.1)];
    let u = |t: f64| inputs.iter().map(|i| motion::deflection(i, t)).collect();
    let want = linear.response(12.0, 0.005, [0.0; 8], u);
    let mut f = Flight::new(&c, &t, &inputs, &[], 0.005, Source::Direct);
    let axes = stability(t.point.alpha);
    let mut worst = [0.0f64; 8];
    let mut size = [0.0f64; 8];
    for row in &want {
        let s = &f.state;
        let v = times(&axes, [s[3], s[4], s[5]]);
        let w = times(&axes, [s[10], s[11], s[12]]);
        // stability axes in earth axes
        let q = [s[6], s[7], s[8], s[9]];
        let nose = turn(q, axes[0]);
        let right = turn(q, axes[1]);
        let pitch = -nose[2].asin() - t.path;
        let bank = right[2].atan2(turn(q, axes[2])[2]);
        let got = [v[0] - 12.0, v[2], w[1], pitch, v[1], w[0], w[2], bank];
        for k in 0..8 {
            worst[k] = worst[k].max((got[k] - row[k]).abs());
            size[k] = size[k].max(row[k].abs());
        }
        f.advance().unwrap();
    }
    for k in 0..8 {
        println!("{k}: {:.2} % of {:.2e}", 100.0 * worst[k] / size[k], size[k]);
        assert!(worst[k] < 0.02 * size[k]);
    }
}

#[test]
fn a_gust_lifts_and_a_side_gust_yaws_into_the_wind() {
    let (mut table, body) = glider();
    table.tail = 0.8;
    let c = case(table, body);
    let t = start(&c, 12.0);
    let run = |direction| {
        let mut f = Flight::new(&c, &t, &[], &[Wind::Gust { direction, size: 1.0, length: 10.0, at: 12.0 }], 0.005, Source::Direct);
        let mut frames = vec![];
        for _ in 0..400 {
            f.advance().unwrap();
            frames.push(f.frame());
        }
        frames
    };
    let up = run(Direction::Up);
    assert!((up[190].load - 1.0).abs() < 0.03, "met early: {}", up[190].load);
    assert!(up.iter().map(|f| f.load).fold(0.0, f64::max) > 1.3);
    let side = run(Direction::Side);
    assert!(side.iter().map(|f| f.beta).fold(0.0, f64::max) > 2.0);
    assert!(side.iter().take(300).map(|f| f.rates[2]).fold(0.0, f64::max) > 1.0);
}

#[test]
fn controls_stop_at_their_limits() {
    let (table, body) = glider();
    let c = case(table, body);
    let input = Input { control: ControlRole::Aileron, shape: InputShape::Step, at: 0.0, duration: 0.0, size: 90.0 };
    let mut f = Flight::new(&c, &start(&c, 12.0), &[input], &[], 0.005, Source::Direct);
    assert_eq!(f.controls(1.0)[1], 0.4);
    f.advance().unwrap();
    assert!(f.frame().rates[0] > 0.0);
}
