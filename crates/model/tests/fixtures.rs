use model::Project;
use serde_json::Value;

#[test]
fn fixtures_survive_a_round_trip() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let project: Project = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let back = serde_json::to_value(&project).unwrap();
        same(&serde_json::from_str(&text).unwrap(), &back, path.display().to_string());
        seen += 1;
    }
    assert!(seen > 0);
}

fn same(a: &Value, b: &Value, at: String) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                same(v, y.get(k).unwrap_or(&Value::Null), format!("{at}.{k}"));
            }
            for k in y.keys() {
                assert!(x.contains_key(k), "{at}.{k} is new");
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, format!("{at}[{i}]"));
            }
        }
        (Value::Number(x), Value::Number(y)) => assert_eq!(x.as_f64(), y.as_f64(), "{at}"),
        _ => assert_eq!(a, b, "{at}"),
    }
}
