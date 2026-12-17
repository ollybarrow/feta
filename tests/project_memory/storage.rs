use super::{chat, save};
use serde_json::json;
use std::fs;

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
