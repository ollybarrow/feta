#[path = "printing/first_layer.rs"]
mod first_layer;
#[path = "printing/plates.rs"]
mod plates;
#[path = "printing/settings.rs"]
mod settings;
#[path = "printing/slicing.rs"]
mod slicing;

use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn run(p: &Path, args: &[&str], ok: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(p)
        .arg("print")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.success(), ok, "{args:?} {output:?}");
    serde_json::from_slice(if ok { &output.stdout } else { &output.stderr }).unwrap()
}

fn model() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("cube.json"),
        include_bytes!("../examples/printing/calibration/cube.json"),
    )
    .unwrap();
    d
}

fn near(actual: &Value, goal: f64) {
    assert!(
        (actual.as_f64().unwrap() - goal).abs() < 0.001,
        "{actual} vs {goal}"
    );
}

#[test]
fn estimate_respects_dimensions_material_density_and_price() {
    let tmp = model();
    let d = tmp.path();
    let v = run(
        d,
        &[
            "estimate",
            "cube.json",
            "--infill",
            "100",
            "--price-kg",
            "25",
        ],
        true,
    );
    assert_eq!(v["geometry_ok"], true);
    assert_eq!(v["estimate"]["layers"], 100);
    assert!((v["estimate"]["solid_volume_mm3"].as_f64().unwrap() - 8000.).abs() < 0.01);
    near(&v["estimate"]["mass_g"], 9.92);
    near(&v["estimate"]["cost"], 0.248);
    let resin = run(d, &["estimate", "cube.json", "--preset", "resin"], true);
    assert_eq!(resin["estimate"]["layers"], 400);
    near(&resin["estimate"]["material_ml"], 8.);
    assert!(resin["estimate"]["filament_mm"].is_null());
    assert_eq!(fs::read_dir(d).unwrap().count(), 1);
}

#[test]
fn fdm_plate_round_trips_stl_and_three_mf_without_overwriting() {
    let tmp = model();
    let d = tmp.path();
    let profile = json!({"material":"petg","copies":2,"orientation":"auto","infill_percent":30,"bed_mm":[100,80,70]});
    fs::write(d.join("petg.json"), profile.to_string()).unwrap();
    let args = [
        "prepare",
        "cube.json",
        "--profile",
        "petg.json",
        "--infill",
        "27",
        "--supports",
        "bed",
        "-o",
        "plate",
    ];
    let result = run(d, &args, true);
    assert_eq!(result["checks_pass"], true);
    let dir = d.join("plate");
    for f in [
        "plate.stl",
        "plate.3mf",
        "settings.ini",
        "profile.json",
        "layers.html",
        "report.json",
    ] {
        assert!(dir.join(f).is_file(), "{f}");
    }
    let ini = fs::read_to_string(dir.join("settings.ini")).unwrap();
    for field in [
        "temperature = 235",
        "support_material_buildplate_only = 1",
        "fill_density = 27%",
    ] {
        assert!(ini.contains(field), "{field}");
    }
    let report: Value =
        serde_json::from_slice(&fs::read(dir.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["layout"]["placements"].as_array().unwrap().len(), 2);
    assert_eq!(report["preview"]["layers"], 100);
    for file in ["plate/plate.3mf", "plate/plate.stl"] {
        let copy = run(d, &["estimate", file, "--bed-mm", "100x80x70"], true);
        assert_eq!(copy["geometry_ok"], true);
        assert_eq!(copy["estimate"]["layers"], 100);
        for end in ["min", "max"] {
            for axis in 0..3 {
                near(
                    &copy["layout"]["bounds_mm"][end][axis],
                    report["layout"]["bounds_mm"][end][axis].as_f64().unwrap(),
                );
            }
        }
    }
    run(d, &args, false);
}
