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
fn plan_save_resume_and_run_in_fresh_processes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    plate(dir);
    write(dir, "options.json", &json!({"domains":[]}));
    let plan = run(
        dir,
        &[
            "plan",
            "Check this plate",
            "--args",
            "options.json",
            "--scene",
            "plate.json",
        ],
        true,
    );
    assert_eq!(plan["inferredDomains"], false);
    assert!(plan["workflow"].is_object());
    write(dir, "plan.json", &plan);
    write(dir, "workflow.json", &plan["workflow"]);
    let pending = run(dir, &["workflow", "plan.json"], false);
    assert_eq!(pending["status"], "needs_input");
    write(
        dir,
        "save.json",
        &json!({
            "project":"plate","brief":plan["brief"],"workflow":plan["workflow"],
            "decisions":["Round corners later"],"tasks":["Check thickness"]
        }),
    );
    let saved = run(
        dir,
        &["memory", "save", "save.json", "--scene", "plate.json"],
        true,
    );
    assert_eq!(saved["projectRevision"], 1);
    let list = run(
        dir,
        &["memory", "list", "--offset", "0", "--limit", "1"],
        true,
    );
    assert_eq!(list["total"], 1);
    write(
        dir,
        "update.json",
        &json!({"project":"plate","ifProjectRevision":1,"tasks":[]}),
    );
    run(dir, &["memory", "save", "update.json"], true);
    let summary = run(dir, &["memory", "resume", "plate"], true);
    assert_eq!(summary["tasks"], json!([]));
    assert!(summary.get("scene").is_none());
    let resumed = run(
        dir,
        &[
            "memory",
            "resume",
            "plate",
            "--revision",
            "1",
            "--include-scene",
        ],
        true,
    );
    assert_eq!(resumed["tasks"][0], "Check thickness");
    write(dir, "project.json", &resumed);
    write(dir, "restored.json", &resumed["scene"]);
    write(
        dir,
        "inputs.json",
        &json!({"scale":{"unit":"mm","expectedSize":[100,10,60]}}),
    );
    for file in ["plan.json", "workflow.json", "project.json"] {
        let report = run(
            dir,
            &[
                "workflow",
                file,
                "--scene",
                "restored.json",
                "--inputs",
                "inputs.json",
            ],
            true,
        );
        assert_eq!(report["status"], "completed");
    }
    write(
        dir,
        "inputs.json",
        &json!({"scale":{"unit":"m","expectedSize":[100,10,60]}}),
    );
    let failed = run(
        dir,
        &[
            "workflow",
            "plan.json",
            "--scene",
            "restored.json",
            "--inputs",
            "inputs.json",
        ],
        false,
    );
    assert_eq!(failed["status"], "failed");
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
