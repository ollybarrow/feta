use super::{plate, run, write};
use serde_json::json;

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
