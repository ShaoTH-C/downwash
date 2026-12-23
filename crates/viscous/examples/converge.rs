//! Which points of a sweep converge: step in degrees, Mach number, then sections by file or NACA number.

use std::time::Instant;

use foil::Shape;
use viscous::{Op, Sweep};

fn main() {
    let mut args = std::env::args().skip(1);
    let (step, mach): (f64, f64) = (args.next().unwrap().parse().unwrap(), args.next().unwrap().parse().unwrap());
    let args: Vec<String> = args.collect();
    let angles: Vec<f64> = (0..).map(|i| -5.0 + step * i as f64).take_while(|a| *a <= 12.0).collect();
    let (mut all, mut good) = (0, 0);
    for name in &args {
        let shape: Shape = match std::fs::read_to_string(name) {
            Ok(text) => Shape::new(foil::read(&text).unwrap().points),
            Err(_) => Shape::new(foil::naca::naca(name).unwrap()),
        };
        for re in [6e4, 1e5, 2e5, 5e5, 1e6, 3e6] {
            let op = Op { reynolds: re, mach, ncrit: 9.0, trip: [1.0; 2] };
            let clock = Instant::now();
            let mut points: Vec<_> = Sweep::new(&shape, &op, &angles).collect();
            let time = clock.elapsed().as_secs_f64();
            points.sort_by(|a, b| a.alpha.total_cmp(&b.alpha));
            let marks: String = points.iter().map(|p| if p.ok { '+' } else { '.' }).collect();
            all += points.len();
            good += points.iter().filter(|p| p.ok).count();
            println!("{:<10} {re:.0e} {marks} {time:.2} s", name.rsplit('/').next().unwrap());
            if std::env::var("POINTS").is_ok() {
                for p in points {
                    println!("  {:6.2} {:8.4} {:8.5} {:8.4} {:.3} {:.3} {}", p.alpha, p.cl, p.cd, p.cm, p.xtr[0], p.xtr[1], p.ok);
                }
            }
        }
    }
    println!("{good} of {all}, {:.1} %", 100.0 * good as f64 / all as f64);
}
