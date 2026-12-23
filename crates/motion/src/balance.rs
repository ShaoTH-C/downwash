use crate::vec::*;
use crate::{Case, Error, Inertial};
use lift::Geometry;
use model::Aircraft;

pub fn weigh(aircraft: &Aircraft, geometry: &Geometry) -> Result<Inertial, Error> {
    let solids = geometry.solids();
    let structure = aircraft.surfaces.iter().map(|s| (&s.id, s.mass)).chain(aircraft.bodies.iter().map(|b| (&b.id, b.mass)));
    let mut parts: Vec<(f64, [f64; 3], [f64; 6])> = aircraft.masses.iter().map(|m| (m.mass, m.position, [0.0; 6])).collect();
    for (id, mass) in structure.filter(|(_, m)| *m > 0.0) {
        if let Some(s) = solids.iter().find(|s| s.id == *id) {
            let (mut at, [xx, yy, zz, mut xy, xz, mut yz]) = (s.centre, s.inertia);
            let plane = if aircraft.surfaces.iter().any(|w| w.id == *id && w.mirrored) {
                Some(0.0)
            } else {
                aircraft.bodies.iter().find(|b| b.id == *id).map(|b| b.position[1])
            };
            if let Some(y) = plane {
                (at[1], xy, yz) = (y, 0.0, 0.0);
            }
            parts.push((mass, at, [xx, yy, zz, xy, xz, yz]));
        }
    }
    let measured = aircraft.measured.clone().unwrap_or_default();
    let sum: f64 = parts.iter().map(|p| p.0).sum();
    let mass = measured.mass.unwrap_or(sum);
    if mass <= 0.0 || !mass.is_finite() {
        return Err(Error::NoMass);
    }
    let listed = if sum > 0.0 {
        parts.iter().fold([0.0; 3], |c, p| add(c, scale(p.1, p.0 / sum)))
    } else {
        geometry.reference.at
    };
    let cg = measured.cg.unwrap_or(listed);

    let mut second = [0.0; 6];
    for (m, at, own) in &parts {
        let d = sub(*at, listed);
        let shift = [d[0] * d[0], d[1] * d[1], d[2] * d[2], d[0] * d[1], d[0] * d[2], d[1] * d[2]];
        for k in 0..6 {
            second[k] += m * (own[k] + shift[k]);
        }
    }
    let grow = if sum > 0.0 { mass / sum } else { 0.0 };
    let [xx, yy, zz, xy, xz, yz] = second.map(|v| v * grow);
    // the turn from geometry to flight axes changes the sign of x and z, so xy and yz
    let mut inertia = [[yy + zz, xy, -xz], [xy, xx + zz, yz], [-xz, yz, xx + yy]];
    if let Some([ix, iy, iz, ixz]) = measured.inertia {
        inertia = [[ix, 0.0, -ixz], [0.0, iy, 0.0], [-ixz, 0.0, iz]];
    }
    let least = 1e-6 * mass * geometry.reference.mac.powi(2);
    (0..3).for_each(|k| inertia[k][k] = inertia[k][k].max(least));
    Ok(Inertial { mass, cg, inertia })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Margin {
    /// x in geometry axes
    pub neutral: f64,
    /// share of the mean aerodynamic chord, positive is stable
    pub margin: f64,
}

pub fn margin(case: &Case, alpha: f64, speed: f64) -> Margin {
    let h = 1f64.to_radians();
    let value = |a: f64| {
        let [force, moment] = case.loads(&case.straight(speed, a));
        [-times(&stability(a), force)[2], moment[1]]
    };
    let (a, b) = (value(alpha - h), value(alpha + h));
    let behind = -(b[1] - a[1]) / (b[0] - a[0]);
    Margin { neutral: case.body.cg[0] + behind, margin: behind / case.reference.mac }
}
