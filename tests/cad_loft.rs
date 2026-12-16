use serde_json::{json, Value};
use std::{f64::consts::PI, fs, path::Path, process::Command};

const DUCT: &str = include_str!("../examples/cad/lofted-duct.json");

fn cad(dir: &Path, args: &[&str], ok: bool) -> Value {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    if args[0] == "history" {
        cmd.env("FETA_CAD_PYTHON", dir.join("no-python"));
    }
    let out = cmd.current_dir(dir).arg("cad").args(args).output().unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

#[test]
fn loft_and_sweep_resolve_parameters_and_guard_dependencies_offline() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("duct.json"), DUCT).unwrap();
    let report = cad(root, &["history", "duct.json", "--set", "bend=24"], true);
    let features = &report["features"];
    assert_eq!(features[2]["depends_on"], json!(["inlet", "round"]));
    assert_eq!(features[3]["depends_on"], json!(["round"]));
    assert_eq!(features[3]["resolved"]["path_mm"][2][2], 68.);
    assert_eq!(features[4]["depends_on"], json!(["adapter", "pipe"]));
    for id in ["inlet", "round", "adapter", "pipe"] {
        let err = cad(root, &["history", "duct.json", "--suppress", id], false);
        assert!(err["error"]["message"]
            .as_str()
            .unwrap()
            .contains("suppressed"));
    }
    let mut design: Value = serde_json::from_str(DUCT).unwrap();
    design["features"][3]["sketch"] = json!("adapter");
    fs::write(root.join("bad.json"), design.to_string()).unwrap();
    let err = cad(root, &["history", "bad.json"], false);
    assert!(err["error"]["message"].as_str().unwrap().contains("Sketch"));
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn duct_rebuild_fuses_both_hollow_sections_and_preserves_the_parametric_design() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("duct.json"), DUCT).unwrap();
    cad(root, &["rebuild", "duct.json", "-o", "out"], true);
    let read = |name| {
        serde_json::from_slice::<Value>(&fs::read(root.join("out").join(name)).unwrap()).unwrap()
    };
    assert_eq!(
        read("design.json"),
        serde_json::from_str::<Value>(DUCT).unwrap()
    );
    let history = read("history.json");
    let duct = &history["parts"][0];
    let loft = history["features"][2]["volume_mm3"].as_f64().unwrap();
    let pipe = history["features"][3]["volume_mm3"].as_f64().unwrap();
    let expected_pipe = PI * (12. * 12. - 10. * 10.) * (16. + 20. + 10. * PI);
    assert!((pipe - expected_pipe).abs() < 1e-4);
    assert!(loft > 6000. && loft < 6500.);
    assert_eq!(duct["solids"], 1);
    assert!((duct["volume_mm3"].as_f64().unwrap() - (loft + pipe)).abs() < 1e-3);
    assert_eq!(read("scene.json")["parts"][0]["name"], "duct");
}
