use crate::geometry::Geometry;
use crate::mesh::sections;
use crate::vector::*;
use crate::{Condition, V3};
use std::f64::consts::PI;

/// A fuselage as a line of cross sections: slender-body forces, friction and cross-flow drag.
pub(crate) struct Hull {
    pub axis: Vec<V3>,
    width: Vec<f64>,
    height: Vec<f64>,
    skin: f64,
    centre: V3,
    pub own: Vec<f64>,
    pub image: Vec<f64>,
}

/// Cross-flow drag of a long cylinder, reduced for the finite length (Allen and Perkins, NACA TR 1048).
const CROSS: f64 = 1.2 * 0.7;

pub(crate) struct Load {
    pub force: V3,
    pub at: V3,
}

impl Hull {
    pub fn all(geometry: &Geometry) -> Vec<Hull> {
        let solids = geometry.solids();
        let solids = &solids[geometry.sheets.len()..];
        geometry
            .bodies
            .iter()
            .zip(solids)
            .filter(|(_, s)| s.volume > 0.0)
            .map(|(b, s)| {
                let rows = sections(b, 24);
                Hull {
                    axis: rows.iter().map(|r| add(b.position, [r[0], 0.0, r[1]])).collect(),
                    width: rows.iter().map(|r| r[2]).collect(),
                    height: rows.iter().map(|r| r[3]).collect(),
                    skin: s.area,
                    centre: s.centre,
                    own: Vec::new(),
                    image: Vec::new(),
                }
            })
            .collect()
    }

    /// `flow` is the velocity at the sections with the wash of the lattice in it. The second value is the friction, in newtons along the stream.
    pub fn loads(&self, c: &Condition, flow: &[V3], viscous: bool) -> (Vec<Load>, f64) {
        let n = self.axis.len();
        let rho = c.air.density;
        // momentum of the air that gives way to the section, per length (Munk, NACA TR 184)
        let push = |i: usize| [0.0, 0.25 * PI * self.height[i].powi(2) * flow[i][1], 0.25 * PI * self.width[i].powi(2) * flow[i][2]];
        let mut out: Vec<Load> = (0..n - 1)
            .map(|i| {
                let along = 0.5 * (flow[i][0] + flow[i + 1][0]);
                let mut force = scale(sub(push(i + 1), push(i)), rho * along);
                if viscous {
                    let v = scale(add(flow[i], flow[i + 1]), 0.5);
                    let speed = v[1].hypot(v[2]);
                    let dx = self.axis[i + 1][0] - self.axis[i][0];
                    let k = 0.5 * rho * CROSS * speed * dx;
                    force[1] += k * v[1] * 0.5 * (self.height[i] + self.height[i + 1]);
                    force[2] += k * v[2] * 0.5 * (self.width[i] + self.width[i + 1]);
                }
                Load { force, at: scale(add(self.axis[i], self.axis[i + 1]), 0.5) }
            })
            .collect();
        if !viscous || c.speed <= 0.0 {
            return (out, 0.0);
        }
        let (load, drag) = self.friction(c);
        out.push(load);
        (out, drag)
    }

    pub fn friction(&self, c: &Condition) -> (Load, f64) {
        let n = self.axis.len();
        let length = self.axis[n - 1][0] - self.axis[0][0];
        let thick = (0..n).map(|i| (self.width[i] * self.height[i]).sqrt()).fold(0.0, f64::max) / length;
        let reynolds = (c.speed * length / c.air.viscosity).max(1e3);
        // Prandtl and Schlichting; form factor of a streamlined body after Hoerner, Fluid-Dynamic Drag, 6-28
        let friction = 0.455 / reynolds.log10().powf(2.58) * (1.0 + 1.5 * thick.powf(1.5) + 7.0 * thick.powi(3));
        let drag = 0.5 * c.air.density * c.speed * c.speed * self.skin * friction;
        (Load { force: scale(unit(c.stream()), drag), at: self.centre }, drag)
    }
}
