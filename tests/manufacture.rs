use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn inspect(dir: &Path, args: &[&str], success: bool) -> Value {
    let run = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(["manufacture", "scene.json"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(run.status.success(), success, "{run:?}");
    serde_json::from_slice(if success { &run.stdout } else { &run.stderr }).unwrap()
}

fn save(dir: &Path, parts: Value) {
    fs::write(
        dir.join("scene.json"),
        json!({"version":1,"name":"test","parts":parts}).to_string(),
    )
    .unwrap();
}

#[test]
fn measures_walls_in_mm_and_excludes_the_common_build_plate() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save(
        root,
        json!([
            {"name":"base","shape":{"type":"box","size":[0.05,0.0005,0.05]}},
            {"name":"top","shape":{"type":"box","size":[0.01,0.01,0.01],"center":[0,0.1,0]}}
        ]),
    );
    let report = inspect(root, &[], true);
    assert_eq!(report["pass"], false);
    let base = &report["parts"][0];
    assert_eq!(base["watertight"], true);
    assert_eq!(base["orientation_ok"], true);
    assert_eq!(base["vertices"], 8);
    assert_eq!(base["opposing_hits"], 12);
    assert!((base["min_wall_mm"].as_f64().unwrap() - 0.5).abs() < 1e-6);
    assert_eq!(base["thin_samples"], 4);
    assert_eq!(base["issues"], json!(["thin_wall"]));
    assert_eq!(report["parts"][1]["overhang_faces"], 2);
    assert!((report["parts"][1]["overhang_area_mm2"].as_f64().unwrap() - 100.).abs() < 1e-4);
    let tuned = inspect(
        root,
        &[
            "--wall-mm",
            "0.5",
            "--overhang-deg",
            "90",
            "--repair",
            "copy.json",
        ],
        true,
    );
    assert_eq!(tuned["pass"], true);
    let copy: Value = serde_json::from_slice(&fs::read(root.join("copy.json")).unwrap()).unwrap();
    assert_eq!(copy["parts"][0]["shape"]["type"], "box");
}

#[test]
fn welds_removes_duplicates_repairs_winding_and_caps_then_rechecks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save(
        root,
        json!([{"name":"tetra","shape":{"type":"mesh",
            "positions":[[0,0,0],[1,0,0],[0,1,0],[0,0,1],[0,0,-0.0]],
            "indices":[0,1,2,4,1,3,2,0,3,1,2,4],
            "normals":[[0,0,1],[0,0,1],[0,0,1],[0,0,1],[0,0,1]]
        }}]),
    );
    let before = fs::read(root.join("scene.json")).unwrap();
    let report = inspect(
        root,
        &["--repair", "fixed.json", "--overhang-deg", "90"],
        true,
    );
    let edits = &report["repair"]["changes"][0]["edits"];
    assert_eq!(edits["welded_vertices"], 1);
    assert_eq!(edits["removed_duplicate_faces"], 1);
    assert_eq!(edits["filled_loops"], 1);
    assert_eq!(edits["added_faces"], 1);
    assert!(edits["reversed_faces"].as_u64().unwrap() > 0);
    assert_eq!(report["before"]["pass"], false);
    assert_eq!(report["parts"][0]["watertight"], true);
    assert_eq!(report["parts"][0]["orientation_ok"], true);
    assert_eq!(report["pass"], true);
    let fixed = fs::read(root.join("fixed.json")).unwrap();
    inspect(root, &["--repair", "fixed.json"], false);
    inspect(root, &["--repair", "scene.json"], false);
    assert_eq!(fs::read(root.join("fixed.json")).unwrap(), fixed);
    assert_eq!(fs::read(root.join("scene.json")).unwrap(), before);
}

#[test]
fn leaves_open_sheets_and_non_manifold_parts_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save(
        root,
        json!([
            {"name":"sheet","shape":{"type":"mesh","positions":[[0,0,0],[1,0,0],[0,1,0]],"indices":[0,1,2]}},
            {"name":"edge","shape":{"type":"mesh","positions":[[0,0,0],[1,0,0],[0,1,0],[0,0,1],[0,-1,0]],"indices":[0,1,2,1,0,3,0,1,4]}},
            {"name":"pinch","shape":{"type":"mesh","positions":[[0,0,0],[1,0,0],[0,1,0],[-1,0,0],[0,-1,0]],"indices":[0,1,2,0,3,4]}}
        ]),
    );
    let report = inspect(root, &["--repair", "attempt.json"], true);
    assert_eq!(report["pass"], false);
    assert_eq!(report["parts"][0]["boundary_edges"], 3);
    assert_eq!(report["parts"][0]["min_wall_mm"], Value::Null);
    assert_eq!(report["parts"][1]["non_manifold_edges"], 1);
    assert_eq!(report["parts"][2]["non_manifold_vertices"], 1);
    for part in report["parts"].as_array().unwrap() {
        assert_eq!(part["watertight"], false);
        assert_eq!(part["pass"], false);
    }
}

#[test]
fn rejects_invalid_thresholds_and_unsupported_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save(
        root,
        json!([{"name":"base","shape":{"type":"box","size":[1,1,1]}}]),
    );
    for args in [
        ["--overhang-deg", "91"],
        ["--wall-mm", "NaN"],
        ["--wall-mm", "-1"],
        ["--repair", "bad.stl"],
        ["--unknown", "1"],
    ] {
        inspect(root, &args, false);
    }
    assert!(!root.join("bad.stl").exists());
}

#[test]
fn local_wall_samples_detect_a_thin_part_of_a_large_model() {
    // A tube 100 mm across and 100 mm high, with 0.5 mm radial walls.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save(
        root,
        json!([
            {"name":"tube","shape":{"type":"lathe","axis":[0,1,0],"segments":64,"closed":true,
            "profile":[[0,0.05],[0.1,0.05],[0.1,0.0495],[0,0.0495]]}}
        ]),
    );
    let report = inspect(root, &[], true);
    let p = &report["parts"][0];
    assert_eq!(p["watertight"], true);
    assert_eq!(p["orientation_ok"], true);
    assert_eq!(p["issues"], json!(["thin_wall"]));
    let mm = p["min_wall_mm"].as_f64().unwrap();
    assert!((0.49..0.51).contains(&mm), "{p}");
    let endpoints: [[f64; 3]; 2] =
        serde_json::from_value(p["thinnest_segment_mm"].clone()).unwrap();
    let distance = (0..3)
        .map(|i| (endpoints[1][i] - endpoints[0][i]).powi(2))
        .sum::<f64>()
        .sqrt();
    assert!((mm - distance).abs() < 1e-8);
}
