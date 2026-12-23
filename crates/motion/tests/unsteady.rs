#[path = "common/waves.rs"]
#[allow(dead_code)]
mod waves;
use waves::*;

const PLANE: f64 = 2000.0;

#[test]
fn step_functions() {
    let at = STEPS.map(|r| r[0]);
    let (after_start, in_gust) = (start(PLANE, 16, 2, &at), gust(PLANE, 32, 2, &at));
    for (i, [chords, wagner, kuessner]) in STEPS.into_iter().enumerate() {
        assert!((after_start[i] / wagner - 1.0).abs() < 0.03, "{chords}: {} {wagner}", after_start[i]);
        assert!((in_gust[i] / kuessner - 1.0).abs() < 0.04, "{chords}: {} {kuessner}", in_gust[i]);
    }
}

#[test]
fn oscillation() {
    // Theodorsen, table: C(0.5) = 0.5979 - 0.1507i
    let c = theodorsen(0.5);
    assert!((c[0] - 0.5979).abs() < 1e-3 && (c[1] + 0.1507).abs() < 1e-3, "{c:?}");
    let g = wing(PLANE, 12, 2);
    for pitching in [true, false] {
        let [ratio, phase] = against(swing(&g, 12, 0.4, pitching), theory(0.4, pitching));
        assert!((ratio - 1.0).abs() < 0.04 && phase.abs() < 3.0, "{ratio} {phase}");
    }
}

#[test]
fn settled_start_stays() {
    let g = wing(6.0, 6, 6);
    let cl = run(&g, FROZEN, [0.0; 3], true, 0.02, 20, |_| [0.08, 0.0, 0.0, 0.0], still);
    for v in &cl {
        assert!((v / cl[0] - 1.0).abs() < 1e-3, "{cl:?}");
    }
}
