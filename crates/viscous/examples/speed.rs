//! Best time of a polar of NACA 2412 at Re 2e5, 30 points.

use std::time::Instant;

use foil::Shape;
use viscous::{Op, Solver, Sweep};

fn main() {
    let shape = Shape::new(foil::naca::naca("2412").unwrap());
    let op = Op { reynolds: 2e5, mach: 0.0, ncrit: 9.0, trip: [1.0; 2] };
    let angles: Vec<f64> = (0..30).map(|i| -4.0 + 0.5 * i as f64).collect();
    let mut best = f64::MAX;
    for _ in 0..12 {
        let clock = Instant::now();
        let good = Sweep::new(&shape, &op, &angles).filter(|p| p.ok).count();
        assert_eq!(good, 30);
        best = best.min(clock.elapsed().as_secs_f64() * 1e3);
    }
    println!("30 points in {best:.0} ms");
    let clock = Instant::now();
    let mut s = Solver::new(&shape, &op).unwrap();
    println!("setup {:.2} ms", clock.elapsed().as_secs_f64() * 1e3);
    s.at(2.0).unwrap();
    for a in [2.5, 3.0, 3.5] {
        let clock = Instant::now();
        s.at(a).unwrap();
        println!("{a} degrees {:.2} ms", clock.elapsed().as_secs_f64() * 1e3);
    }
}
