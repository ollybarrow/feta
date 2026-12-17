#[path = "engineer/kernel.rs"]
mod kernel;

use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const SLIDE: &str = include_str!("../examples/cad/solved-slide.json");
const PLAN: &str = include_str!("../examples/cad/slide-repair.json");

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("design.json"), SLIDE).unwrap();
    fs::write(dir.path().join("goals.json"), PLAN).unwrap();
    dir
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn run(root: &Path, command: &str, offline: bool, ok: bool) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    if offline {
        cmd.env("FETA_CAD_PYTHON", root.join("no-python"));
    }
    let output = cmd
        .current_dir(root)
        .args(command.split_ascii_whitespace())
        .args(["design.json", "goals.json", "-o", "out"])
        .output()
        .unwrap();
    assert_eq!(output.status.success(), ok, "{output:?}");
    if !ok {
        let fault: Value = serde_json::from_slice(&output.stderr).unwrap();
        let message = fault["error"]["message"].as_str().unwrap();
        assert!(!message.contains("FETA_CAD_PYTHON"), "{message}");
    }
}

#[test]
fn invalid_plans_fail_before_launching_the_kernel() {
    let dir = fixture();
    let root = dir.path();
    let goals = root.join("goals.json");
    let original = read(&goals);
    let range = &original["variables"]["stop_x"];
    let check = &original["checks"][0];
    let reject = |plan: &Value| {
        fs::write(&goals, plan.to_string()).unwrap();
        run(root, "engineer", true, false);
        assert!(!root.join("out").exists(), "{plan}");
    };
    for (path, value) in [
        ("/max_attempts", json!(0)),
        ("/max_attempts", json!(33)),
        ("/variables", json!({})),
        ("/variables", json!({"missing":range})),
        (
            "/variables",
            json!({"guide_offset":{"min":10,"max":20,"step":0.5}}),
        ),
        ("/variables/stop_x/min", json!(54)),
        ("/variables/stop_x/step", json!(0)),
        ("/variables/stop_x/step", json!(-1)),
        ("/checks/0/metric", json!("unknown")),
        ("/checks/0/part", json!("block")), // An intermediate body, absent from outputs.
        ("/checks", json!([check, check])),
    ] {
        let mut plan = original.clone();
        *plan.pointer_mut(path).unwrap() = value;
        reject(&plan);
    }
    for field in ["dimensions", "edits", "constraints", "repairs"] {
        let mut plan = original.clone();
        plan["motion"][field] = json!([]);
        reject(&plan);
    }
    reject(&json!({"max_attempts":3,"variables":original["variables"]}));
}

#[test]
fn existing_output_is_untouched() {
    let dir = fixture();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("report.json"), "protected").unwrap();
    run(dir.path(), "cad engineer", true, false);
    assert_eq!(
        fs::read_to_string(out.join("report.json")).unwrap(),
        "protected"
    );
    assert_eq!(fs::read_dir(out).unwrap().count(), 1);
}

#[test]
fn exhausted_dimension_search_reports_each_distinct_setting_offline() {
    let dir = fixture();
    let root = dir.path();
    let mut source = read(&root.join("design.json"));
    source["constraints"] =
        json!([{"label":"Unreachable datum","left":"$stop_x","op":">","right":100}]);
    fs::write(root.join("design.json"), source.to_string()).unwrap();
    run(root, "engineer", true, false);
    let report = read(&root.join("out/report.json"));
    assert_eq!(report["stop_reason"], "search_exhausted");
    let attempts = report["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 5);
    assert_eq!(attempts[2]["method"], "extrapolate");
    assert_eq!(attempts[2]["parameters"]["stop_x"], 53.);
    assert!(attempts
        .iter()
        .all(|a| a["failures"][0]["kind"] == "dimension_constraint"));
}
