use formats::*;
use model::*;

fn glider() -> Project {
    project::open(include_str!("../../model/fixtures/glider.json")).unwrap()
}

#[test]
fn a_project_survives() {
    let p = glider();
    assert_eq!(project::open(&project::save(&p)).unwrap(), p);
    assert_eq!(open("glider.dwn", project::save(&p).as_bytes()).unwrap().project, Some(p));
}

#[test]
fn a_broken_project_says_where() {
    let mut p = glider();
    p.aircraft[0].surfaces[1].stations[1].foil = "gone".into();
    let e = project::open(&project::save(&p)).unwrap_err();
    assert_eq!(e, Error::Missing { at: "aircraft[0].surfaces[1].stations[1].foil".into(), id: "gone".into() });

    let mut p = glider();
    p.foils[1].id = p.foils[0].id.clone();
    assert!(matches!(project::check(&p), Err(Error::Twice { at, .. }) if at == "foils[1].id"));

    let text = project::save(&glider());
    assert_eq!(project::open("{}"), Err(Error::NotAProject));
    assert_eq!(project::open(&text.replace("\"version\":1", "\"version\":7")), Err(Error::Newer { version: 7 }));
    assert!(matches!(project::open(&text.replace("\"chord\":0.18", "\"chord\":\"x\"")), Err(Error::Syntax { detail, .. }) if detail.contains("expected f64")));
    assert!(matches!(project::open(&text[..200]), Err(Error::Syntax { .. })));
}

#[test]
fn a_section_file_becomes_a_foil() {
    let points = foil::naca::naca("2412").unwrap();
    let text = foil::write("", &points, foil::Layout::Selig);
    let o = open("C:\\foils\\My Section.dat", text.as_bytes()).unwrap();
    assert_eq!((o.foils[0].name.as_str(), o.foils[0].id.as_str()), ("My Section", "my-section"));
}

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} against {b}");
}

#[test]
fn a_plane_goes_through_xflr5_and_back() {
    let p = glider();
    let a = &p.aircraft[0];
    let (text, notes) = xflr5::write(a, &p.foils);
    assert_eq!(notes, ["controls"]);
    let o = open("glider.xml", text.as_bytes()).unwrap();
    let b = &o.aircraft[0];
    // names with a code come back as sections, the edited tip does so too: XFLR5 keeps names only
    assert!(o.missing.is_empty(), "{:?}", o.missing);
    assert_eq!(b.masses, a.masses.iter().zip(&b.masses).map(|(m, n)| Mass { id: n.id.clone(), ..m.clone() }).collect::<Vec<_>>());
    for (s, t) in a.surfaces.iter().zip(&b.surfaces) {
        assert_eq!((s.role, s.mirrored, &s.name), (t.role, t.mirrored, &t.name));
        near(s.mass, t.mass, 1e-6);
        near(s.incidence, t.incidence, 1e-4);
        for (p, q) in s.stations.iter().zip(&t.stations) {
            for (u, v) in [(p.y, q.y), (p.chord, q.chord), (p.offset, q.offset), (p.dihedral, q.dihedral), (p.twist, q.twist)] {
                near(u, v, 1e-4);
            }
        }
    }
    let (b0, b1) = (&a.bodies[0], &b.bodies[0]);
    for (s, t) in b0.sections.iter().zip(&b1.sections) {
        near(b0.position[0] + s.x, b1.position[0] + t.x, 1e-5);
        near(b0.position[2] + s.z, b1.position[2] + t.z, 1e-5);
        near(s.width, t.width, 1e-5);
        near(s.height, t.height, 1e-5);
        near(s.square, t.square, 0.051);
    }
}

const UNITS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE explane>
<explane version="1.0">
  <Units><length_unit_to_meter>0.0254</length_unit_to_meter><mass_unit_to_kg>0.001</mass_unit_to_kg></Units>
  <Plane>
    <Name>Twin &amp; fin</Name>
    <Inertia><Point_Mass><Tag>Motor</Tag><Mass>230</Mass><coordinates> -10, 0, 1</coordinates></Point_Mass></Inertia>
    <wing>
      <Name>Main</Name><Type>MAINWING</Type><Position>0, 0, 0</Position><Tilt_angle>1.5</Tilt_angle><Symetric>True</Symetric>
      <Sections>
        <Section><y_position>0</y_position><Chord>10</Chord><Right_Side_FoilName>ag13</Right_Side_FoilName><Left_Side_FoilName>ag13</Left_Side_FoilName></Section>
        <Section><y_position>50</y_position><Chord>5</Chord><xOffset>2</xOffset><Right_Side_FoilName>NACA 2412</Right_Side_FoilName><Left_Side_FoilName>NACA 2412</Left_Side_FoilName></Section>
      </Sections>
    </wing>
    <wing>
      <Name>Fin</Name><Type>FIN</Type><Position>30, 5, 0</Position><isFin>true</isFin><isDoubleFin>true</isDoubleFin><Symetric>true</Symetric>
      <Sections>
        <Section><y_position>0</y_position><Chord>6</Chord><Right_Side_FoilName>NACA 0009</Right_Side_FoilName><Left_Side_FoilName>NACA 0009</Left_Side_FoilName></Section>
        <Section><y_position>8</y_position><Chord>4</Chord><Right_Side_FoilName>NACA 0009</Right_Side_FoilName><Left_Side_FoilName>NACA 0009</Left_Side_FoilName></Section>
      </Sections>
    </wing>
  </Plane>
</explane>"#;

#[test]
fn inches_grams_and_a_double_fin() {
    let o = open("a.xml", UNITS.as_bytes()).unwrap();
    let a = &o.aircraft[0];
    assert_eq!(a.name, "Twin & fin");
    assert_eq!(o.missing, ["ag13"]);
    assert_eq!(a.surfaces[0].stations[0].foil, "ag13");
    assert_eq!(o.foils.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["NACA 2412", "NACA 0009"]);
    near(a.surfaces[0].stations[1].y, 1.27, 1e-9);
    near(a.masses[0].mass, 0.23, 1e-9);
    near(a.masses[0].position[0], -0.254, 1e-9);
    let fin = &a.surfaces[1];
    assert!(fin.mirrored && fin.role == SurfaceRole::Fin && fin.stations[0].dihedral == 90.0);
    near(fin.position[1], 0.127, 1e-9);
    assert_eq!(open("b.xml", b"<svg/>").unwrap_err(), Error::NoPlane);
    assert!(matches!(open("b.xml", b"<explane>\n<Plane>\n</explane>").unwrap_err(), Error::Xml { line: 3, .. }));
}

#[test]
fn an_stl_is_a_closed_solid() {
    let p = glider();
    let parts = lift::geometry(&p.aircraft[0], &p.foils).unwrap().parts(1);
    let bytes = stl::write(&parts);
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 84 + 50 * count);
    let f = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as f64;
    let mut volume = 0.0;
    let mut sum = [0.0; 3];
    for t in 0..count {
        let v: [[f64; 3]; 4] = std::array::from_fn(|k| std::array::from_fn(|c| f(84 + 50 * t + 12 * k + 4 * c)));
        let [n, a, b, c] = v;
        let cross = |u: [f64; 3], w: [f64; 3]| [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let (u, w) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
        let area = cross(u, w);
        let bc = cross(b, c);
        volume += (a[0] * bc[0] + a[1] * bc[1] + a[2] * bc[2]) / 6.0;
        assert!((0..3).map(|k| n[k] * area[k]).sum::<f64>() >= 0.0);
        (0..3).for_each(|k| sum[k] += area[k]);
    }
    println!("{count} triangles, {volume:.0} mm3");
    let solids: f64 = lift::geometry(&p.aircraft[0], &p.foils).unwrap().solids().iter().map(|s| s.volume).sum();
    near(volume / 1e9 / solids, 1.0, 0.03);
    assert!(sum.iter().all(|s| s.abs() < 1.0), "{sum:?}");
}

#[test]
fn a_polar_reads_back() {
    let row = polar::Row { alpha: -2.5, cl: -0.0312, cd: 0.01234, cdp: 0.00432, cm: -0.0511, xtr: [0.8123, 0.4021] };
    let t = polar::Table { foil: "NACA 2412".into(), reynolds: 2e5, mach: 0.0, ncrit: 9.0, trip: [1.0, 0.3], rows: vec![row, polar::Row { alpha: 0.0, ..row }] };
    assert_eq!(polar::read(&polar::write(&t)), Some(t));
    // from XFOIL 6.99
    let x = "\n       XFOIL         Version 6.99\n  \n Calculated polar for: NACA 0012\n  \n 1 1 Reynolds number fixed          Mach number fixed         \n  \n xtrf =   1.000 (top)        1.000 (bottom)  \n Mach =   0.000     Re =     1.000 e 6     Ncrit =   9.000\n  \n   alpha    CL        CD       CDp       CM     Top_Xtr  Bot_Xtr\n  ------ -------- --------- --------- -------- -------- --------\n   0.000   0.0000   0.00540   0.00103   0.0000   0.6870   0.6870\n";
    let t = polar::read(x).unwrap();
    assert_eq!((t.reynolds, t.rows.len(), t.rows[0].cd), (1e6, 1, 0.0054));
}

#[test]
fn avl_gets_every_section_and_control() {
    let p = glider();
    let text = avl::write(&p.aircraft[0], &p.foils, Some([0.05, 0.0, 0.0])).unwrap();
    assert_eq!(text.matches("SURFACE").count(), 3);
    assert_eq!(text.matches("YDUPLICATE").count(), 2);
    // the aileron ends between two stations
    assert_eq!(text.matches("SECTION").count(), 4 + 2 + 2);
    assert!(text.contains("aileron -1.0 0.7500  0. 0. 0.  -1.0"));
    assert!(text.contains("elevator 1.0 0.6500  0. 0. 0.  1.0"));
}
