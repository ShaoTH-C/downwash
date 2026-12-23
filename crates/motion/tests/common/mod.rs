use lift::{Condition, ControlInfo, Loads, Reference, V3};
use model::{Air, ControlRole};
use motion::{Aero, Case, Derivatives, Inertial, Table};
use std::rc::Rc;

fn info(role: ControlRole) -> ControlInfo {
    ControlInfo { id: format!("{role:?}"), role, limits: [-0.4, 0.4] }
}

/// Controls without an aircraft.
pub struct Levers(Vec<ControlInfo>);

impl Aero for Levers {
    fn loads(&self, _: &Condition, _: &dyn Fn(V3) -> V3) -> Loads {
        Loads { force: [0.0; 3], moment: [0.0; 3], stalled: 0.0 }
    }
    fn controls(&self) -> &[ControlInfo] {
        &self.0
    }
}

pub fn levers(roles: &[ControlRole]) -> Rc<Levers> {
    Rc::new(Levers(roles.iter().map(|r| info(*r)).collect()))
}

/// A two metre glider made up for the tests.
pub fn glider() -> (Table, Inertial) {
    let derivatives = Derivatives {
        speed: 12.0,
        alpha: 0.05,
        settings: vec![0.0; 3],
        base: [0.45, 0.025, 0.0, 0.0, -0.02, 0.0],
        motion: [[0.0, 5.3, 0.0], [0.0, 0.25, 0.0], [0.0, 0.0, -0.3], [0.0, 0.0, -0.12], [0.0, -0.9, 0.0], [0.0, 0.0, 0.06]],
        rates: [[0.0, 8.0, 0.0], [0.0; 3], [-0.05, 0.0, 0.2], [-0.5, 0.0, 0.12], [0.0, -14.0, 0.0], [-0.04, 0.0, -0.09]],
        controls: vec![[0.5, 0.01, 0.0, 0.0, -1.6, 0.0], [0.0, 0.0, 0.0, 0.3, 0.0, -0.01], [0.0, 0.0, 0.2, 0.01, 0.0, -0.07]],
        lag: [0.0; 2],
    };
    let reference = Reference { area: 0.34, span: 2.0, mac: 0.175, at: [0.05, 0.0, 0.0] };
    let like = levers(&[ControlRole::Elevator, ControlRole::Aileron, ControlRole::Rudder]);
    let body = Inertial { mass: 1.1, cg: [0.06, 0.0, 0.0], inertia: [[0.11, 0.0, -0.002], [0.0, 0.07, 0.0], [-0.002, 0.0, 0.17]] };
    (Table { derivatives, reference, like, tail: 0.0, about: body.cg }, body)
}

pub fn case(table: Table, body: Inertial) -> Case {
    Case { body, apparent: [[0.0; 6]; 6], reference: table.reference, air: Air::default(), settings: vec![0.0; table.like.controls().len()], aero: Rc::new(table) }
}
