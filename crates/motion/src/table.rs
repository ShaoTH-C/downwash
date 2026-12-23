use crate::vec::*;
use crate::{Aero, Case, Derivatives};
use lift::{Condition, ControlInfo, Loads, Reference, V3, flight};
use std::rc::Rc;

pub struct Table {
    pub derivatives: Derivatives,
    pub reference: Reference,
    pub like: Rc<dyn Aero>,
    pub tail: f64,
    pub about: V3,
}

impl Table {
    pub fn new(case: &Case, derivatives: Derivatives) -> Table {
        // Cmq = -2 arm / mac * CLq when both come from the tail
        let [lift_q, pitch_q] = [derivatives.rates[0][1], derivatives.rates[4][1]];
        let arm = if lift_q > 0.0 { (-pitch_q / lift_q / 2.0).clamp(0.0, 10.0) * case.reference.mac } else { 0.0 };
        Table { derivatives, reference: case.reference, like: case.aero.clone(), tail: arm, about: case.body.cg }
    }
}

impl Aero for Table {
    fn controls(&self) -> &[ControlInfo] {
        self.like.controls()
    }

    fn loads(&self, c: &Condition, wind: &dyn Fn(V3) -> V3) -> Loads {
        let d = &self.derivatives;
        let r = &self.reference;
        let (sa, ca) = c.alpha.sin_cos();
        let (sb, cb) = c.beta.sin_cos();
        let at = |x: f64, y: f64| flight(wind([self.about[0] + x, self.about[1] + y, self.about[2]]));
        let here = at(0.0, 0.0);
        let v = sub(scale([ca * cb, sb, sa * cb], c.speed), here);
        let mut w = flight(c.omega);
        if self.tail > 0.0 {
            let behind = at(self.tail, 0.0);
            w[1] += (behind[2] - here[2]) / -self.tail;
            w[2] += (behind[1] - here[1]) / self.tail;
        }
        let side = r.span / 4.0;
        let [left, right] = [at(0.0, -side), at(0.0, side)];
        w[0] -= (right[2] - left[2]) / (2.0 * side);

        let speed = norm(v);
        if speed < 1e-9 {
            return Loads { force: [0.0; 3], moment: [0.0; 3], stalled: 0.0 };
        }
        let alpha = v[2].atan2(v[0]);
        let beta = (v[1] / speed).asin();
        let fixed = stability(d.alpha);
        let rates = times(&fixed, w);
        let hat = [
            rates[0] * r.span / (2.0 * speed),
            rates[1] * r.mac / (2.0 * speed),
            rates[2] * r.span / (2.0 * speed),
        ];
        let state = [(speed - d.speed) / d.speed, alpha - d.alpha, beta];
        let k: [f64; 6] = std::array::from_fn(|i| {
            d.base[i]
                + (0..3).map(|j| d.motion[i][j] * state[j] + d.rates[i][j] * hat[j]).sum::<f64>()
                + d.controls.iter().zip(&c.controls).zip(&d.settings).map(|((d, now), then)| d[i] * (now - then)).sum::<f64>()
        });
        let q = 0.5 * c.air.density * speed * speed * r.area;
        let moving = stability(alpha);
        let force = times(&transpose(&moving), scale([-k[1], k[2], -k[0]], q));
        let moment = times(&transpose(&fixed), scale([k[3] * r.span, k[4] * r.mac, k[5] * r.span], q));
        Loads { force: flight(force), moment: flight(moment), stalled: 0.0 }
    }
}
