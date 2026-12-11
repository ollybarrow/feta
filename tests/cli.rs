use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn invoke(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

#[test]
fn native_cli_roundtrips_its_exports_from_a_clean_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let fixture = include_str!("../examples/submarine.json");
    fs::write(dir.join("scene.json"), fixture).unwrap();
    for (verb, file) in [
        ("build", "ship.glb"),
        ("build", "saved.json"),
        ("preview", "view.png"),
    ] {
        let run = invoke(dir, &[verb, "scene.json", "-o", file]);
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let summary: Value = serde_json::from_slice(&run.stdout).unwrap();
        assert_eq!(
            summary["bytes"],
            fs::metadata(dir.join(file)).unwrap().len()
        );
    }
    assert!(fs::read(dir.join("ship.glb")).unwrap().starts_with(b"glTF"));
    assert!(fs::read(dir.join("view.png"))
        .unwrap()
        .starts_with(b"\x89PNG\r\n\x1a\n"));
    let original = invoke(dir, &["inspect", "scene.json"]);
    assert!(original.status.success());
    assert_eq!(
        original.stdout,
        invoke(dir, &["inspect", "saved.json"]).stdout
    );

    // Failed replacement must leave an existing export readable.
    fs::write(
        dir.join("empty.json"),
        r#"{"version":1,"name":"empty","parts":[]}"#,
    )
    .unwrap();
    let bytes = fs::read(dir.join("ship.glb")).unwrap();
    let failed = invoke(dir, &["build", "empty.json", "-o", "ship.glb"]);
    assert!(!failed.status.success());
    assert_eq!(bytes, fs::read(dir.join("ship.glb")).unwrap());
}
