use model::Range;

pub const USAGE: &str = "\
downwash foil FILE|NACA [--foil ID] [--re 2e5,4e5] [--alpha -4:12:0.5] [--mach 0] [--ncrit 9] [--trip 1,1] [--fast]
downwash polar FILE.dwn [--study NAME] [--fast]
downwash modes FILE.dwn [--study NAME] [--fast]
downwash convert IN OUT [--what ID] [--foils DIR]

--json     for machines
--fast     section polars from the network only
OUT        .dwn .xml .avl .stl .dat
";

/// Words and `--name value` pairs in any order.
pub struct Args {
    pub words: Vec<String>,
    options: Vec<(String, String)>,
}

const SWITCHES: [&str; 2] = ["json", "fast"];
const OPTIONS: [&str; 9] = ["re", "alpha", "mach", "ncrit", "trip", "study", "foil", "what", "foils"];

impl Args {
    pub fn new(list: impl Iterator<Item = String>) -> Result<Args, String> {
        let mut a = Args { words: vec![], options: vec![] };
        let mut list = list;
        while let Some(word) = list.next() {
            let Some(name) = word.strip_prefix("--") else {
                a.words.push(word);
                continue;
            };
            let (name, value) = match name.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (name.to_string(), None),
            };
            if SWITCHES.contains(&name.as_str()) {
                a.options.push((name, String::new()));
            } else if OPTIONS.contains(&name.as_str()) {
                let value = value.or_else(|| list.next()).ok_or(format!("--{name} VALUE"))?;
                a.options.push((name, value));
            } else {
                return Err(format!("--{name}"));
            }
        }
        Ok(a)
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.options.iter().rev().find(|o| o.0 == name).map(|o| o.1.as_str())
    }

    pub fn number(&self, name: &str, or: f64) -> Result<f64, String> {
        Ok(self.list(name)?.map_or(or, |l| l[0]))
    }

    pub fn list(&self, name: &str) -> Result<Option<Vec<f64>>, String> {
        let Some(text) = self.get(name) else { return Ok(None) };
        text.split(',').map(|t| number(t).ok_or(format!("--{name} {text}"))).collect::<Result<_, _>>().map(Some)
    }

    pub fn range(&self, name: &str, or: Range) -> Result<Range, String> {
        let Some(text) = self.get(name) else { return Ok(or) };
        let v: Option<Vec<f64>> = text.split(':').map(number).collect();
        match v.as_deref() {
            Some(&[from]) => Ok(Range { from, to: from, step: 1.0 }),
            Some(&[from, to]) => Ok(Range { from, to, step: 1.0 }),
            Some(&[from, to, step]) if step != 0.0 => Ok(Range { from, to, step: step.abs() }),
            _ => Err(format!("--{name} {text}")),
        }
    }
}

fn number(t: &str) -> Option<f64> {
    t.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

pub fn steps(r: Range) -> Vec<f64> {
    let step = r.step.abs().max(1e-3);
    let count = ((r.to - r.from).abs() / step + 1e-6) as usize;
    (0..=count).map(|i| r.from + step * i as f64 * (r.to - r.from).signum()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Result<Args, String> {
        Args::new(s.split(' ').map(String::from))
    }

    #[test]
    fn negative_numbers_and_order() {
        let a = args("--json 2412 --alpha -4:-2:0.5 --re=2e5,4e5").unwrap();
        assert_eq!(a.words, ["2412"]);
        assert_eq!(a.list("re").unwrap(), Some(vec![2e5, 4e5]));
        let one = Range { from: 0.0, to: 0.0, step: 1.0 };
        assert_eq!(steps(a.range("alpha", one).unwrap()), [-4.0, -3.5, -3.0, -2.5, -2.0]);
        assert_eq!(steps(one), [0.0]);
        assert!(a.has("json") && !a.has("fast"));
    }

    #[test]
    fn mistakes_are_named() {
        assert_eq!(args("x --rey 3").err().unwrap(), "--rey");
        assert_eq!(args("x --re").err().unwrap(), "--re VALUE");
        assert_eq!(args("x --re two").unwrap().list("re").unwrap_err(), "--re two");
    }
}
