use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn run(dir: &Path, args: &[&str], ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}
fn read(dir: &Path, file: &str) -> Value {
    serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap()
}

#[test]
fn opposite_and_same_direction_replay_identically() {
    for (data, kind, sign) in [
        (
            include_str!("../examples/mechanics/gears.json"),
            "spur",
            -1.,
        ),
        (
            include_str!("../examples/mechanics/belt.json"),
            "open_loop",
            1.,
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::write(d.join("design.json"), data).unwrap();
        let args = ["understand", "design.json", "-o", "out"];
        let result = run(d, &args, true);
        assert_eq!(result["movingParts"], 4);
        run(d, &args, false);
        let pair = &read(d, "out/assembly.json")["features"][0];
        assert_eq!(pair["kind"], kind);
        assert_eq!(pair["driver"]["teeth"], 16);
        assert_eq!(pair["driven"]["teeth"], 24);
        assert_eq!(pair["ratio"], sign * 2. / 3.);
        assert_eq!(read(d, "out/report.json")["pass"], true);
        run(
            d,
            &[
                "animate",
                "out/source.glb",
                "out/motion.json",
                "-o",
                "replay",
            ],
            true,
        );
        assert_eq!(
            fs::read(d.join("out/model.glb")).unwrap(),
            fs::read(d.join("replay/model.glb")).unwrap()
        );
        run(d, &["understand", "out/model.glb", "-o", "nested"], false);
        assert!(!d.join("nested").exists());
    }
}

fn scene(d: &Path, shapes: Vec<Value>) {
    let parts: Vec<_> = shapes
        .into_iter()
        .enumerate()
        .map(|(i, shape)| json!({"name":format!("p{i}"),"shape":shape,"color":"#223355"}))
        .collect();
    fs::write(
        d.join("design.json"),
        json!({"version":1,"name":"test","parts":parts}).to_string(),
    )
    .unwrap();
}

fn block(center: [f64; 3], size: [f64; 3]) -> Value {
    json!({"type":"box","center":center,"size":size})
}

#[test]
fn no_positive_evidence_means_no_clip() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    scene(d, vec![block([0.; 3], [1.; 3])]);
    run(
        d,
        &["build", "design.json", "--standard", "-o", "block.glb"],
        true,
    );
    let result = run(
        d,
        &["understand", "block.glb", "--split", "-o", "out"],
        true,
    );
    assert_eq!(result["recognized"], false);
    assert_eq!(result["movingParts"], 0);
    assert!(!d.join("out/model.glb").exists());
    assert!(!d.join("out/proposal.json").exists());
}

#[test]
fn unlabeled_two_wheeler_has_nested_steering_and_a_rear_pivot() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut parts = vec![block([0., 1., 1.25], [0.88, 0.11, 0.11])];
    for z in [0., 4.] {
        parts.push(json!({"type":"lathe","origin":[0,1,z],"axis":[1,0,0],
            "profile":[[-0.1,0.7],[-0.1,1],[0.1,1],[0.1,0.7]],"closed":true,"segments":32}));
    }
    for x in [-0.3, 0.3] {
        parts.extend([
            block([x, 2.25, 4.], [0.11, 1.42, 0.11]),
            block([x, 1.32, 4.], [0.15, 0.68, 0.15]),
            block([x, 1., 0.625], [0.13, 0.13, 1.25]),
            block([x, 1.63, 0.1], [0.15, 0.78, 0.15]),
            block([x, 1.1, 0.1], [0.09; 3]),
            block([x, 2.15, 0.1], [0.09; 3]),
        ]);
    }
    scene(d, parts);
    run(
        d,
        &["understand", "design.json", "--analysis-only", "-o", "scan"],
        true,
    );
    assert!(!d.join("scan/model.glb").exists());
    let assembly = read(d, "scan/assembly.json");
    let features = assembly["features"].as_array().unwrap();
    assert_eq!(
        features.iter().filter(|f| f["kind"] == "shock").count(),
        2,
        "{assembly}"
    );
    for carrier in ["fork", "swingarm"] {
        assert!(
            features
                .iter()
                .any(|f| f["kind"] == "wheel" && f["parent"] == carrier),
            "{assembly}"
        );
    }
    run(
        d,
        &[
            "animate",
            "scan/source.glb",
            "scan/proposal.json",
            "-o",
            "clip",
        ],
        true,
    );
    assert_eq!(read(d, "clip/report.json")["pass"], true);
}
