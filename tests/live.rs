use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn live(root: &Path, args: &[&str], ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .arg("live")
        .arg(".")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn scene(root: &Path, round: &str, x: f64) {
    let dir = root.join("rounds").join(round);
    fs::create_dir_all(&dir).unwrap();
    let source = json!({"version":1,"name":"Workpiece","parts":[{
        "name":"knob","color":"#E67220","shape":{"type":"box","size":[x,1,1]}
    }]});
    fs::write(dir.join("scene.json"), source.to_string()).unwrap();
}

#[test]
fn exports_the_selected_snapshot_without_overwriting_files() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    scene(root, "01", 1.);
    scene(root, "02", 1.5);
    fs::write(
        root.join("rounds/01/review.json"),
        r#"{"accept":false,"issues":["Widen knob"]}"#,
    )
    .unwrap();
    let report = live(root, &["--frame", "1", "--json"], true);
    assert_eq!(report["project"]["frames"][0]["repair_count"], 1);
    assert_eq!(report["project"]["frames"][0]["issues"][0], "Widen knob");
    for args in [
        vec!["--frame", "1", "--export", "before.glb"],
        vec!["--frame", "1", "--defects", "--export", "issue.glb"],
        vec!["--select", "knob", "--export", "pick.glb"],
        vec!["--export", "after.glb"],
    ] {
        live(root, &args, true);
    }
    let before = fs::read(root.join("before.glb")).unwrap();
    for name in ["after.glb", "issue.glb"] {
        assert_ne!(before, fs::read(root.join(name)).unwrap());
    }
    live(root, &["--export", "before.glb"], false);
    assert_eq!(before, fs::read(root.join("before.glb")).unwrap());
    live(root, &["--frame", "0", "--json"], false);
    live(root, &["--frame", "3", "--json"], false);
    live(root, &["--owners", "--select", "knob", "--json"], false);
    live(root, &["pause"], false);
    assert!(!root.join("control.json").exists());
}

#[test]
fn browses_only_real_candidates_and_defaults_to_published_winner() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(
        root.join("status.json"),
        r#"{"winner":"01","status":"accepted"}"#,
    )
    .unwrap();
    scene(&root.join("candidates/01"), "01", 1.);
    scene(&root.join("candidates/02"), "seed", 1.);
    scene(&root.join("candidates/02"), "01", 1.25);
    let report = live(root, &["--json"], true);
    assert_eq!(report["project"]["candidate"], "01");
    assert_eq!(report["project"]["candidates"], json!(["01", "02"]));
    let alt = live(root, &["--candidate", "02", "--json"], true);
    assert_eq!(alt["project"]["frames"][0]["id"], "rounds/seed");
    assert_eq!(alt["frame"], 2);
    live(root, &["--candidate", "../01", "--json"], false);
    live(root, &["--candidate", "09", "--json"], false);
}

#[test]
fn swarm_only_captures_a_real_checkpoint_and_does_not_mix_outputs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    live(root, &["--swarm", "--movie", "new.mp4"], false);
    scene(root, "01", 1.);
    for args in [
        &["--swarm", "--json"][..],
        &["--swarm", "--compare"],
        &["--swarm", "--owners"],
        &["--movie", "new.mp4"],
        &["--swarm", "--export", "out.glb"],
        &["--swarm", "--snapshot", "preview.png", "--movie", "new.mp4"],
    ] {
        live(root, args, false);
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[cfg(not(feature = "live"))]
#[test]
fn headless_build_rejects_live_before_launching_workers() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("new");
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(["studio", "make a panel", "--live", "-o"])
        .arg(&target)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--features live"));
    assert!(!target.exists());
}

#[test]
fn checkpoint_geometry_uses_the_requested_format_even_when_a_glb_exists() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    scene(root, "01", 1.);
    scene(root, "02", 1.5);
    live(
        root,
        &["--frame", "1", "--export", "rounds/01/model.glb"],
        true,
    );
    let original = feta::operations::read_scene(&root.join("rounds/01/scene.json")).unwrap();
    for ext in ["step", "stp", "obj", "stl"] {
        let path = format!("frame.{ext}");
        live(root, &["--frame", "1", "--export", &path], true);
        let format = feta::exchange::Format::from_extension(ext).unwrap();
        assert_eq!(
            fs::read(root.join(&path)).unwrap(),
            format.encode(&original.meshes()).unwrap()
        );
        live(root, &["--export", &path], false);
    }
    live(root, &["--owners", "--export", "owners.step"], false);
    assert!(!root.join("owners.step").exists());
}
