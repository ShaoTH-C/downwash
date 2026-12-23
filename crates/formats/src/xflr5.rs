//! Plane definitions of XFLR5 (`<explane>`), after files that it exported.

use crate::{Error, Opened, slug};
use model::{Aircraft, Body, BodySection, Foil, FoilBase, Mass, Mesh, Station, Surface, SurfaceRole};
use roxmltree::{Document, Node, ParsingOptions};
use std::fmt::Write;

fn child<'a>(n: Node<'a, 'a>, tag: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.tag_name().name().eq_ignore_ascii_case(tag))
}

fn all<'a>(n: Node<'a, 'a>, tag: &'a str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(move |c| c.tag_name().name().eq_ignore_ascii_case(tag))
}

fn text<'a>(n: Node<'a, 'a>, tag: &str) -> &'a str {
    child(n, tag).and_then(|c| c.text()).unwrap_or("").trim()
}

fn number(n: Node, tag: &str) -> f64 {
    text(n, tag).parse().unwrap_or(0.0)
}

fn flag(n: Node, tag: &str) -> bool {
    text(n, tag).eq_ignore_ascii_case("true") || text(n, tag) == "1"
}

fn vector(s: &str) -> [f64; 3] {
    let mut v = s.split([',', ' ', '\t', '\n']).filter(|t| !t.is_empty()).map(|t| t.parse().unwrap_or(0.0));
    std::array::from_fn(|_| v.next().unwrap_or(0.0))
}

struct Reader {
    length: f64,
    weight: f64,
    out: Opened,
}

pub fn read(source: &str) -> Result<Opened, Error> {
    // XFLR5 writes a DOCTYPE without entities
    let options = ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = Document::parse_with_options(source, options).map_err(|e| Error::Xml { line: e.pos().row, detail: e.to_string() })?;
    let root = doc.root_element();
    let unit = |tag| child(root, "Units").map(|u| number(u, tag)).filter(|v| *v > 0.0).unwrap_or(1.0);
    let mut r = Reader { length: unit("length_unit_to_meter"), weight: unit("mass_unit_to_kg"), out: Opened::default() };
    for plane in all(root, "Plane") {
        let a = r.plane(plane);
        r.out.aircraft.push(a);
    }
    if r.out.aircraft.is_empty() {
        let loose = root.children().any(|c| ["wing", "body"].iter().any(|t| c.tag_name().name().eq_ignore_ascii_case(t)));
        if !loose {
            return Err(Error::NoPlane);
        }
        let a = r.plane(root);
        r.out.aircraft.push(a);
    }
    Ok(r.out)
}

impl Reader {
    fn note(&mut self, code: &str) {
        if !self.out.notes.iter().any(|n| n == code) {
            self.out.notes.push(code.into());
        }
    }

    fn place(&self, s: &str) -> [f64; 3] {
        vector(s).map(|v| v * self.length)
    }

    fn plane(&mut self, n: Node) -> Aircraft {
        let name = match text(n, "Name") {
            "" => n.children().map(|c| text(c, "Name")).find(|t| !t.is_empty()).unwrap_or("Aircraft"),
            t => t,
        };
        let taken: Vec<String> = self.out.aircraft.iter().map(|a| a.id.clone()).collect();
        let mut a = Aircraft { id: slug(name, "aircraft", &taken), name: name.into(), ..Default::default() };
        self.masses(n, [0.0; 3], &mut a);
        for b in all(n, "body") {
            self.body(b, &mut a);
        }
        for w in all(n, "wing") {
            self.wing(w, &mut a);
        }
        a
    }

    /// Point masses of a part count from the origin of the part.
    fn masses(&mut self, n: Node, from: [f64; 3], a: &mut Aircraft) -> f64 {
        let Some(inertia) = child(n, "Inertia") else { return 0.0 };
        for m in all(inertia, "Point_Mass") {
            let mass = number(m, "Mass") * self.weight;
            if mass == 0.0 {
                continue;
            }
            let at = self.place(text(m, "coordinates"));
            let taken: Vec<String> = a.masses.iter().map(|m| m.id.clone()).collect();
            let name = text(m, "Tag");
            let name = if name.is_empty() { format!("Mass {}", taken.len() + 1) } else { name.into() };
            a.masses.push(Mass { id: slug(&name, "mass", &taken), name, mass, position: std::array::from_fn(|k| at[k] + from[k]) });
        }
        // the export writes this one in kilograms whatever the units say
        let own = number(inertia, "Volume_Mass");
        if own < 1.0 { own } else { own * self.weight }
    }

    fn foil(&mut self, name: &str) -> String {
        let id = |f: &Foil| (f.name == name).then(|| f.id.clone());
        if let Some(known) = self.out.foils.iter().find_map(id) {
            return known;
        }
        let code = name.to_lowercase().replace("naca", "").replace(' ', "");
        if name.to_lowercase().starts_with("naca") && foil::naca::naca(&code).is_ok() {
            let taken: Vec<String> = self.out.foils.iter().map(|f| f.id.clone()).collect();
            let id = slug(name, "foil", &taken);
            self.out.foils.push(Foil { id: id.clone(), name: name.into(), base: FoilBase::Naca { code }, edits: vec![] });
            return id;
        }
        if !self.out.missing.iter().any(|m| m == name) {
            self.out.missing.push(name.into());
        }
        name.into()
    }

    fn wing(&mut self, n: Node, a: &mut Aircraft) {
        let kind = text(n, "Type").to_uppercase();
        let fin = flag(n, "isFin") || kind == "FIN";
        let mut position = self.place(text(n, "Position"));
        let mass = self.masses(n, position, a);
        if number(n, "Rx_angle") != 0.0 {
            self.note("rolledSurface");
        }
        let sections: Vec<Node> = child(n, "Sections").into_iter().flat_map(|s| all(s, "Section")).collect();
        if sections.len() < 2 {
            self.note("emptySurface");
            return;
        }
        // 10.999999999999984 comes out of its own files
        let angle = |s: &Node, tag| (number(*s, tag) * 1e6).round() / 1e6;
        let mut stations = Vec::new();
        for s in &sections {
            let (left, right) = (text(*s, "Left_Side_FoilName"), text(*s, "Right_Side_FoilName"));
            if left != right {
                self.note("sidesDiffer");
            }
            stations.push(Station {
                y: number(*s, "y_position") * self.length,
                chord: number(*s, "Chord") * self.length,
                offset: number(*s, "xOffset") * self.length,
                dihedral: angle(s, "Dihedral") + if fin { 90.0 } else { 0.0 },
                twist: angle(s, "Twist"),
                foil: self.foil(right),
            });
        }
        let first = stations[0].offset;
        position[0] += first;
        stations.iter_mut().for_each(|s| s.offset -= first);
        let count = |s: &Node, tag| number(*s, tag) as u32;
        let mesh = Mesh {
            chordwise: count(&sections[0], "x_number_of_panels"),
            spanwise: sections[..sections.len() - 1].iter().map(|s| count(s, "y_number_of_panels")).sum(),
        };
        let role = if fin {
            SurfaceRole::Fin
        } else if kind == "ELEVATOR" || (kind.is_empty() && !a.surfaces.is_empty()) {
            SurfaceRole::Tail
        } else {
            SurfaceRole::Wing
        };
        let taken: Vec<String> = a.surfaces.iter().map(|s| s.id.clone()).collect();
        let name = match text(n, "Name") {
            "" => "Wing",
            t => t,
        };
        let both = flag(n, "isSymFin");
        let surface = Surface {
            id: slug(name, "surface", &taken),
            name: name.into(),
            role,
            position,
            incidence: number(n, "Tilt_angle"),
            mirrored: if fin { flag(n, "isDoubleFin") } else { flag(n, "Symetric") },
            stations,
            controls: vec![],
            mesh: (mesh.chordwise > 0 && mesh.spanwise > 0).then_some(mesh),
            mass: if both { 0.5 * mass } else { mass },
        };
        if fin && both {
            let mut below = surface.clone();
            below.id = slug(name, "surface", &[taken, vec![surface.id.clone()]].concat());
            below.stations.iter_mut().for_each(|s| s.dihedral = -s.dihedral);
            a.surfaces.push(below);
        }
        a.surfaces.push(surface);
    }

    fn body(&mut self, n: Node, a: &mut Aircraft) {
        let position = self.place(text(n, "Position"));
        let mass = self.masses(n, position, a);
        let mut sections: Vec<BodySection> = Vec::new();
        for f in all(n, "frame") {
            let x = self.place(text(f, "Position"))[0];
            let p: Vec<[f64; 3]> = f.children().filter(|c| c.tag_name().name().eq_ignore_ascii_case("point")).map(|c| self.place(c.text().unwrap_or(""))).collect();
            if p.is_empty() {
                continue;
            }
            let span = |k: usize| p.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[k]), b.max(q[k])));
            let ((_, side), (low, high)) = (span(1), span(2));
            let s = BodySection { x, z: 0.5 * (low + high), width: 2.0 * side.max(0.0), height: high - low, square: exponent(&p, [side, low, high]) };
            match sections.last_mut() {
                // two frames at one place make a flat front, keep the outer one
                Some(l) if x - l.x < 1e-6 => *l = if s.width * s.height > l.width * l.height { s } else { *l },
                _ => sections.push(s),
            }
        }
        if sections.len() < 2 {
            self.note("emptyBody");
            return;
        }
        let first = sections[0];
        sections.iter_mut().for_each(|s| (s.x, s.z) = (s.x - first.x, s.z - first.z));
        let name = match text(n, "Name") {
            "" => "Fuselage",
            t => t,
        };
        let taken: Vec<String> = a.bodies.iter().map(|b| b.id.clone()).collect();
        self.note("bodySections");
        a.bodies.push(Body {
            id: slug(name, "body", &taken),
            name: name.into(),
            position: [position[0] + first.x, position[1], position[2] + first.z],
            sections,
            mass,
        });
    }
}

fn exponent(p: &[[f64; 3]], [side, low, high]: [f64; 3]) -> f64 {
    let (middle, tall) = (0.5 * (low + high), 0.5 * (high - low));
    if side * tall <= 0.0 {
        return 2.0;
    }
    let half: Vec<[f64; 2]> = p.iter().filter(|q| q[1] >= 0.0).map(|q| [q[1] / side, ((q[2] - middle) / tall).abs()]).collect();
    let miss = |n: f64| half.iter().map(|q| ((q[0].powf(n) + q[1].powf(n)).powf(1.0 / n) - 1.0).powi(2)).sum::<f64>();
    let n = (20..=200).map(|k| 0.05 * k as f64).min_by(|&a, &b| miss(a).total_cmp(&miss(b))).unwrap();
    if half.iter().all(|q| q[0] < 1e-9 || q[1] < 1e-9) { 2.0 } else { (n * 100.0).round() / 100.0 }
}

/// Lengths in metres. Controls do not exist in this format; `notes` of the reader have their counterpart in the second value.
pub fn write(a: &Aircraft, foils: &[Foil]) -> (String, Vec<String>) {
    let mut o = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE explane>\n<explane version=\"1.0\">\n",
        "    <Units>\n        <length_unit_to_meter>1</length_unit_to_meter>\n        <mass_unit_to_kg>1</mass_unit_to_kg>\n    </Units>\n",
    ));
    let mut notes = Vec::new();
    let vec = |v: [f64; 3]| format!("{:.6}, {:.6}, {:.6}", v[0], v[1], v[2]);
    let w = &mut o;
    writeln!(w, "    <Plane>\n        <Name>{}</Name>\n        <Description></Description>\n        <Inertia>", escape(&a.name)).unwrap();
    for m in &a.masses {
        writeln!(
            w,
            "            <Point_Mass>\n                <Tag>{}</Tag>\n                <Mass>{:.6}</Mass>\n                <coordinates>{}</coordinates>\n            </Point_Mass>",
            escape(&m.name),
            m.mass,
            vec(m.position)
        )
        .unwrap();
    }
    writeln!(w, "        </Inertia>\n        <has_body>{}</has_body>", !a.bodies.is_empty()).unwrap();
    if let Some(b) = a.bodies.first() {
        body(w, b, &vec);
    }
    if a.bodies.len() > 1 {
        notes.push("bodies".into());
    }
    let (mut wings, mut tails, mut fins) = (0, 0, 0);
    for s in &a.surfaces {
        let fin = s.stations.iter().all(|t| (t.dihedral.abs() - 90.0).abs() < 1e-6);
        let kind = match s.role {
            _ if fin => ("FIN", &mut fins),
            SurfaceRole::Tail => ("ELEVATOR", &mut tails),
            _ if wings == 0 => ("MAINWING", &mut wings),
            _ => ("SECONDWING", &mut wings),
        };
        // one main wing, one second wing, one elevator and one fin is all there is
        *kind.1 += 1;
        if *kind.1 > if kind.0 == "SECONDWING" { 2 } else { 1 } {
            notes.push("surfaces".into());
            continue;
        }
        if !s.controls.is_empty() {
            notes.push("controls".into());
        }
        surface(w, s, kind.0, fin, foils, &vec);
    }
    o.push_str("    </Plane>\n</explane>\n");
    notes.sort();
    notes.dedup();
    (o, notes)
}

fn surface(w: &mut String, s: &Surface, kind: &str, fin: bool, foils: &[Foil], vec: &dyn Fn([f64; 3]) -> String) {
    writeln!(
        w,
        "        <wing>\n            <Name>{}</Name>\n            <Type>{kind}</Type>\n            <Description></Description>\n            <Position>{}</Position>\n            <Tilt_angle>{:.4}</Tilt_angle>\n            <Symetric>{}</Symetric>\n            <isFin>{fin}</isFin>\n            <isDoubleFin>{}</isDoubleFin>\n            <isSymFin>false</isSymFin>\n            <Inertia>\n                <Volume_Mass>{:.6}</Volume_Mass>\n            </Inertia>\n            <Sections>",
        escape(&s.name),
        vec(s.position),
        s.incidence,
        fin || s.mirrored,
        fin && s.mirrored,
        s.mass
    )
    .unwrap();
    let mesh = s.mesh.unwrap_or(Mesh { chordwise: 12, spanwise: 24 });
    let span = s.stations.last().map_or(1.0, |t| t.y) - s.stations[0].y;
    for (i, t) in s.stations.iter().enumerate() {
        let part = s.stations.get(i + 1).map_or(0.2, |n| (n.y - t.y) / span);
        let name = escape(foils.iter().find(|f| f.id == t.foil).map_or(&t.foil, |f| &f.name));
        let rows = [
            ("y_position", format!("{:.6}", t.y)),
            ("Chord", format!("{:.6}", t.chord)),
            ("xOffset", format!("{:.6}", t.offset)),
            ("Dihedral", format!("{:.4}", if fin { 0.0 } else { t.dihedral })),
            ("Twist", format!("{:.4}", t.twist)),
            ("x_number_of_panels", mesh.chordwise.to_string()),
            ("x_panel_distribution", "COSINE".into()),
            ("y_number_of_panels", ((mesh.spanwise as f64 * part).round() as u32).max(1).to_string()),
            ("y_panel_distribution", "UNIFORM".into()),
            ("Left_Side_FoilName", name.clone()),
            ("Right_Side_FoilName", name),
        ];
        w.push_str("                <Section>\n");
        for (tag, value) in rows {
            writeln!(w, "                    <{tag}>{value}</{tag}>").unwrap();
        }
        w.push_str("                </Section>\n");
    }
    w.push_str("            </Sections>\n        </wing>\n");
}

fn body(w: &mut String, b: &Body, vec: &dyn Fn([f64; 3]) -> String) {
    writeln!(
        w,
        "        <body>\n            <Name>{}</Name>\n            <Description></Description>\n            <Position>{}</Position>\n            <Type>NURBS</Type>\n            <x_degree>3</x_degree>\n            <hoop_degree>3</hoop_degree>\n            <x_panels>19</x_panels>\n            <hoop_panels>11</hoop_panels>\n            <Inertia>\n                <Volume_Mass>{:.6}</Volume_Mass>\n            </Inertia>",
        escape(&b.name),
        vec(b.position),
        b.mass
    )
    .unwrap();
    for s in &b.sections {
        writeln!(w, "            <frame>\n                <Position>{}</Position>", vec([s.x, 0.0, 0.0])).unwrap();
        for k in 0..7 {
            let (sin, cos) = (std::f64::consts::PI * k as f64 / 6.0).sin_cos();
            let p = |v: f64| v.signum() * v.abs().powf(2.0 / s.square);
            let y = if k % 6 == 0 { 0.0 } else { 0.5 * s.width * p(sin) };
            writeln!(w, "                <point>{}</point>", vec([s.x, y, s.z + 0.5 * s.height * p(cos)])).unwrap();
        }
        w.push_str("            </frame>\n");
    }
    w.push_str("        </body>\n");
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
