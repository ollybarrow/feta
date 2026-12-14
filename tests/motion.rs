use feta::inspect::part_bounds;
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn invoke(dir: &Path, args: &[&str], ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}
#[test]
fn authored_failure_repair_replay_pose_and_no_clobber() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("source.json"),
        include_bytes!("../examples/motion/scene.json"),
    )
    .unwrap();
    fs::write(
        d.join("plan.json"),
        include_bytes!("../examples/motion/plan.json"),
    )
    .unwrap();
    let run = |args: &[&str], ok| invoke(d, args, ok);
    run(
        &["animate", "source.json", "plan.json", "-o", "fail"],
        false,
    );
    assert!(!d.join("fail/model.glb").exists());
    assert!(d.join("fail/report.json").exists());
    let args = [
        "animate",
        "source.json",
        "plan.json",
        "--repair",
        "-o",
        "out",
    ];
    assert_eq!(run(&args, true)["repaired"], true);
    run(&args, false);
    run(
        &["animate", "source.json", "out/motion.json", "-o", "replay"],
        true,
    );
    assert_eq!(
        fs::read(d.join("out/model.glb")).unwrap(),
        fs::read(d.join("replay/model.glb")).unwrap()
    );
    let pose = ["pose", "out/model.glb", "--time", "1", "-o", "peak.glb"];
    run(&pose, true);
    run(&pose, false);
    let parts = part_bounds(&d.join("peak.glb")).unwrap();
    let slide = parts.iter().find(|b| b.name == "slide").unwrap();
    assert!((slide.max[0] - 0.85).abs() < 1e-5);
}
#[test]
fn overrides_regenerate_bare_scene_or_snapshot_and_validate_duplicates() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let orig = include_bytes!("../examples/motion/scene.json");
    let scene: Value = serde_json::from_slice(orig).unwrap();
    let mut params: Value =
        serde_json::from_slice(include_bytes!("../examples/motion/plan.json")).unwrap();
    params
        .as_object_mut()
        .unwrap()
        .retain(|k, _| k == "dimensions" || k == "parameters");
    fs::write(d.join("scene.json"), orig).unwrap();
    fs::write(d.join("snapshot.json"), json!({"scene":scene}).to_string()).unwrap();
    fs::write(d.join("parameters.json"), params.to_string()).unwrap();
    for (source, out) in [
        ("scene.json", "resized.json"),
        ("snapshot.json", "copy.json"),
    ] {
        invoke(
            d,
            &[
                "parametric",
                source,
                "parameters.json",
                "--set",
                "width=0.4",
                "-o",
                out,
            ],
            true,
        );
        let model: Value = serde_json::from_slice(&fs::read(d.join(out)).unwrap()).unwrap();
        let scene = if source == "scene.json" {
            &model
        } else {
            &model["scene"]
        };
        assert_eq!(scene["parts"][1]["shape"]["size"][1], 0.4);
        assert_eq!(scene["parts"][2]["shape"]["center"][1], -0.22);
    }
    fs::write(d.join("bad.json"), r#"{"parameters":{"x":1,"x":2}}"#).unwrap();
    invoke(
        d,
        &["parametric", "scene.json", "bad.json", "-o", "bad-out.json"],
        false,
    );
    assert!(!d.join("bad-out.json").exists());
}

#[test]
fn animated_fbx_honours_repair_and_replays_the_resolved_plan() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("source.json"),
        include_bytes!("../examples/motion/scene.json"),
    )
    .unwrap();
    fs::write(
        d.join("plan.json"),
        include_bytes!("../examples/motion/plan.json"),
    )
    .unwrap();
    let run = |args: &[&str], ok| invoke(d, args, ok);
    run(
        &[
            "animate",
            "source.json",
            "plan.json",
            "--fbx",
            "-o",
            "failed",
        ],
        false,
    );
    assert!(d.join("failed/report.json").is_file());
    assert!(!d.join("failed/model.fbx").exists());
    let args = [
        "animate",
        "source.json",
        "plan.json",
        "--fbx",
        "--repair",
        "-o",
        "fixed",
    ];
    let report = run(&args, true);
    assert_eq!(report["repaired"], true);
    assert_eq!(report["path"], json!(Path::new("fixed").join("model.fbx")));
    run(&args, false);
    let file = fs::read_to_string(d.join("fixed/model.fbx")).unwrap();
    assert!(file.contains("AnimationCurve:") && file.contains("Model::slide"));
    assert!(!d.join("fixed/model.glb").exists());
    run(
        &[
            "animate",
            "source.json",
            "fixed/motion.json",
            "--fbx",
            "-o",
            "replay",
        ],
        true,
    );
    assert_eq!(
        file,
        fs::read_to_string(d.join("replay/model.fbx")).unwrap()
    );
    run(
        &[
            "animate",
            "source.json",
            "plan.json",
            "--standard",
            "--fbx",
            "-o",
            "invalid",
        ],
        false,
    );
    assert!(!d.join("invalid").exists());
}
