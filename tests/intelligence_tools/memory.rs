use super::{block, server};
use serde_json::json;
use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn memory_search_is_ranked_separate_and_explicit() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path();
    let save = json!({"op":"remember_solution","args":{"title":"Slide clearance","solution":"Move the stop by 2 mm",
            "payload":{"stop":47},"tags":["Rail","repair"],"includeScene":true,"ifRevision":1}});
    let results = server(
        root,
        None,
        &[
            json!({"op":"put","args":{"part":block()}}),
            save,
            json!({"op":"remember_solution","args":{"title":"Another","solution":"Improve slide clearance","tags":["rail","repair"]}}),
        ],
    );
    let id = &results[1]["result"]["id"];
    assert_eq!(id, "solution-1");
    assert_eq!(results[2]["result"]["revision"], 1);
    let replies = server(
        root,
        None,
        &[
            json!({"op":"retrieve_designs","args":{"query":"SLIDE clearance","tags":["RAIL"],"limit":1}}),
            json!({"op":"retrieve_designs","args":{"id":id}}),
            json!({"op":"retrieve_designs","args":{"id":"solution-2"}}),
            json!({"op":"retrieve_designs","args":{"tags":["rail","missing"]}}),
            json!({"op":"inspect"}),
        ],
    );
    let ranked = &replies[0]["result"];
    assert_eq!(ranked["total"], 2);
    assert_eq!(ranked["matches"].as_array().unwrap().len(), 1);
    assert_eq!(&ranked["matches"][0]["id"], id);
    assert!(ranked["matches"][0].get("scene").is_none());
    let full = &replies[1]["result"];
    assert_eq!(full["payload"]["stop"], 47);
    assert_eq!(full["scene"]["parts"][0]["name"], "rail");
    assert_eq!(full["sourceRevision"], 1);
    assert_eq!(full["revision"], 0);
    assert!(replies[2]["result"].get("scene").is_none());
    assert_eq!(replies[3]["result"]["total"], 0);
    assert_eq!(replies[4]["result"]["parts"], 0);

    let second = root.join("separate");
    let other = server(&second, None, &[json!({"op":"retrieve_designs"})]);
    assert_eq!(other[0]["result"]["total"], 0);
    assert!(!second.exists());
}

#[test]
fn invalid_requests_do_not_write_or_read_arbitrary_files() {
    let dir = tempfile::tempdir().unwrap();
    let msgs = [
        json!({"op":"remember_solution","args":{"title":"Bad","solution":"test","ifRevision":42}}),
        json!({"op":"remember_solution","args":{"title":"Bad","solution":"","path":"x"}}),
        json!({"op":"remember_solution","args":{"title":"Bad","solution":"test","tags":["A","a"]}}),
        json!({"op":"remember_solution","args":{"title":"Big","solution":"a","payload":{"sample":"a".repeat(2<<20)}}}),
        json!({"op":"retrieve_designs","args":{"id":"../solution-1"}}),
        json!({"op":"retrieve_designs","args":{"id":"solution-1","limit":1}}),
        json!({"op":"retrieve_designs","args":{"query":" "}}),
        json!({"op":"retrieve_designs","args":{"limit":21}}),
        json!({"op":"spawn_specialist","args":{"role":"review","backend":"worker","task":"Review the design"}}),
    ];
    let replies = server(dir.path(), None, &msgs);
    assert!(replies.iter().all(|r| r["ok"] == false), "{replies:?}");
    assert_eq!(replies[0]["error"]["code"], "revision_conflict");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    let disabled = server(Path::new("off"), None, &[json!({"op":"retrieve_designs"})]);
    assert!(disabled[0]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("disabled"));
}

#[test]
fn concurrent_writers_publish_distinct_complete_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::thread::scope(|scope| {
        for i in 0..6 {
            scope.spawn(move || {
                let args = json!({"title":format!("Design {i}"),"solution":"Saved"});
                let msg = json!({"op":"remember_solution","args":args});
                let reply = server(root, None, &[msg]);
                assert_eq!(reply[0]["ok"], true);
            });
        }
    });
    let replies = server(
        root,
        None,
        &[json!({"op":"retrieve_designs","args":{"limit":10}})],
    );
    let results = &replies[0]["result"];
    assert_eq!(results["total"], 6);
    assert_eq!(results["skipped"], 0);
    let titles: BTreeSet<_> = results["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles.len(), 6);
}

#[cfg(unix)]
#[test]
fn memory_does_not_follow_links_to_foreign_records() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = root.join("solutions-v1");
    let foreign = root.join("foreign");
    fs::create_dir(&foreign).unwrap();
    let save = json!({"op":"remember_solution","args":{"title":"Saved","solution":"Stored"}});
    symlink(&foreign, &store).unwrap();
    assert_eq!(server(root, None, &[save])[0]["ok"], false);
    assert_eq!(fs::read_dir(&foreign).unwrap().count(), 0);
    fs::remove_file(&store).unwrap();
    fs::create_dir(&store).unwrap();
    fs::write(foreign.join("secret"), "hello").unwrap();
    symlink(foreign.join("secret"), store.join("solution-1.jsonl")).unwrap();
    let messages = [
        json!({"op":"retrieve_designs"}),
        json!({"op":"retrieve_designs","args":{"id":"solution-1"}}),
    ];
    let replies = server(root, None, &messages);
    assert_eq!(replies[0]["result"]["skipped"], 1);
    assert_eq!(replies[1]["ok"], false);
}
