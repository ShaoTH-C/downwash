use model::{Aircraft, Foil, Project};
use serde::{Deserialize, Serialize};

pub mod avl;
pub mod polar;
pub mod project;
pub mod stl;
pub mod xflr5;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "code", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Error {
    Syntax { line: usize, column: usize, detail: String },
    NotAProject,
    Newer { version: u32 },
    Missing { at: String, id: String },
    Twice { at: String, id: String },
    Xml { line: u32, detail: String },
    NoPlane,
    #[serde(untagged)]
    Foil(foil::Error),
    #[serde(untagged)]
    Aircraft(lift::Error),
}

impl From<lift::Error> for Error {
    fn from(e: lift::Error) -> Error {
        Error::Aircraft(e)
    }
}

impl From<foil::Error> for Error {
    fn from(e: foil::Error) -> Error {
        Error::Foil(e)
    }
}

#[derive(Debug, Default)]
pub struct Opened {
    pub project: Option<Project>,
    pub aircraft: Vec<Aircraft>,
    pub foils: Vec<Foil>,
    /// sections the aircraft names without bringing them along. Stations carry the name as their id.
    pub missing: Vec<String>,
    pub notes: Vec<String>,
}

pub fn open(file: &str, bytes: &[u8]) -> Result<Opened, Error> {
    let text = String::from_utf8_lossy(bytes);
    let start = text.trim_start_matches('\u{feff}').trim_start();
    if start.starts_with('{') {
        return Ok(Opened { project: Some(project::open(start)?), ..Default::default() });
    }
    if start.starts_with('<') {
        return xflr5::read(start);
    }
    let r = foil::read(&text)?;
    let stem = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let stem = stem.rsplit_once('.').map_or(stem, |(s, _)| s);
    let name = if r.name.is_empty() { stem.to_string() } else { r.name };
    let base = model::FoilBase::Points { points: r.points, file: Some(file.to_string()) };
    let foil = Foil { id: slug(&name, "foil", &[]), name, base, edits: vec![] };
    Ok(Opened { foils: vec![foil], notes: r.notes, ..Default::default() })
}

pub fn slug(name: &str, or: &str, taken: &[String]) -> String {
    let mut s = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-');
    let s = if s.is_empty() { or } else { s };
    let free = |s: &String| !taken.contains(s);
    std::iter::once(s.to_string()).chain((2..).map(|k| format!("{s}-{k}"))).find(free).unwrap()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Project,
    Xflr5,
    Avl,
    Stl,
    Selig,
    Lednicer,
}

pub struct Saved {
    pub bytes: Vec<u8>,
    pub notes: Vec<String>,
}

fn pick<'a, T>(list: &'a [T], at: &str, what: &str, id: impl Fn(&T) -> &String) -> Result<&'a T, Error> {
    let found = if what.is_empty() { list.first() } else { list.iter().find(|x| id(x) == what) };
    found.ok_or_else(|| Error::Missing { at: at.into(), id: what.into() })
}

pub fn save(p: &Project, what: &str, format: Format) -> Result<Saved, Error> {
    let mut notes = Vec::new();
    let aircraft = || pick(&p.aircraft, "aircraft", what, |a| &a.id);
    let bytes = match format {
        Format::Project => project::save(p).into_bytes(),
        Format::Xflr5 => {
            let (text, lost) = xflr5::write(aircraft()?, &p.foils);
            notes = lost;
            text.into_bytes()
        }
        Format::Avl => {
            let a = aircraft()?;
            if !a.bodies.is_empty() {
                notes.push("bodies".into());
            }
            let case = lift::Case::new(a, &p.foils)?;
            let mut at = case.cg;
            // the solids of a symmetric aircraft are not symmetric to the last digit
            if at[1].abs() < 1e-3 * case.geometry.reference.span {
                at[1] = 0.0;
            }
            avl::write(a, &p.foils, Some(at))?.into_bytes()
        }
        Format::Stl => stl::write(&lift::geometry(aircraft()?, &p.foils)?.parts(2)),
        Format::Selig | Format::Lednicer => {
            let f = pick(&p.foils, "foils", what, |f| &f.id)?;
            let layout = if format == Format::Selig { foil::Layout::Selig } else { foil::Layout::Lednicer };
            foil::write(&f.name, &foil::build(f, &p.foils)?.points, layout).into_bytes()
        }
    };
    Ok(Saved { bytes, notes })
}
