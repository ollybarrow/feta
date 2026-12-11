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

#[test]
fn wheel_audit_fails_on_a_misplaced_axle_even_when_count_and_floor_contact_pass() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut cart: Value = serde_json::from_str(include_str!("../examples/cart.json")).unwrap();
    fs::write(
        dir.join("dimensions.json"),
        include_str!("../examples/cart-measurements.json"),
    )
    .unwrap();
    for correct in [true, false] {
        if !correct {
            for p in cart["parts"].as_array_mut().unwrap() {
                if p["name"].as_str().unwrap().starts_with("wheel.back.") {
                    p["shape"]["center"][2] = serde_json::json!(-0.25);
                }
            }
        }
        fs::write(dir.join("cart.json"), cart.to_string()).unwrap();
        assert!(invoke(dir, &["build", "cart.json", "-o", "cart.glb"])
            .status
            .success());
        let run = invoke(dir, &["audit", "cart.glb", "dimensions.json"]);
        let report: Value = serde_json::from_slice(&run.stdout).unwrap();
        assert_eq!(run.status.success(), correct);
        assert_eq!(report["pass"], correct);
        let failures: Vec<_> = report["results"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["pass"] == false)
            .map(|r| r["label"].as_str().unwrap())
            .collect();
        if correct {
            assert!(failures.is_empty());
        } else {
            assert_eq!(failures, ["Rear station", "Wheelbase"]);
        }
    }
}
