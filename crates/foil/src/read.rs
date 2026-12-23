use crate::Error;
use crate::outline::Outline;

#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub name: String,
    pub points: Vec<[f64; 2]>,
    /// what was repaired on the way in: scaled, rotated, reversed, deduped, trimmed
    pub notes: Vec<String>,
}

const SAME: f64 = 1e-6;
const FEWEST: usize = 10;

struct Row {
    line: usize,
    v: Vec<f64>,
}

pub fn read(text: &str) -> Result<Read, Error> {
    let (name, mut rows) = rows(text)?;
    let mut notes = Vec::new();
    if rows.is_empty() {
        return Err(Error::Empty);
    }

    let counts = header(&rows);
    if counts.is_some() {
        rows.remove(0);
    }
    let width = rows.iter().map(|r| r.v.len()).min().unwrap_or(0);
    let surfaces = match (width, counts) {
        (0, _) => return Err(Error::Empty),
        (3, _) if rows.iter().any(|r| r.v[2] != 0.0) => {
            [rows.iter().map(|r| [r.v[0], r.v[1]]).collect(), rows.iter().map(|r| [r.v[0], r.v[2]]).collect()]
        }
        (4, _) => [rows.iter().map(|r| [r.v[0], r.v[1]]).collect(), rows.iter().map(|r| [r.v[2], r.v[3]]).collect()],
        (_, counts) => split(&rows, counts),
    };
    let mut points = join(surfaces);
    if points.len() < FEWEST {
        return Err(Error::TooFewPoints { count: points.len() });
    }

    scale(&mut points, &mut notes)?;
    let before = points.len();
    points.dedup_by(|b, a| (a[0] - b[0]).hypot(a[1] - b[1]) <= SAME);
    if points.len() < before {
        note(&mut notes, "deduped");
    }
    trim(&mut points, &mut notes);
    if points.len() < FEWEST {
        return Err(Error::TooFewPoints { count: points.len() });
    }

    let area: f64 = (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()])).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum();
    if area.abs() < 1e-5 {
        return Err(Error::NotASection);
    }
    if area < 0.0 {
        points.reverse();
        note(&mut notes, "reversed");
    }
    level(&mut points, &mut notes);
    if points.iter().flatten().any(|v| !v.is_finite() || v.abs() > 2.0) {
        return Err(Error::NotASection);
    }
    Ok(Read { name, points, notes })
}

fn note(notes: &mut Vec<String>, code: &str) {
    if !notes.iter().any(|n| n == code) {
        notes.push(code.to_string());
    }
}

fn number(token: &str) -> Option<f64> {
    let token = token.trim_matches(['(', ')']); // some tables have the trailing edge in them
    // f64 also takes "nan" and "inf"
    if !token.bytes().any(|b| b.is_ascii_digit()) || token.bytes().any(|b| b.is_ascii_alphabetic() && !b"eEdD".contains(&b)) {
        return None;
    }
    token.replace(['d', 'D'], "e").parse().ok().filter(|v: &f64| v.is_finite())
}

fn numbers(line: &str, decimal_comma: bool) -> Option<Vec<f64>> {
    let part = |c: char| c.is_whitespace() || c == ';' || (c == ',' && !decimal_comma);
    let line = if decimal_comma { line.replace(',', ".") } else { line.to_string() };
    line.split(part).filter(|t| !t.is_empty()).map(number).collect()
}

fn rows(text: &str) -> Result<(String, Vec<Row>), Error> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let decimal_comma = text.lines().any(|l| {
        let t: Vec<&str> = l.split(|c: char| c.is_whitespace() || c == ';').filter(|t| !t.is_empty()).collect();
        t.len() == 2 && t.iter().all(|t| t.split_once(',').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && number(&t.replace(',', ".")).is_some()))
    });
    let mut name = String::new();
    let mut rows: Vec<Row> = Vec::new();
    let lines: Vec<(usize, &str)> = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim())).collect();
    let is_row = |l: &str| numbers(l, decimal_comma).filter(|v| (2..=4).contains(&v.len()));
    for (k, &(line, l)) in lines.iter().enumerate() {
        if l.is_empty() || l.starts_with(['#', '!', '%']) || l.starts_with("//") {
            continue;
        }
        if let Some(v) = is_row(l) {
            rows.push(Row { line, v });
        } else if rows.is_empty() {
            if name.is_empty() {
                name = l.trim_matches(['"', '\'', ',', ';', '\t']).trim().to_string();
            }
        } else {
            let t: Vec<&str> = l.split_whitespace().collect();
            let pair = t.len() == 2 && number(t[0]).is_some();
            if pair && !t[1].contains(|c: char| c.is_ascii_digit()) {
                continue; // dots or dashes where a table has no value
            }
            // headings between the surfaces and remarks at the end are fine, a broken pair or a gap in the numbers is not
            let more = lines[k + 1..].iter().filter(|&&(_, l)| is_row(l).is_some()).count();
            let words = !t.iter().any(|t| number(t).is_some());
            if pair || (more > 2 && !words) {
                return Err(Error::BadLine { line, text: l.chars().take(80).collect() });
            }
            if more <= 2 {
                break;
            }
        }
    }
    // a title made of numbers, or the box around a grid as in MSES files
    while rows.len() > 2 && rows[0].v.len() != rows[2].v.len() {
        rows.remove(0);
    }
    if let Some(r) = rows.iter().find(|r| r.v.len() != rows[rows.len() - 1].v.len()) {
        return Err(Error::BadLine { line: r.line, text: r.v.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ") });
    }
    Ok((name, rows))
}

fn header(rows: &[Row]) -> Option<[usize; 2]> {
    let v = &rows[0].v;
    if v.len() != 2 || rows.len() < 3 || v.iter().any(|&n| n < 3.0 || (n - n.round()).abs() > 1e-6) {
        return None;
    }
    let largest = rows[1..].iter().map(|r| r.v[0].abs()).fold(0.0, f64::max);
    let counts = [v[0].round() as usize, v[1].round() as usize];
    (counts[0] + counts[1] == rows.len() - 1 || v[0] > 1.5 * largest).then_some(counts)
}

fn split(rows: &[Row], counts: Option<[usize; 2]>) -> [Vec<[f64; 2]>; 2] {
    let p: Vec<[f64; 2]> = rows.iter().map(|r| [r.v[0], r.v[1]]).collect();
    let n = p.len();
    let (lo, hi) = p.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[0]), b.max(q[0])));
    let jump = (1..n).max_by(|&a, &b| (p[a][0] - p[a - 1][0]).abs().total_cmp(&(p[b][0] - p[b - 1][0]).abs())).unwrap_or(0);
    let at = match counts {
        Some([a, b]) if a + b == n => Some(a),
        _ if n > 2 && (p[jump][0] - p[jump - 1][0]).abs() > 0.5 * (hi - lo) => Some(jump),
        _ => None,
    };
    if let Some(at) = at {
        return [p[..at].to_vec(), p[at..].to_vec()];
    }
    if (p[0][0] - lo).min(p[n - 1][0] - lo) < 0.3 * (hi - lo) {
        let far = (1..n).max_by(|&a, &b| (p[a][0] + p[a - 1][0]).total_cmp(&(p[b][0] + p[b - 1][0]))).unwrap();
        let shared = (p[far][0] - p[far - 1][0]).abs() > 1e-3 * (hi - lo);
        let tip = if p[far][0] >= p[far - 1][0] { far } else { far - 1 };
        return if shared { [p[..=tip].to_vec(), p[tip..].to_vec()] } else { [p[..far].to_vec(), p[far..].to_vec()] };
    }
    let nose = (0..n).min_by(|&a, &b| p[a][0].total_cmp(&p[b][0])).unwrap();
    [p[..=nose].to_vec(), p[nose..].to_vec()]
}

fn join([mut a, mut b]: [Vec<[f64; 2]>; 2]) -> Vec<[f64; 2]> {
    let forward = |s: &[[f64; 2]]| s.len() > 1 && s[s.len() - 1][0] > s[0][0];
    if forward(&a) {
        a.reverse();
    }
    if !forward(&b) {
        b.reverse();
    }
    if let (Some(p), Some(q)) = (a.last(), b.first())
        && p == q
    {
        a.pop();
    }
    a.extend(b);
    a
}

fn scale(p: &mut [[f64; 2]], notes: &mut Vec<String>) -> Result<(), Error> {
    let (lo, hi) = p.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[0]), b.max(q[0])));
    let chord = hi - lo;
    if chord <= 0.0 {
        return Err(Error::NotASection);
    }
    let near = |s: f64| (lo / s).abs() < 2e-3 && (hi / s - 1.0).abs() < 2e-3;
    if near(1.0) {
        return Ok(());
    }
    let (from, by) = if let Some(s) = [100.0, 1000.0].into_iter().find(|&s| near(s)) { (0.0, s) } else { (lo, chord) };
    for q in p {
        *q = [(q[0] - from) / by, q[1] / by];
    }
    note(notes, "scaled");
    Ok(())
}

/// Some files draw the face of an open trailing edge as well.
fn trim(p: &mut Vec<[f64; 2]>, notes: &mut Vec<String>) {
    let face = |a: [f64; 2], b: [f64; 2]| a[0] > 0.98 && (b[1] - a[1]).abs() > 3.0 * (b[0] - a[0]).abs();
    for _ in 0..2 {
        while p.len() > FEWEST && face(p[0], p[1]) {
            p.remove(0);
            note(notes, "trimmed");
        }
        p.reverse();
    }
}

fn level(p: &mut [[f64; 2]], notes: &mut Vec<String>) {
    let last = p.len() - 1;
    let tail = [0.5 * (p[0][0] + p[last][0]), 0.5 * (p[0][1] + p[last][1])];
    let o = Outline::new(p);
    let nose = o.curve.point(o.nose);
    let origin = p.iter().any(|q| q[0].hypot(q[1]) < 1e-3);
    if (origin || nose[0].abs() < 3e-3 && nose[1].abs() < 6e-3) && (tail[0] - 1.0).abs() < 3e-3 && tail[1].abs() < 4e-3 {
        return;
    }
    onto_axis(p, nose, tail);
    note(notes, "rotated");
}

pub fn onto_axis(p: &mut [[f64; 2]], nose: [f64; 2], tail: [f64; 2]) {
    let d = [tail[0] - nose[0], tail[1] - nose[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    for q in p {
        let r = [q[0] - nose[0], q[1] - nose[1]];
        *q = [(r[0] * d[0] + r[1] * d[1]) / l, (r[1] * d[0] - r[0] * d[1]) / l];
    }
}
