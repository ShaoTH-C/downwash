use crate::vector::*;
use crate::{Error, Reference, V3};
use model::{Aircraft, Body, ControlRole, Foil, Surface, SurfaceRole};
use std::f64::consts::PI;
use std::sync::Arc;

pub struct Geometry {
    pub reference: Reference,
    pub sheets: Vec<Sheet>,
    pub bodies: Vec<Body>,
}

const NODES: usize = 200;

/// Upper and lower side over the chord, tabulated in the angle of x = (1 - cos a) / 2, where the nose is smooth.
#[derive(Clone)]
pub struct Profile {
    pub shape: foil::Shape,
    pub key: u64,
    upper: Vec<f64>,
    lower: Vec<f64>,
    camber: Vec<f64>,
}

impl Profile {
    fn new(shape: foil::Shape) -> Profile {
        let x = |i: usize| 0.5 * (1.0 - (PI * i as f64 / NODES as f64).cos());
        let upper = (0..=NODES).map(|i| shape.upper(x(i))).collect();
        let lower = (0..=NODES).map(|i| shape.lower(x(i))).collect();
        let camber = (0..=NODES).map(|i| shape.camber(x(i))).collect();
        Profile { key: shape.key(), shape, upper, lower, camber }
    }

    fn read(x: f64, v: &[f64]) -> f64 {
        let a = (1.0 - 2.0 * x.clamp(0.0, 1.0)).acos() / PI * NODES as f64;
        let i = (a as usize).min(NODES - 1);
        v[i] + (v[i + 1] - v[i]) * (a - i as f64)
    }

    pub fn upper(&self, x: f64) -> f64 {
        Profile::read(x, &self.upper)
    }

    pub fn lower(&self, x: f64) -> f64 {
        Profile::read(x, &self.lower)
    }

    pub fn camber(&self, x: f64) -> f64 {
        Profile::read(x, &self.camber)
    }
}

#[derive(Clone)]
pub struct Rib {
    pub s: f64,
    pub nose: V3,
    pub chord: f64,
    pub twist: f64,
    /// thickness direction, longer than one where the surface folds
    pub up: V3,
    pub foil: String,
    pub profile: Arc<Profile>,
}

#[derive(Clone)]
pub struct Flap {
    pub id: String,
    pub role: ControlRole,
    pub from: f64,
    pub to: f64,
    pub hinge: f64,
    /// radians
    pub deflection: f64,
    pub limits: [f64; 2],
    /// what a positive angle does to the trailing edge: 1 down, -1 up; right side, left side
    pub sense: [f64; 2],
}

#[derive(Clone)]
pub struct Sheet {
    pub id: String,
    pub role: SurfaceRole,
    pub mirrored: bool,
    pub joined: bool,
    pub aft: V3,
    pub ribs: Vec<Rib>,
    pub along: Vec<V3>,
    pub flaps: Vec<Flap>,
    pub mesh: Option<model::Mesh>,
}

impl Geometry {
    pub fn wing(&self) -> &Sheet {
        self.sheets.iter().find(|s| s.role == SurfaceRole::Wing).expect("checked when it was built")
    }

    /// Chords along x, without camber and twist, noses where they were: the vortex sheets of AVL.
    pub fn flattened(&self) -> Geometry {
        let mut g = Geometry { sheets: self.sheets.clone(), bodies: self.bodies.clone(), ..*self };
        for s in &mut g.sheets {
            s.aft = [1.0, 0.0, 0.0];
            for r in &mut s.ribs {
                let mut p = (*r.profile).clone();
                p.camber.fill(0.0);
                (r.twist, r.profile) = (0.0, Arc::new(p));
            }
        }
        g
    }
}

impl Sheet {
    pub fn point(&self, panel: usize, t: f64, x: f64, z: impl Fn(&Profile, f64) -> f64) -> V3 {
        let on = |rib: &Rib| {
            let (sin, cos) = rib.twist.sin_cos();
            let dx = (x - 0.25) * rib.chord;
            let dz = z(&rib.profile, x) * rib.chord;
            mad(mad(rib.nose, self.aft, 0.25 * rib.chord + dx * cos + dz * sin), rib.up, dz * cos - dx * sin)
        };
        match t {
            0.0 => on(&self.ribs[panel]),
            1.0 => on(&self.ribs[panel + 1]),
            _ => lerp(on(&self.ribs[panel]), on(&self.ribs[panel + 1]), t),
        }
    }

    pub fn chord(&self, panel: usize, t: f64) -> f64 {
        self.ribs[panel].chord + (self.ribs[panel + 1].chord - self.ribs[panel].chord) * t
    }

    /// quarter chord line against the span, seen from above; radians
    pub fn sweep(&self) -> f64 {
        let quarter = |r: &Rib| mad(r.nose, self.aft, 0.25 * r.chord);
        let d = sub(quarter(self.ribs.last().unwrap()), quarter(&self.ribs[0]));
        d[0].atan2(d[1].hypot(d[2]))
    }

    pub fn length(&self) -> f64 {
        self.ribs.last().unwrap().s
    }

    pub fn locate(&self, s: f64) -> (usize, f64) {
        let last = self.ribs.len() - 2;
        let i = (0..last).find(|&i| s < self.ribs[i + 1].s).unwrap_or(last);
        let (a, b) = (self.ribs[i].s, self.ribs[i + 1].s);
        (i, if b > a { ((s - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 })
    }
}

fn sheet(surface: &Surface, profile: &mut dyn FnMut(&str) -> Result<Arc<Profile>, Error>) -> Result<Sheet, Error> {
    let bad = || Error::BadSurface { id: surface.id.clone() };
    let st = &surface.stations;
    let sound = st.len() >= 2
        && st.windows(2).all(|w| w[1].y >= w[0].y)
        && st.last().unwrap().y > st[0].y
        && st.iter().all(|s| s.chord >= 0.0 && s.offset.is_finite() && s.twist.is_finite() && s.dihedral.is_finite())
        && st.windows(2).all(|w| w[0].chord + w[1].chord > 0.0);
    if !sound {
        return Err(bad());
    }

    let (sin, cos) = surface.incidence.to_radians().sin_cos();
    let turn = |v: V3| [v[0] * cos + v[2] * sin, v[1], v[2] * cos - v[0] * sin];
    let bend: Vec<f64> = st[..st.len() - 1].iter().map(|s| s.dihedral.to_radians()).collect();
    let joined = surface.mirrored && surface.position[1].abs() < 1e-9;

    let mut nose = [0.0; 3];
    let mut ribs = Vec::with_capacity(st.len());
    for (i, s) in st.iter().enumerate() {
        if i > 0 {
            let ds = s.y - st[i - 1].y;
            nose[1] += ds * bend[i - 1].cos();
            nose[2] += ds * bend[i - 1].sin();
        }
        nose[0] = s.offset - st[0].offset;
        let before = match i {
            0 if joined => -bend[0],
            0 => bend[0],
            _ => bend[i - 1],
        };
        let after = *bend.get(i).unwrap_or(&bend[bend.len() - 1]);
        let mean = 0.5 * (before + after);
        let fold = (0.5 * (after - before)).cos().abs().max(0.4);
        ribs.push(Rib {
            s: s.y - st[0].y,
            nose: add(surface.position, turn(nose)),
            chord: s.chord,
            twist: s.twist.to_radians(),
            up: turn([0.0, -mean.sin() / fold, mean.cos() / fold]),
            foil: s.foil.clone(),
            profile: profile(&s.foil)?,
        });
    }

    let length = ribs.last().unwrap().s;
    let lean: f64 = st.windows(2).zip(&bend).map(|(w, b)| (w[1].y - w[0].y) * b.sin()).sum();
    let flaps = surface.controls.iter().filter_map(|c| {
        let from = (c.from - st[0].y).clamp(0.0, length);
        let to = (c.to - st[0].y).clamp(0.0, length);
        (to - from > 1e-6 * length).then(|| Flap {
            id: c.id.clone(),
            role: c.role,
            from,
            to,
            hinge: c.hinge.clamp(0.05, 0.98),
            deflection: c.deflection.to_radians(),
            limits: c.limits.map(f64::to_radians),
            sense: match c.role {
                ControlRole::Flap | ControlRole::Elevator => [1.0, 1.0],
                ControlRole::Aileron => [-1.0, 1.0],
                ControlRole::Rudder if lean < 0.0 => [1.0, -1.0],
                ControlRole::Rudder => [-1.0, 1.0],
            },
        })
    });

    Ok(Sheet {
        id: surface.id.clone(),
        role: surface.role,
        mirrored: surface.mirrored,
        joined,
        aft: turn([1.0, 0.0, 0.0]),
        along: bend.iter().map(|b| turn([0.0, b.cos(), b.sin()])).collect(),
        flaps: flaps.collect(),
        mesh: surface.mesh,
        ribs,
    })
}

fn reference(wing: &Sheet) -> Reference {
    let sides = if wing.mirrored { 2.0 } else { 1.0 };
    let (mut area, mut square, mut width) = (0.0, 0.0, 0.0);
    let mut at = [0.0; 3];
    // a wing seen from the side has no projection, then the surface itself counts
    let flat = wing.along.iter().zip(wing.ribs.windows(2)).map(|(a, w)| a[1].abs() * (w[1].s - w[0].s)).sum::<f64>() > 1e-3 * wing.length();
    for (w, along) in wing.ribs.windows(2).zip(&wing.along) {
        let dy = (w[1].s - w[0].s) * if flat { along[1].abs() } else { 1.0 };
        let (a, b) = (w[0].chord, w[1].chord);
        let quarter = |r: &Rib| mad(r.nose, wing.aft, 0.25 * r.chord);
        let (p, q) = (quarter(&w[0]), quarter(&w[1]));
        width += dy;
        area += 0.5 * (a + b) * dy;
        square += (a * a + a * b + b * b) / 3.0 * dy;
        for k in 0..3 {
            at[k] += (p[k] * (2.0 * a + b) + q[k] * (a + 2.0 * b)) / 6.0 * dy;
        }
    }
    at = scale(at, 1.0 / area);
    if wing.mirrored {
        at[1] = 0.0;
    }
    let inner = if wing.mirrored && flat { 2.0 * wing.ribs[0].nose[1].abs() } else { 0.0 };
    Reference { area: sides * area, span: sides * width + inner, mac: square / area, at }
}

pub fn geometry(aircraft: &Aircraft, foils: &[Foil]) -> Result<Geometry, Error> {
    let mut known: Vec<(String, Arc<Profile>)> = Vec::new();
    let mut profile = |id: &str| {
        if let Some((_, p)) = known.iter().find(|(k, _)| k == id) {
            return Ok(p.clone());
        }
        let foil = foils.iter().find(|f| f.id == id).ok_or_else(|| foil::Error::UnknownFoil { id: id.into() })?;
        let p = Arc::new(Profile::new(foil::build(foil, foils)?));
        known.push((id.into(), p.clone()));
        Ok(p)
    };
    let sheets = aircraft.surfaces.iter().map(|s| sheet(s, &mut profile)).collect::<Result<Vec<_>, _>>()?;
    let reference = sheets.iter().find(|s| s.role == SurfaceRole::Wing).map(reference).ok_or(Error::NoWing)?;
    Ok(Geometry { reference, sheets, bodies: aircraft.bodies.clone() })
}
