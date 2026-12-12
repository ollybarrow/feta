use std::{fs, process::Command};

pub(super) fn is_packed(bytes: &[u8]) -> bool {
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let doc: serde_json::Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
    doc["extensionsRequired"]
        .as_array()
        .is_some_and(|r| r.iter().any(|e| e == "EXT_meshopt_compression"))
}

#[test]
fn default_studio_compiles_and_renders_the_editable_scene_each_round() {
    let run = super::run("native");
    assert!(run.output.status.success(), "{}", run.error());
    assert_eq!(
        run.roles(),
        ["surveyor", "author", "finisher", "reviewer", "repair", "reviewer"]
    );
    let root = run.dir();
    let rebuild = root.join("test-rebuild.glb");
    for round in ["base-1", "01", "02"] {
        let dir = root.join("rounds").join(round);
        let output = Command::new(env!("CARGO_BIN_EXE_feta"))
            .arg("build")
            .arg(dir.join("scene.json"))
            .arg("-o")
            .arg(&rebuild)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let model = fs::read(dir.join("model.glb")).unwrap();
        assert!(is_packed(&model), "expected Packed in native round {round}");
        assert_eq!(fs::read(&rebuild).unwrap(), model);
        let image = fs::File::open(dir.join("views/hero.png")).unwrap();
        let decoded = png::Decoder::new(image).read_info().unwrap();
        assert!(decoded.info().width >= 384);
        for view in [
            "registered.png",
            "focal.png",
            "focal-01.png",
            "focal-02.png",
        ] {
            assert!(dir.join("views").join(view).is_file(), "{round} {view}");
        }
    }
    assert_ne!(
        fs::read(root.join("rounds/01/model.glb")).unwrap(),
        fs::read(&rebuild).unwrap()
    );
    assert_eq!(
        fs::read(root.join("model.glb")).unwrap(),
        fs::read(&rebuild).unwrap()
    );
    assert_eq!(
        fs::read(root.join("source/scene.json")).unwrap(),
        fs::read(root.join("rounds/02/scene.json")).unwrap()
    );
    for (i, round) in [(3, "01"), (5, "02")] {
        assert!(run.events[i]["images"].as_array().unwrap().iter().any(|p| p
            .as_str()
            .is_some_and(
                |s| std::path::Path::new(s).ends_with(format!("rounds/{round}/views/board.png"))
            )));
    }
}

#[test]
fn stale_outputs_cannot_satisfy_a_later_review() {
    for mode in ["stale-model", "stale-view", "copy-rejected"] {
        let r = super::run(mode);
        assert!(!r.output.status.success(), "{mode}");
        assert!(!r.dir().join("model.glb").exists());
        assert_eq!(
            r.roles().iter().filter(|&&s| s == "reviewer").count(),
            1,
            "{}: {}",
            mode,
            r.error()
        );
    }
}
