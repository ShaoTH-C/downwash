use crate::Error;
use model::{Aircraft, FoilBase, Project, Study, Subject};
use std::collections::HashSet;

pub const FORMAT: &str = "downwash";
pub const VERSION: u32 = 1;

pub fn open(text: &str) -> Result<Project, Error> {
    #[derive(serde::Deserialize)]
    struct Head {
        #[serde(default)]
        format: String,
        #[serde(default)]
        version: u32,
    }
    let syntax = |e: serde_json::Error| {
        let detail = e.to_string();
        let detail = detail.rsplit_once(" at line ").map_or(detail.as_str(), |(d, _)| d).to_string();
        Error::Syntax { line: e.line(), column: e.column(), detail }
    };
    let head: Head = serde_json::from_str(text).map_err(syntax)?;
    if head.format != FORMAT {
        return Err(Error::NotAProject);
    }
    if head.version > VERSION {
        return Err(Error::Newer { version: head.version });
    }
    let p: Project = serde_json::from_str(text).map_err(syntax)?;
    check(&p)?;
    Ok(p)
}

pub fn save(p: &Project) -> String {
    let p = Project { format: FORMAT.into(), version: VERSION, ..p.clone() };
    serde_json::to_string(&p).expect("plain data")
}

pub fn check(p: &Project) -> Result<(), Error> {
    let foils = ids("foils", p.foils.iter().map(|f| &f.id))?;
    for (i, f) in p.foils.iter().enumerate() {
        if let FoilBase::Blend { a, b, .. } = &f.base {
            known(&foils, a, || format!("foils[{i}].base.a"))?;
            known(&foils, b, || format!("foils[{i}].base.b"))?;
        }
    }
    let aircraft = ids("aircraft", p.aircraft.iter().map(|a| &a.id))?;
    for (i, a) in p.aircraft.iter().enumerate() {
        parts(a, &foils, &format!("aircraft[{i}]"))?;
    }
    ids("studies", p.studies.iter().map(study_id))?;
    for (i, s) in p.studies.iter().enumerate() {
        let (set, id, field) = match s {
            Study::Section { foil, .. } => (&foils, foil, "foil"),
            Study::Polar { aircraft: a, .. } | Study::Modes { aircraft: a, .. } | Study::Flight { aircraft: a, .. } | Study::Motion { aircraft: a, .. } => (&aircraft, a, "aircraft"),
            Study::Tunnel { subject: Subject::Aircraft { id }, .. } => (&aircraft, id, "subject.id"),
            Study::Tunnel { subject: Subject::Section { id, .. }, .. } => (&foils, id, "subject.id"),
        };
        known(set, id, || format!("studies[{i}].{field}"))?;
    }
    Ok(())
}

fn parts(a: &Aircraft, foils: &HashSet<&str>, at: &str) -> Result<(), Error> {
    ids(&format!("{at}.surfaces"), a.surfaces.iter().map(|s| &s.id))?;
    ids(&format!("{at}.bodies"), a.bodies.iter().map(|b| &b.id))?;
    ids(&format!("{at}.masses"), a.masses.iter().map(|m| &m.id))?;
    ids(&format!("{at}.controls"), a.surfaces.iter().flat_map(|s| &s.controls).map(|c| &c.id))?;
    for (i, s) in a.surfaces.iter().enumerate() {
        for (k, st) in s.stations.iter().enumerate() {
            known(foils, &st.foil, || format!("{at}.surfaces[{i}].stations[{k}].foil"))?;
        }
    }
    Ok(())
}

pub fn study_id(s: &Study) -> &String {
    match s {
        Study::Section { id, .. } | Study::Polar { id, .. } | Study::Modes { id, .. } => id,
        Study::Flight { id, .. } | Study::Motion { id, .. } | Study::Tunnel { id, .. } => id,
    }
}

fn ids<'a>(at: &str, list: impl Iterator<Item = &'a String>) -> Result<HashSet<&'a str>, Error> {
    let mut seen = HashSet::new();
    for (i, id) in list.enumerate() {
        if !seen.insert(id.as_str()) {
            return Err(Error::Twice { at: format!("{at}[{i}].id"), id: id.clone() });
        }
    }
    Ok(seen)
}

fn known(set: &HashSet<&str>, id: &str, at: impl Fn() -> String) -> Result<(), Error> {
    if set.contains(id) { Ok(()) } else { Err(Error::Missing { at: at(), id: id.into() }) }
}
