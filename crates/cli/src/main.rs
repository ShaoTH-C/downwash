use args::{Args, USAGE, steps};
use formats::{Format, Opened, project};
use lift::{Case, Need};
use model::{Aircraft, Foil, FoilBase, PolarMode, Project, Range, Study};
use motion::{Setup, level, linearise, trim_speed};
use serde::Serialize;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use viscous::{Op, Polar, PolarSet, Sweep};

mod args;

enum Error {
    Usage(String),
    File(String, std::io::Error),
    /// code and values, as the page gets them
    Data(Value),
}

impl From<String> for Error {
    fn from(s: String) -> Error {
        Error::Usage(s)
    }
}

fn data<E: Serialize>(e: E) -> Error {
    Error::Data(json!(e))
}

type Answer = Result<String, Error>;

fn main() -> ExitCode {
    if std::env::args().skip(1).any(|a| a == "--help" || a == "-h") {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let run = || {
        let mut a = Args::new(std::env::args().skip(1))?;
        let command = if a.words.is_empty() { String::new() } else { a.words.remove(0) };
        match (command.as_str(), a.words.len()) {
            ("foil", 1) => section(&a),
            ("polar", 1) => polar(&a),
            ("modes", 1) => modes(&a),
            ("convert", 2) => convert(&a),
            _ => Err(Error::Usage(String::new())),
        }
    };
    match run() {
        Ok(text) => {
            // a closed pipe is no failure
            let _ = std::io::stdout().write_all(text.as_bytes());
            ExitCode::SUCCESS
        }
        Err(Error::Usage(what)) => {
            eprintln!("{what}\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Error::File(name, e)) => {
            eprintln!("{name}: {e}");
            ExitCode::FAILURE
        }
        Err(Error::Data(v)) => {
            eprintln!("{v}");
            ExitCode::FAILURE
        }
    }
}

fn open(file: &str) -> Result<Opened, Error> {
    let bytes = std::fs::read(file).map_err(|e| Error::File(file.into(), e))?;
    formats::open(file, &bytes).map_err(data)
}

fn open_project(file: &str) -> Result<Project, Error> {
    open(file)?.project.ok_or_else(|| data(formats::Error::NotAProject))
}

fn missing(at: &str, id: &str) -> Error {
    data(formats::Error::Missing { at: at.into(), id: id.into() })
}

fn section(a: &Args) -> Answer {
    let file = &a.words[0];
    let code = file.to_lowercase().replace("naca", "").replace(' ', "");
    let foils = if !Path::new(file).exists() && foil::naca::naca(&code).is_ok() {
        vec![Foil { id: code.clone(), name: format!("NACA {code}"), base: FoilBase::Naca { code }, edits: vec![] }]
    } else {
        let o = open(file)?;
        o.project.map_or(o.foils, |p| p.foils)
    };
    let id = a.get("foil");
    let f = foils.iter().find(|f| id.is_none_or(|id| f.id == id || f.name == id)).ok_or_else(|| missing("foils", id.unwrap_or("")))?;
    let shape = foil::build(f, &foils).map_err(data)?;
    let alpha = steps(a.range("alpha", Range { from: -4.0, to: 12.0, step: 0.5 })?);
    let trip = match a.list("trip")?.as_deref() {
        None => [1.0, 1.0],
        Some(&[both]) => [both, both],
        Some(&[top, bottom]) => [top, bottom],
        _ => return Err(Error::Usage("--trip".into())),
    };
    let mut out = String::new();
    let mut all = Vec::new();
    for reynolds in a.list("re")?.unwrap_or(vec![2e5]) {
        let op = Op { reynolds, mach: a.number("mach", 0.0)?, ncrit: a.number("ncrit", 9.0)?, trip };
        if !(reynolds > 0.0 && op.mach < 0.7 && op.mach >= 0.0) {
            return Err(Error::Usage(format!("--re {reynolds} --mach {}", op.mach)));
        }
        let points = if a.has("fast") { viscous::estimate(&shape, &op, &alpha) } else { solve(&shape, &op, &alpha) };
        // the points that did not converge are missing
        if a.has("json") {
            all.push(json!({ "foil": f.name, "reynolds": reynolds, "mach": op.mach, "ncrit": op.ncrit, "trip": trip, "estimated": a.has("fast"), "points": points }));
            continue;
        }
        let rows = points.iter().filter(|p| p.ok).map(|p| formats::polar::Row { alpha: p.alpha, cl: p.cl, cd: p.cd, cdp: p.cdp, cm: p.cm, xtr: p.xtr });
        out += &formats::polar::write(&formats::polar::Table {
            foil: f.name.clone(),
            reynolds,
            mach: op.mach,
            ncrit: op.ncrit,
            trip,
            rows: rows.collect(),
        });
    }
    Ok(if a.has("json") { format!("{}\n", json!(all)) } else { out })
}

fn solve(shape: &foil::Shape, op: &Op, alpha: &[f64]) -> Vec<viscous::Point> {
    let mut points: Vec<_> = Sweep::new(shape, op, alpha).collect();
    points.sort_by(|a, b| a.alpha.total_cmp(&b.alpha));
    points
}

/// Solved polars for everything that the study looks up.
fn solved(case: &Case, needs: &[Need], ncrit: f64) -> PolarSet {
    let ribs: Vec<_> = case.geometry.sheets.iter().flat_map(|s| &s.ribs).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some(n) = needs.get(next.fetch_add(1, Relaxed)) {
            let Some(rib) = ribs.iter().find(|r| r.foil == n.foil) else { continue };
            let op = Op { reynolds: n.reynolds, mach: 0.0, ncrit, trip: [1.0; 2] };
            let points = solve(&rib.profile.shape, &op, &steps(n.alpha));
            done.push((rib.profile.key, Polar { reynolds: n.reynolds, mach: 0.0, ncrit, estimated: false, points }));
        }
        done
    };
    let mut set = case.polars(ncrit);
    std::thread::scope(|s| {
        let threads: Vec<_> = (0..std::thread::available_parallelism().map_or(1, |n| n.get().min(8))).map(|_| s.spawn(work)).collect();
        for (key, polar) in threads.into_iter().flat_map(|t| t.join().unwrap()) {
            if polar.points.iter().any(|p| p.ok) {
                set.insert(key, polar);
            }
        }
    });
    set
}

/// The study of that name or id, or the first of its kind.
fn study<'a>(p: &'a Project, a: &Args, kind: fn(&Study) -> Option<(&String, &String)>) -> Result<(&'a Study, &'a Aircraft), Error> {
    let name = a.get("study");
    let wanted = |s: &&Study| kind(s).is_some_and(|(n, _)| name.is_none_or(|w| w == n || w == project::study_id(s)));
    let s = p.studies.iter().find(wanted).ok_or_else(|| missing("studies", name.unwrap_or("")))?;
    let id = kind(s).unwrap().1;
    let plane = p.aircraft.iter().find(|a| &a.id == id).ok_or_else(|| missing("aircraft", id))?;
    Ok((s, plane))
}

fn polar(a: &Args) -> Answer {
    let p = open_project(&a.words[0])?;
    let (s, plane) = study(&p, a, |s| if let Study::Polar { name, aircraft, .. } = s { Some((name, aircraft)) } else { None })?;
    let &Study::Polar { ref name, mode, speed, alpha, beta, viscous, ncrit, air, method, .. } = s else { unreachable!() };
    let case = Case::with(plane, &p.foils, method).map_err(data)?;
    let set = match (viscous, a.has("fast")) {
        (false, _) => None,
        (_, true) => Some(case.polars(ncrit)),
        _ => {
            // the lattice is good enough to say which polars are looked up
            let needs = Case::new(plane, &p.foils).map_err(data)?.needs(mode, alpha, beta.to_radians(), speed, air, ncrit);
            Some(solved(&case, &needs, ncrit))
        }
    };
    let mut out = format!("{} {}\n{:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>7} {:>8}\n", plane.name, name, "alpha", "V", "CL", "CD", "CDi", "CDv", "Cm", "CL/CD", "elevator");
    let mut all = Vec::new();
    for x in steps(alpha) {
        let q = case.point(mode, x.to_radians(), beta.to_radians(), speed, air, set.as_ref());
        let c = &q.solution.coefficients;
        let controls: serde_json::Map<_, _> = case.lattice.controls().iter().zip(&q.condition.controls).map(|(i, v)| (i.id.clone(), json!(v.to_degrees()))).collect();
        if a.has("json") {
            let mut row = json!(c);
            row["alpha"] = json!(x);
            row["speed"] = json!(q.condition.speed);
            row["controls"] = json!(controls);
            row["note"] = json!(q.note);
            all.push(row);
            continue;
        }
        let elevator = case.lattice.controls().iter().zip(&q.condition.controls).find(|(i, _)| i.role == model::ControlRole::Elevator);
        let elevator = elevator.map_or("-".into(), |(_, v)| format!("{:.2}", v.to_degrees()));
        write!(
            out,
            "{x:8.2} {:8.3} {:8.4} {:8.5} {:8.5} {:8.5} {:8.4} {:7.2} {elevator:>8}",
            q.condition.speed,
            c.lift,
            c.drag,
            c.induced,
            c.viscous,
            c.pitch,
            c.lift / c.drag
        )
        .unwrap();
        out += &q.note.map_or("\n".into(), |n| format!("  {}\n", json!(n).as_str().unwrap_or("")));
    }
    Ok(if a.has("json") { format!("{}\n", json!({ "aircraft": plane.name, "study": name, "points": all })) } else { out })
}

fn modes(a: &Args) -> Answer {
    const NCRIT: f64 = 9.0;
    let p = open_project(&a.words[0])?;
    let (s, plane) = study(&p, a, |s| if let Study::Modes { name, aircraft, .. } = s { Some((name, aircraft)) } else { None })?;
    let &Study::Modes { ref name, speed, air, .. } = s else { unreachable!() };
    let steady = Case::new(plane, &p.foils).map_err(data)?;
    let set = if a.has("fast") {
        steady.polars(NCRIT)
    } else {
        let wide = Range { from: -4.0, to: 14.0, step: 0.5 };
        solved(&steady, &steady.needs(PolarMode::Speed, wide, 0.0, speed, air, NCRIT), NCRIT)
    };
    let case = Setup::new(plane, &p.foils, air, Some(Rc::new(set))).map_err(data)?.case;
    let trim = trim_speed(&case, speed).map_err(data)?;
    let found = linearise(&case, &trim).modes();
    let (v, alpha, path) = (trim.point.speed, trim.point.alpha.to_degrees(), trim.path.to_degrees());
    let elevator = trim.elevator.map(f64::to_degrees);
    if a.has("json") {
        let list: Vec<Value> = found
            .iter()
            .map(|m| json!({ "name": m.name, "re": m.value.re, "im": m.value.im, "wn": m.wn, "zeta": m.zeta, "period": m.period, "half": m.half, "level": level(m) }))
            .collect();
        let trim = json!({ "speed": v, "alpha": alpha, "elevator": elevator, "gamma": path });
        return Ok(format!("{}\n", json!({ "aircraft": plane.name, "study": name, "trim": trim, "modes": list })));
    }
    let mut out = format!("{} {}\nV {v:.3}  alpha {alpha:.3}  gamma {path:.3}", plane.name, name);
    out += &elevator.map_or("\n".into(), |e| format!("  elevator {e:.3}\n"));
    writeln!(out, "{:<12} {:>9} {:>9} {:>8} {:>7} {:>8} {:>8} {:>5}", "mode", "re", "im", "wn", "zeta", "period", "t half", "level").unwrap();
    for m in &found {
        let period = if m.period.is_finite() { format!("{:.3}", m.period) } else { "-".into() };
        let grade = level(m).map_or("-".into(), |l| l.to_string());
        let label = json!(m.name);
        writeln!(
            out,
            "{:<12} {:9.4} {:9.4} {:8.4} {:7.3} {period:>8} {:8.3} {grade:>5}",
            label.as_str().unwrap_or(""),
            m.value.re,
            m.value.im,
            m.wn,
            m.zeta,
            m.half
        )
        .unwrap();
    }
    Ok(out)
}

fn convert(a: &Args) -> Answer {
    let (from, to) = (&a.words[0], &a.words[1]);
    let ending = Path::new(to).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let format = match ending.as_str() {
        "dwn" => Format::Project,
        "xml" => Format::Xflr5,
        "avl" => Format::Avl,
        "stl" => Format::Stl,
        "dat" => Format::Selig,
        _ => return Err(Error::Usage(to.clone())),
    };
    let mut o = open(from)?;
    let mut notes = std::mem::take(&mut o.notes);
    let p = match o.project {
        Some(p) => p,
        None => {
            for name in std::mem::take(&mut o.missing) {
                let f = beside(&name, a.get("foils").map(Path::new), Path::new(from))?;
                o.foils.push(f);
            }
            let name = o.aircraft.first().map(|a| &a.name).or(o.foils.first().map(|f| &f.name)).cloned().unwrap_or_default();
            Project { name, foils: o.foils, aircraft: o.aircraft, ..Default::default() }
        }
    };
    project::check(&p).map_err(data)?;
    let s = formats::save(&p, a.get("what").unwrap_or(""), format).map_err(data)?;
    std::fs::write(to, &s.bytes).map_err(|e| Error::File(to.clone(), e))?;
    notes.extend(s.notes);
    Ok(if a.has("json") { format!("{}\n", json!({ "notes": notes })) } else { notes.iter().map(|n| format!("{n}\n")).collect() })
}

/// The section `name` in `dir` or next to the aircraft. XFLR5 names a section after the title in its file, others after the file.
fn beside(name: &str, dir: Option<&Path>, aircraft: &Path) -> Result<Foil, Error> {
    let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let dir = dir.unwrap_or(aircraft.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")));
    let list = std::fs::read_dir(dir).map_err(|e| Error::File(dir.display().to_string(), e))?;
    let files: Vec<_> = list.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dat"))).collect();
    let titled = |p: &Path| std::fs::read(p).is_ok_and(|b| String::from_utf8_lossy(&b).lines().next().is_some_and(|l| plain(l) == plain(name)));
    let named = |p: &Path| p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| plain(s) == plain(name));
    let path = files.iter().find(|p| named(p)).or_else(|| files.iter().find(|p| titled(p))).ok_or_else(|| missing("foils", name))?;
    let f = open(&path.display().to_string())?.foils.into_iter().next().ok_or_else(|| missing("foils", name))?;
    Ok(Foil { id: name.into(), name: name.into(), ..f })
}
