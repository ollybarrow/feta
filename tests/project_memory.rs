//! Each call is a separate chat with an isolated user data directory.
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn chat(root: &Path, calls: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_feta"))
        .arg("serve")
        .env("FETA_MEMORY_DIR", root)
        .env("FETA_UPDATE_CHECK", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    for call in calls {
        writeln!(child.stdin.as_mut().unwrap(), "{call}").unwrap();
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let replies: Vec<_> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), calls.len());
    replies
}

fn save(args: Value) -> Value {
    json!({"op":"save_project","args":args})
}

#[test]
fn handoff_preserves_omitted_data_and_never_autoexecutes_or_loads_geometry() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let workflow = json!({"steps":[{"op":"remove","args":{"name":"rail"}}]});
    let initial = chat(
        root,
        &[
            json!({"op":"put","args":{"part":{"name":"rail","unit":"mm","shape":{"type":"box","size":[100,10,60]}}}}),
            save(
                json!({"project":"rail","brief":"Machine a rail","decisions":["Aluminium"],
            "dimensions":[{"name":"width","value":100,"unit":"mm"}],
            "tasks":["Review fit"],"workflow":workflow,"includeScene":true,"ifRevision":1}),
            ),
            json!({"op":"inspect"}),
        ],
    );
    assert_eq!(initial[1]["result"]["projectRevision"], 1, "{initial:?}");
    assert_eq!(initial[1]["result"]["hasScene"], true);
    assert_eq!(initial[2]["result"]["parts"], 1);

    let resume = json!({"op":"resume_project","args":{"project":"rail","includeScene":true}});
    let replies = chat(
        root,
        &[
            json!({"op":"resume_project","args":{"project":"rail"}}),
            save(json!({"project":"rail","tasks":["Confirm stock"],"ifProjectRevision":1})),
            resume.clone(),
            json!({"op":"inspect"}),
            save(
                json!({"project":"rail","ifProjectRevision":2,"tasks":[],"workflow":{},"includeScene":false}),
            ),
            resume,
            json!({"op":"resume_project","args":{"project":"rail","projectRevision":1,"includeScene":true}}),
        ],
    );
    assert!(replies[0]["result"].get("scene").is_none());
    assert_eq!(replies[0]["result"]["hasScene"], true);
    let updated = &replies[2]["result"];
    assert_eq!(updated["revision"], 0);
    assert_eq!(updated["sourceRevision"], 1);
    assert_eq!(updated["projectRevision"], 2);
    assert_eq!(updated["tasks"], json!(["Confirm stock"]));
    assert_eq!(updated["decisions"], json!(["Aluminium"]));
    assert_eq!(updated["dimensions"][0]["unit"], "mm");
    assert_eq!(updated["dimensions"][0]["value"], 100.0);
    assert_eq!(updated["workflow"], workflow);
    assert_eq!(updated["scene"]["parts"][0]["shape"]["size"][0], 0.1);
    assert_eq!(replies[3]["result"]["parts"], 0);
    assert_eq!(replies[5]["result"]["tasks"], json!([]));
    assert_eq!(replies[5]["result"]["hasScene"], false);
    assert_eq!(replies[5]["result"]["hasWorkflow"], false);
    assert_eq!(replies[6]["result"]["latestProjectRevision"], 3);
    assert_eq!(replies[6]["result"]["tasks"][0], "Review fit");
    assert_eq!(replies[6]["result"]["scene"], updated["scene"]);
}

#[test]
fn only_one_concurrent_update_can_win() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let create = save(json!({"project":"a","brief":"Initial"}));
    let replies = chat(root, &[create.clone(), create]);
    assert_eq!(replies[0]["ok"], true);
    assert_eq!(replies[1]["error"]["code"], "project_revision_conflict");
    let results = std::thread::scope(|scope| {
        let writers: Vec<_> = (0..5)
            .map(|i| {
                scope.spawn(move || {
                    let update = save(
                        json!({"project":"a","ifProjectRevision":1,"tasks":[format!("task {i}")]}),
                    );
                    chat(root, &[update]).pop().unwrap()
                })
            })
            .collect();
        writers
            .into_iter()
            .map(|w| w.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(results.iter().filter(|r| r["ok"] == true).count(), 1);
    for error in results.iter().filter(|r| r["ok"] == false) {
        assert_eq!(error["error"]["code"], "project_revision_conflict");
        assert_eq!(error["error"]["report"]["projectRevision"], 2);
    }
    let check = chat(
        root,
        &[json!({"op":"resume_project","args":{"project":"a"}})],
    );
    let winner = results.iter().position(|r| r["ok"] == true).unwrap();
    assert_eq!(check[0]["result"]["tasks"][0], format!("task {winner}"));
}

#[test]
fn rejects_invalid_or_stale_data_before_writing_and_respects_memory_policy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("unused");
    let calls = [
        save(json!({"project":"a","brief":"test","ifRevision":1})),
        save(json!({"project":"a","brief":"test","ifProjectRevision":1})),
        save(json!({"project":"../x","brief":"test"})),
        save(json!({"project":"a","brief":"test","path":"x"})),
        save(json!({"project":"a","brief":"test","includeScene":true})),
        save(json!({"project":"a","brief":"test","tasks":[" "]})),
        save(json!({"project":"a","tasks":["test"]})),
        save(json!({"project":"a","brief":"test","dimensions":[["x",1,"mm"]]})),
        save(
            json!({"project":"a","brief":"test","dimensions":[{"name":"x","value":1,"unit":"bogus"}]}),
        ),
        save(
            json!({"project":"a","brief":"test","dimensions":[{"name":"x","value":1,"unit":"in"},{"name":"X","value":2,"unit":"m"}]}),
        ),
        save(json!({"project":"a","brief":"test","workflow":{"blob":"x".repeat(2<<20)}})),
        json!({"op":"resume_project","args":{"project":".."}}),
        json!({"op":"resume_project","args":{"project":"unknown"}}),
        json!({"op":"list_projects","args":{"limit":33}}),
    ];
    let replies = chat(&root, &calls);
    assert!(replies.iter().all(|r| r["ok"] == false));
    assert_eq!(replies[0]["error"]["code"], "revision_conflict");
    assert_eq!(replies[1]["error"]["code"], "project_revision_conflict");
    assert_eq!(
        chat(&root, &[json!({"op":"list_projects"})])[0]["result"]["total"],
        0
    );
    assert!(!root.exists());
    for setting in ["off", "relative"] {
        let replies = chat(
            Path::new(setting),
            &[
                save(json!({"project":"a","brief":"test"})),
                json!({"op":"resume_project","args":{"project":"a"}}),
                json!({"op":"list_projects"}),
            ],
        );
        assert!(replies.iter().all(|r| r["ok"] == false));
    }
}

#[test]
fn pages_excerpts_and_skips_corrupt_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    chat(
        root,
        &[
            save(json!({"project":"z","brief":"Zed"})),
            save(json!({"project":"a","brief":"Alpha","tasks":["Check parts"]})),
            save(json!({"project":"b","brief":"Beta"})),
        ],
    );
    fs::write(root.join("projects-v1/project-b/1.json"), b"broken").unwrap();
    let replies = chat(
        root,
        &[
            json!({"op":"list_projects","args":{"limit":2}}),
            json!({"op":"list_projects","args":{"offset":2}}),
            save(json!({"project":"b","ifProjectRevision":1,"brief":"Replacement"})),
        ],
    );
    let page = &replies[0]["result"];
    assert_eq!(page["total"], 3);
    assert_eq!(page["skipped"], 1);
    assert_eq!(page["projects"][0]["project"], "a");
    assert_eq!(page["projects"][0]["openTasks"], 1);
    assert_eq!(page["nextOffset"], 2);
    assert_eq!(replies[1]["result"]["projects"][0]["project"], "z");
    assert_eq!(replies[2]["ok"], false);
}

#[cfg(unix)]
#[test]
fn refuses_symlinked_project_subdirectories_and_revisions() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("projects-v1/project-a");
    fs::create_dir_all(&path).unwrap();
    symlink(&path, root.join("projects-v1/project-b")).unwrap();
    symlink(root.join("missing"), path.join("1.json")).unwrap();
    let replies = chat(
        root,
        &[
            json!({"op":"resume_project","args":{"project":"a"}}),
            save(json!({"project":"a","ifProjectRevision":1,"brief":"New"})),
            save(json!({"project":"b","brief":"Alias"})),
        ],
    );
    assert!(replies.iter().all(|r| r["ok"] == false));
    assert_eq!(fs::read_dir(path).unwrap().count(), 1);
}
