use feta::model::Scene;
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn invoke(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

fn report(dir: &Path, args: &[&str]) -> Value {
    let run = invoke(dir, args);
    assert!(
        run.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    serde_json::from_slice(&run.stdout).unwrap()
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let scene: Scene = serde_json::from_value(json!({
        "version":1, "name":"Dial", "parts":[
            {"name":"rim", "color":"#73A1CD", "material":{"metallic":0.8,"roughness":0.25},
             "shape":{"type":"lathe","axis":[0,1,0],"segments":128,
                      "profile":[[0,0.03],[0.005,0.03],[0.01,0.03],[0.015,0.03],
                                 [0.02,0.03],[0.03,0.045],[0.04,0.03]]}},
            {"name":"base", "shape":{"type":"loft","segments":128,"rings":[
                {"center":[0,-0.04,0],"radius":[0.02,0.06]},
                {"center":[0,0,0],"radius":[0.025,0.04],"twist":20}
            ]}},
            {"name":"pins", "shape":{"type":"radial_pattern","axis":[0,1,0],"count":5,
                "shape":{"type":"lathe","axis":[0,1,0],"origin":[0.03,0.04,0],
                         "segments":96,"profile":[[0,0.003],[0.01,0.003]]}}},
            {"name":"pointer", "shape":{"type":"mesh","indices":[0,1,2,0,2,3],
                "positions":[[0,0,0],[0.01,0,0],[0.02,0.01,0.01],[0,0,0.01]],
                "texcoords":[[0,0],[1,0],[1,1],[0,1]]}},
            {"name":"stud", "shape":{"type":"ellipsoid","radii":[0.01,0.02,0.01],"segments":96}},
            {"name":"cap", "shape":{"center":[0,0.04,0],"type":"ellipsoid",
                                    "radii":[0.02,0.01,0.02],"segments":96}}
        ]
    }))
    .unwrap();
    fs::write(
        tmp.path().join("scene.json"),
        serde_json::to_vec_pretty(&scene).unwrap(),
    )
    .unwrap();
    tmp
}

fn check_segments(shape: &Value, before: u64, radius_mm: f64) {
    let count = shape["segments"].as_u64().unwrap();
    assert!(count < before);
    let sagitta = radius_mm * (1.0 - (std::f64::consts::PI / count as f64).cos());
    assert!(sagitta <= 0.5, "{count} segments leave {sagitta} mm error");
}

#[test]
fn simplifies_editable_curves_and_rebuilds_with_the_reported_triangle_count() {
    let tmp = fixture();
    let dir = tmp.path();
    let source = fs::read(dir.join("scene.json")).unwrap();
    let original: Value = serde_json::from_slice(&source).unwrap();
    let before = report(dir, &["inspect", "scene.json"]);
    let summary = report(
        dir,
        &[
            "simplify",
            "scene.json",
            "--chord-mm",
            "0.5",
            "--keep",
            "stud",
            "--keep",
            "cap",
            "-o",
            "small.json",
        ],
    );
    assert_eq!(source, fs::read(dir.join("scene.json")).unwrap());
    let saved = fs::read_to_string(dir.join("small.json")).unwrap();
    assert_eq!(saved.lines().count(), 1);
    let scene: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(scene["name"], original["name"]);
    let parts = scene["parts"].as_array().unwrap();
    let old = original["parts"].as_array().unwrap();
    assert_eq!(parts.len(), old.len());
    for (a, b) in parts.iter().zip(old) {
        for key in ["name", "color", "material"] {
            assert_eq!(a[key], b[key]);
        }
        assert_eq!(a["shape"]["type"], b["shape"]["type"]);
    }
    let rim = &parts[0]["shape"];
    check_segments(rim, 128, 45.0);
    let profile = rim["profile"].as_array().unwrap();
    assert!(profile.len() < 7);
    assert!(profile.contains(&json!([0.03, 0.045])));
    check_segments(&parts[1]["shape"], 128, 60.0);
    assert_eq!(parts[1]["shape"]["rings"], old[1]["shape"]["rings"]);
    let pins = &parts[2]["shape"];
    assert_eq!(pins["count"], 5);
    assert_eq!(pins["shape"]["type"], "lathe");
    check_segments(&pins["shape"], 96, 3.0);
    assert_eq!(&parts[3..], &old[3..]);

    let built = report(dir, &["build", "small.json", "-o", "small.glb"]);
    assert!(fs::read(dir.join("small.glb"))
        .unwrap()
        .starts_with(b"glTF"));
    assert_eq!(summary["parts"], 6);
    assert_eq!(summary["changed_parts"], 3);
    assert_eq!(summary["triangles_before"], before["triangles"]);
    assert_eq!(summary["triangles_after"], built["triangles"]);
    assert!(built["triangles"].as_u64().unwrap() < before["triangles"].as_u64().unwrap());
}

#[test]
fn invalid_options_and_existing_files_leave_the_directory_intact() {
    let tmp = fixture();
    let dir = tmp.path();
    let source = fs::read(dir.join("scene.json")).unwrap();
    fs::write(dir.join("existing.json"), b"previous export").unwrap();
    let reject = |args: &[&str]| {
        let run = invoke(dir, args);
        assert!(!run.status.success(), "{args:?}");
        let error: Value = serde_json::from_slice(&run.stderr).unwrap();
        assert_eq!(error["ok"], false);
        assert_eq!(source, fs::read(dir.join("scene.json")).unwrap());
        assert_eq!(
            fs::read(dir.join("existing.json")).unwrap(),
            b"previous export"
        );
        assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    };
    for tolerance in ["-1", "0", "NaN", "inf", "invalid", "1e900", "5e-324"] {
        reject(&[
            "simplify",
            "scene.json",
            "--chord-mm",
            tolerance,
            "-o",
            "small.json",
        ]);
    }
    for path in ["scene.json", "existing.json", "small.glb"] {
        reject(&["simplify", "scene.json", "--chord-mm", "0.5", "-o", path]);
    }
    reject(&[
        "simplify",
        "scene.json",
        "--chord-mm",
        "0.5",
        "--keep",
        "missing",
        "-o",
        "small.json",
    ]);
    reject(&["simplify", "scene.json", "-o", "small.json"]);
    reject(&["simplify", "scene.json", "--chord-mm", "0.5"]);
    reject(&["simplify", "--chord-mm", "0.5", "-o", "small.json"]);
}
