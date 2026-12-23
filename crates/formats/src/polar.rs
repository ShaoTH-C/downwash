//! Polars as text, in the columns that XFOIL writes and XFLR5 reads.

use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// degrees
    pub alpha: f64,
    pub cl: f64,
    pub cd: f64,
    pub cdp: f64,
    pub cm: f64,
    pub xtr: [f64; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub foil: String,
    pub reynolds: f64,
    pub mach: f64,
    pub ncrit: f64,
    pub trip: [f64; 2],
    pub rows: Vec<Row>,
}

pub fn write(t: &Table) -> String {
    let mut o = format!(
        "\n       downwash      Version {}\n\n Calculated polar for: {}\n\n 1 1 Reynolds number fixed          Mach number fixed\n\n",
        env!("CARGO_PKG_VERSION"),
        t.foil
    );
    writeln!(o, " xtrf = {:7.3} (top)      {:7.3} (bottom)", t.trip[0], t.trip[1]).unwrap();
    writeln!(o, " Mach = {:7.3}     Re = {:9.3} e 6     Ncrit = {:7.3}\n", t.mach, t.reynolds / 1e6, t.ncrit).unwrap();
    o.push_str("   alpha    CL        CD       CDp       CM     Top_Xtr  Bot_Xtr\n");
    o.push_str("  ------ -------- --------- --------- -------- -------- --------\n");
    for r in &t.rows {
        writeln!(o, " {:7.3} {:8.4} {:9.5} {:9.5} {:8.4} {:8.4} {:8.4}", r.alpha, r.cl, r.cd, r.cdp, r.cm, r.xtr[0], r.xtr[1]).unwrap();
    }
    o
}

pub fn read(text: &str) -> Option<Table> {
    let after = |key: &str| {
        let (_, rest) = text.split_once(key)?;
        let rest = rest.trim_start().trim_start_matches('=').trim_start();
        rest.split(char::is_whitespace).next()?.parse::<f64>().ok()
    };
    let foil = text.split_once("polar for:")?.1.lines().next()?.trim().to_string();
    let table = text.split_once("------ ")?.1;
    let rows = table.lines().skip(1).map_while(|l| {
        let v: Vec<f64> = l.split_whitespace().map_while(|t| t.parse().ok()).collect();
        (v.len() >= 7).then(|| Row { alpha: v[0], cl: v[1], cd: v[2], cdp: v[3], cm: v[4], xtr: [v[5], v[6]] })
    });
    let bottom = text.split_once("(top)").and_then(|(_, r)| r.split_whitespace().next()?.parse().ok()).unwrap_or(1.0);
    Some(Table {
        foil,
        reynolds: after(" Re ")? * 1e6,
        mach: after("Mach =").unwrap_or(0.0),
        ncrit: after("Ncrit").unwrap_or(9.0),
        trip: [after("xtrf").unwrap_or(1.0), bottom],
        rows: rows.collect(),
    })
}
