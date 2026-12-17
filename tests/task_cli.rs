#[path = "task_cli/handoff.rs"]
mod handoff;

use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn run(dir: &Path, args: &[&str], success: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_MEMORY_DIR", dir.join("memory"))
        .env("FETA_UPDATE_CHECK", "0")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "{args:?} stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if success {
        assert!(output.stderr.is_empty());
    } else {
        let fault: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(fault["ok"], false);
        if output.stdout.is_empty() {
            return fault;
        }
    }
    serde_json::from_slice(&output.stdout).unwrap()
}

fn write(dir: &Path, file: &str, data: &Value) {
    fs::write(dir.join(file), serde_json::to_vec(data).unwrap()).unwrap();
}

fn plate(dir: &Path) {
    write(
        dir,
        "plate.json",
        &json!({
            "version":1,"name":"Plate","unit":"mm",
            "parts":[{"name":"base","shape":{"type":"box","size":[100,10,60]}}]
        }),
    );
}

#[test]
fn units_reports_measurements_and_exits_nonzero_on_mismatch() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    plate(dir);
    let report = run(
        dir,
        &[
            "units",
            "plate.json",
            "--unit",
            "cm",
            "--part",
            "base",
            "--expected",
            "10",
            "1",
            "6",
            "--tolerance",
            "0.01",
        ],
        true,
    );
    assert_eq!(report["unit"], "cm");
    assert_eq!(report["pass"], true);
    let mismatch = run(
        dir,
        &["units", "plate.json", "--expected", "10", "1", "6"],
        false,
    );
    assert_eq!(mismatch["pass"], false);
    assert!(!dir.join("memory").exists());
}

#[test]
fn rejects_duplicate_keys_and_conflicting_or_partial_options_before_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    plate(dir);
    fs::write(
        dir.join("twice.json"),
        r#"{"project":"a","project":"b","brief":"Plate"}"#,
    )
    .unwrap();
    write(
        dir,
        "save.json",
        &json!({"project":"plate","brief":"Plate","includeScene":false}),
    );
    for args in [
        &["memory", "save", "twice.json"][..],
        &["memory", "save", "save.json", "--scene", "plate.json"],
        &["memory", "resume", "plate", "--scene", "plate.json"],
        &["plan", "plate", "--args", "save.json"],
        &["units", "plate.json", "--unit", "mm", "--unit", "cm"],
        &["units", "plate.json", "--expected", "1", "2"],
        &["units", "plate.json", "--expected", "1", "2", "NaN"],
        &["workflow", "plate.json", "--inputs"],
    ] {
        assert_eq!(run(dir, args, false)["ok"], false, "{args:?}");
    }
    assert!(!dir.join("memory").exists());
}
