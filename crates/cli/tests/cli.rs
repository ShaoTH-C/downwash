use serde_json::Value;
use std::process::{Command, Output};

const GLIDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../model/fixtures/glider.json");

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_downwash")).args(args).output().unwrap()
}

fn json(args: &[&str]) -> Value {
    let o = run(args);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}

/// XFOIL 6.99, `PANE`, 160 nodes: alpha, CL, CD, CM, transition on the upper side
const XFOIL: [[f64; 5]; 5] = [
    [-2.0, 0.0018, 0.01113, -0.0563, 0.9178],
    [1.0, 0.4222, 0.00981, -0.0663, 0.7641],
    [2.0, 0.5162, 0.01010, -0.0625, 0.6925],
    [3.0, 0.6110, 0.01068, -0.0587, 0.6256],
    [4.0, 0.7057, 0.01144, -0.0549, 0.5612],
];

#[test]
fn a_section_polar_like_the_one_of_xfoil() {
    let v = json(&["foil", "2412", "--re", "2e5", "--alpha", "-2:4:1", "--json"]);
    let points = v[0]["points"].as_array().unwrap();
    for [alpha, cl, cd, cm, xtr] in XFOIL {
        let p = points.iter().find(|p| p["alpha"] == alpha).unwrap();
        let got = |k: &str| p[k].as_f64().unwrap();
        println!("{alpha}: {:.4} {cl} {:.5} {cd} {:.4} {cm} {:.4} {xtr}", got("cl"), got("cd"), got("cm"), p["xtr"][0].as_f64().unwrap());
        assert!((got("cl") - cl).abs() < 0.02 && (got("cd") / cd - 1.0).abs() < 0.05 && (got("cm") - cm).abs() < 0.005);
    }
}

#[test]
fn an_aircraft_polar() {
    let v = json(&["polar", GLIDER, "--fast", "--json"]);
    let points = v["points"].as_array().unwrap();
    assert_eq!(points.len(), 35);
    let best = points.iter().map(|p| p["CL"].as_f64().unwrap() / p["CD"].as_f64().unwrap()).fold(0.0, f64::max);
    assert!((12.0..30.0).contains(&best), "{best}");
}

#[test]
fn the_study_says_which_method() {
    let mut p: Value = serde_json::from_str(&std::fs::read_to_string(GLIDER).unwrap()).unwrap();
    let mut lift = |method: &str| {
        let s = p["studies"].as_array_mut().unwrap().iter_mut().find(|s| s["kind"] == "polar").unwrap();
        s["method"] = method.into();
        s["mode"] = "speed".into();
        s["alpha"] = serde_json::json!({ "from": 4, "to": 4, "step": 1 });
        let file = format!("{}/{method}.dwn", env!("CARGO_TARGET_TMPDIR"));
        std::fs::write(&file, p.to_string()).unwrap();
        json(&["polar", &file, "--fast", "--json"])["points"][0]["CL"].as_f64().unwrap()
    };
    let (a, b) = (lift("lattice"), lift("panels"));
    println!("{a} {b}");
    assert!(a != b && (a / b - 1.0).abs() < 0.15);
}

#[test]
fn modes_of_the_glider() {
    let v = json(&["modes", GLIDER, "--fast", "--json"]);
    let named = |n: &str| v["modes"].as_array().unwrap().iter().filter(|m| m["name"] == n).count();
    assert!(named("phugoid") == 1 && named("roll") == 1 && named("shortPeriod") >= 1, "{v}");
    assert_eq!(v["trim"]["speed"], 12.0);
}

#[test]
fn wrong_input_has_a_code() {
    let o = run(&["polar", GLIDER, "--study", "nope"]);
    assert_eq!(o.status.code(), Some(1));
    let e: Value = serde_json::from_slice(&o.stderr).unwrap();
    assert_eq!((e["code"].as_str(), e["id"].as_str()), (Some("missing"), Some("nope")));
    let help = run(&["--help"]);
    assert!(help.status.success() && help.stdout.starts_with(b"downwash foil"));
    assert_eq!(run(&["fly"]).status.code(), Some(2));
    assert_eq!(run(&["foil", "no such file"]).status.code(), Some(1));
}
