//! Turns a folder of coordinate files into the library of the page: library DAT_FOLDER OUT_FOLDER

use foil::{Shape, fit, read};
use serde_json::json;
use std::collections::HashSet;
use std::path::Path;

fn family(id: &str) -> &'static str {
    let digit = |prefix: &str| id.strip_prefix(prefix).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    if id.starts_with("naca") || id.starts_with("n6") || digit("n") {
        "NACA"
    } else if digit("e") || id.starts_with("ea") || id.starts_with("eppler") {
        "Eppler"
    } else if digit("sd") {
        "Selig-Donovan"
    } else if digit("sg") {
        "Selig-Giguere"
    } else if digit("s") || id.starts_with("sa7") {
        "Selig"
    } else if id.starts_with("fx") {
        "Wortmann"
    } else if id.starts_with("goe") {
        "Goettingen"
    } else if id.starts_with("ag") || digit("dae") {
        "Drela"
    } else if id.starts_with("mh") {
        "Hepperle"
    } else if id.starts_with("hq") {
        "Quabeck"
    } else if id.starts_with("rg") {
        "Girsberger"
    } else if id.starts_with("clark") {
        "Clark"
    } else if id.starts_with("raf") {
        "RAF"
    } else if id.starts_with("nasa") || id.starts_with("ls") || id.starts_with("ms") || id.starts_with("sc") || id.starts_with("nlf") || id.starts_with("whitcomb") {
        "NASA"
    } else if id.starts_with("usa") {
        "USA"
    } else {
        ""
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (from, to) = (args.next().expect("folder of .dat files"), args.next().expect("output folder"));
    let mut files: Vec<_> = std::fs::read_dir(from).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "dat")).collect();
    files.sort_by_key(|p| p.file_stem().unwrap().to_string_lossy().to_lowercase());

    let round = |v: f64, d: f64| (v * d).round() / d;
    let (mut all, mut index, mut seen) = (vec![], vec![], HashSet::new());
    let mut shapes: Vec<(String, Shape)> = vec![];
    let (mut same, mut failed, mut changed) = (0, 0, 0);
    for path in &files {
        let id = path.file_stem().unwrap().to_string_lossy().to_lowercase().replace([' ', '(', ')'], "");
        let r = match read(&String::from_utf8_lossy(&std::fs::read(path).unwrap())) {
            Ok(r) => r,
            Err(e) => {
                failed += 1;
                println!("{id}: {}", serde_json::to_string(&e).unwrap());
                continue;
            }
        };
        let notes: Vec<_> = r.notes.iter().filter(|n| !["deduped", "reversed"].contains(&n.as_str())).collect();
        if !notes.is_empty() {
            if !notes.iter().all(|n| *n == "rotated") {
                println!("{id}: {notes:?}");
            }
            changed += 1;
        }
        let points: Vec<[f64; 2]> = r.points.iter().map(|p| p.map(|v| round(v, 1e5))).collect();
        let s = Shape::new(points);
        if !seen.insert(s.key()) {
            same += 1;
            continue;
        }
        let m = s.measures();
        if !(0.005..0.6).contains(&m.thickness[0]) || m.camber[0].abs() > 0.3 || !m.nose_radius.is_finite() {
            println!("{id}: odd {m:?}");
        }
        let name = if r.name.is_empty() { id.to_uppercase() } else { r.name.split_whitespace().collect::<Vec<_>>().join(" ") };
        let (t, c) = (m.thickness.map(|v| round(v, 1e4)), m.camber.map(|v| round(v, 1e4)));
        index.push(json!([id, name, family(&id), round(t[0], 1e3), round(t[1], 1e2), round(c[0], 1e3), round(c[1], 1e2)]));
        let flat: Vec<i64> = s.points.iter().flatten().map(|v| (v * 1e5).round() as i64).collect();
        shapes.push((id.clone(), s));
        all.push(json!({ "id": id, "name": name, "family": family(&id), "thickness": t[0], "camber": c[0], "points": flat }));
    }
    let to = Path::new(&to);
    std::fs::write(to.join("all.json"), serde_json::to_string(&all).unwrap()).unwrap();
    std::fs::write(to.join("index.json"), serde_json::to_string(&index).unwrap()).unwrap();

    let off = |part: &[(String, Shape)]| part.iter().map(|(id, s)| (s.distance(&Shape::from_controls(&fit(s, 12))), id.clone())).collect::<Vec<_>>();
    let mut worst: Vec<(f64, String)> =
        std::thread::scope(|t| shapes.chunks(shapes.len() / 4 + 1).map(|c| t.spawn(move || off(c))).collect::<Vec<_>>().into_iter().flat_map(|h| h.join().unwrap()).collect());
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    let over = worst.iter().filter(|w| w.0 > 2e-4).count();
    println!("{} files, {} sections, {same} the same as another one, {failed} not read, {changed} moved onto their chord", files.len(), all.len());
    println!("12 control points per side: {over} sections off by more than 2e-4, median {:.1e}", worst[worst.len() / 2].0);
    let hard: Vec<&Shape> = shapes.iter().filter(|(id, _)| worst[..over].iter().any(|w| w.1 == *id)).map(|(_, s)| s).collect();
    for n in [16] {
        let still = |part: &[&Shape]| part.iter().filter(|s| s.distance(&Shape::from_controls(&fit(s, n))) > 2e-4).count();
        let left: usize = std::thread::scope(|t| hard.chunks(hard.len() / 4 + 1).map(|c| t.spawn(move || still(c))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).sum());
        println!("{n} for those: {left}");
    }
    for (d, id) in worst.iter().take(40) {
        print!("{id} {d:.1e}  ");
    }
    println!();
}
