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

#[test]
fn rejects_unsafe_or_invalid_settings_and_never_publishes_failed_jobs() {
    let tmp = model();
    let d = tmp.path();
    for flags in [
        ["--part", "missing"],
        ["--copies", "0"],
        ["--bed-mm", "19x19x19"],
        ["--scale", "-1"],
        ["--layer-mm", "1"],
        ["--overhang-deg", "-1"],
        ["--supports", "yes"],
        ["--pattern", "grid\npost_process = nope"],
        ["--price-kg", "NaN"],
    ] {
        run(d, &["cube.json", flags[0], flags[1], "-o", "bad"], false);
    }
    for bad in [
        r#"{"copies":1,"copies":2}"#,
        r#"{"post_process":"unexpected"}"#,
    ] {
        fs::write(d.join("profile.json"), bad).unwrap();
        run(
            d,
            &["cube.json", "--profile", "profile.json", "-o", "bad"],
            false,
        );
    }
    let open = json!({"version":1,"name":"test","parts":[{"name":"sheet","shape":{"type":"mesh",
    "positions":[[0,0,0],[0.01,0,0],[0,0,0.01]],"indices":[0,2,1]}}]});
    fs::write(d.join("open.json"), open.to_string()).unwrap();
    let bad = run(d, &["slice", "open.json", "-o", "bad"], false);
    assert_eq!(bad["error"]["code"], "invalid_geometry");
    assert!(!d.join("bad").exists());
    assert_eq!(fs::read_dir(d).unwrap().count(), 3);
}

#[test]
fn gcode_inspection_reports_outside_extrusion_and_writes_a_standalone_viewer() {
    let tmp = model();
    let d = tmp.path();
    fs::write(
        d.join("job.gcode"),
        "G21\nG90\nM82\nG1 X1 Y2 Z0.2 F900\nG1 X15 E1\nG1 Z0.4\nG1 X300 E2\n",
    )
    .unwrap();
    let args = ["inspect", "job.gcode", "-o", "view.html"];
    let result = run(d, &args, true);
    assert_eq!(result["in_bed"], false);
    assert_eq!(result["out_of_bed_moves"], 1);
    assert_eq!(result["layers"], 2);
    near(&result["filament_mm"], 2.);
    assert!(fs::read_to_string(d.join("view.html"))
        .unwrap()
        .contains("<canvas"));
    run(d, &args, false);
}

#[test]
#[ignore = "needs PrusaSlicer with FFF and SLA support"]
fn slice_real_jobs_and_reinspect_paths_and_masks() {
    let tmp = model();
    let d = tmp.path();
    let fdm = run(
        d,
        &["slice", "cube.json", "--brim-mm", "2", "-o", "fdm"],
        true,
    );
    assert_eq!(fdm["slice"]["in_bed"], true, "{fdm}");
    assert_eq!(fdm["slice"]["layers"], 100);
    assert!(d.join("fdm/toolpaths.html").is_file());
    let checked = run(d, &["inspect", "fdm/plate.gcode"], true);
    assert_eq!(checked["filament_mm"], fdm["slice"]["filament_mm"]);
    let resin = run(
        d,
        &[
            "slice",
            "cube.json",
            "--preset",
            "resin",
            "--pixels",
            "480x270",
            "--layer-mm",
            "0.1",
            "-o",
            "sla",
        ],
        true,
    );
    assert_eq!(resin["slice"]["layers"], 200);
    assert!(d.join("sla/masks.html").is_file());
    let checked = run(d, &["inspect", "sla/plate.sl1"], true);
    near(&checked["material_ml"], 8.);
    assert_eq!(checked["pixels"], json!([480, 270]));
}

#[test]
fn saved_profiles_replay_without_crossing_material_or_process_settings() {
    let tmp = model();
    let d = tmp.path();
    let profiles = run(d, &["profiles"], true);
    for (preset, settings) in profiles["presets"].as_object().unwrap() {
        assert_eq!(settings.get("pixels").is_some(), preset == "resin");
        assert_eq!(settings.get("temperature_c").is_none(), preset == "resin");
        fs::write(d.join("profile.json"), settings.to_string()).unwrap();
        let quote = run(
            d,
            &["estimate", "cube.json", "--profile", "profile.json"],
            true,
        );
        assert_eq!(quote["profile"], *settings);
    }
    fs::write(
        d.join("profile.json"),
        profiles["presets"]["strong"].to_string(),
    )
    .unwrap();
    let quote = run(
        d,
        &[
            "estimate",
            "cube.json",
            "--profile",
            "profile.json",
            "--material",
            "petg",
            "--bed-temperature-c",
            "85",
            "--infill",
            "100",
        ],
        true,
    );
    let profile = &quote["profile"];
    assert_eq!(profile["temperature_c"], 235);
    assert_eq!(profile["bed_temperature_c"], 85);
    assert_eq!(profile["walls"], 4);
    assert_eq!(profile["pattern"], "rectilinear");
    run(d, &["estimate", "cube.json", "--pad"], false);
    run(
        d,
        &[
            "estimate",
            "cube.json",
            "--preset",
            "resin",
            "--infill",
            "10",
        ],
        false,
    );
}
