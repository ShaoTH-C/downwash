//! Input file of AVL 3.40, after its avl_doc.txt.

use lift::{Profile, V3, geometry};
use model::{Aircraft, Foil};
use std::fmt::Write;

pub fn write(a: &Aircraft, foils: &[Foil], about: Option<V3>) -> Result<String, lift::Error> {
    let g = geometry(a, foils)?;
    let r = &g.reference;
    let at = about.unwrap_or(r.at);
    let mut o = String::new();
    let w = &mut o;
    writeln!(w, "{}\n# Mach\n0.0\n# iYsym iZsym Zsym\n0 0 0.0", a.name).unwrap();
    writeln!(w, "# Sref Cref Bref\n{:.6} {:.6} {:.6}\n# Xref Yref Zref\n{:.6} {:.6} {:.6}", r.area, r.mac, r.span, at[0], at[1], at[2]).unwrap();
    for (sheet, surface) in g.sheets.iter().zip(&a.surfaces) {
        let mesh = sheet.mesh.unwrap_or(model::Mesh { chordwise: 10, spanwise: 24 });
        writeln!(w, "#\nSURFACE\n{}\n# Nchord Cspace\n{} 1.0", surface.name, mesh.chordwise).unwrap();
        if sheet.mirrored {
            w.push_str("YDUPLICATE\n0.0\n");
        }
        // a control starts and ends at a section
        let mut cuts: Vec<f64> = sheet.ribs.iter().map(|r| r.s).chain(sheet.flaps.iter().flat_map(|f| [f.from, f.to])).collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|b, a| *b - *a < 1e-6 * sheet.length());
        let incidence = (-sheet.aft[2]).asin();
        for (i, &s) in cuts.iter().enumerate() {
            let (panel, t) = sheet.locate(s);
            let nose = sheet.point(panel, t, 0.0, |_, _| 0.0);
            let twist = sheet.ribs[panel].twist * (1.0 - t) + sheet.ribs[panel + 1].twist * t;
            let next = cuts.get(i + 1).map_or(0.0, |n| (n - s) / sheet.length());
            let strips = ((mesh.spanwise as f64 * next).round() as u32).max(1);
            writeln!(
                w,
                "SECTION\n# Xle Yle Zle Chord Ainc Nspan Sspace\n{:.6} {:.6} {:.6} {:.6} {:.5} {strips} 0.0\nAIRFOIL",
                nose[0],
                nose[1],
                nose[2],
                sheet.chord(panel, t),
                (incidence + twist).to_degrees()
            )
            .unwrap();
            let (a, b) = (&sheet.ribs[panel].profile, &sheet.ribs[panel + 1].profile);
            const N: i32 = 30;
            for k in -N..=N {
                let x = 0.5 * (1.0 - (std::f64::consts::PI * k as f64 / N as f64).cos());
                let side = if k < 0 { Profile::upper } else { Profile::lower };
                writeln!(w, "{x:.6} {:.6}", side(a, x) * (1.0 - t) + side(b, x) * t).unwrap();
            }
            for f in sheet.flaps.iter().filter(|f| s > f.from - 1e-9 && s < f.to + 1e-9) {
                writeln!(w, "CONTROL\n{} {:.1} {:.4}  0. 0. 0.  {:.1}", f.id.replace(' ', "_"), f.sense[0], f.hinge, f.sense[1] / f.sense[0]).unwrap();
            }
        }
    }
    Ok(o)
}
