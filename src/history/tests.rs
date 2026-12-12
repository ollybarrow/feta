use super::*;
use serde_json::json;
use std::sync::Barrier;
use tempfile::TempDir;

fn design() -> Snapshot {
    serde_json::from_value(json!({
        "scene":{"name":"Rig","version":1,"parts":[
            {"name":"plate","shape":{"type":"box","size":[1,2,3]}},
            {"name":"frame","shape":{"type":"box","size":[4,5,6]}}
        ]},
        "groups":{"kit":{"role":"support","members":["plate","frame"]}}
    }))
    .unwrap()
}

fn project() -> (TempDir, Store) {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::init(&tmp.path().join("rig"), &design()).unwrap();
    (tmp, store)
}

#[test]
fn history_reuses_parts_and_never_moves_the_original_head() {
    let (_tmp, store) = project();
    let count = || fs::read_dir(store.root.join("objects")).unwrap().count();
    assert_eq!(count(), 3);
    store.branch("v_2-blue", 1).unwrap();
    let mut next = design();
    next.scene.parts[0].color = Some("#223344".into());
    next.groups.get_mut("kit").unwrap().role = "brace".into();
    assert_eq!(store.commit("v_2-blue", 1, &next, "Blue", None), Ok(2));
    assert_eq!(count(), 5);
    let reopened = Store::open(&store.root).unwrap();
    assert_eq!(reopened.resolve("main"), Ok(1));
    assert_eq!(reopened.read(1).unwrap(), design());
    assert_eq!(reopened.read(2).unwrap(), next);
    assert_eq!(
        reopened.commit("v_2-blue", 2, &design(), "Return", None),
        Ok(3)
    );
    assert_eq!(count(), 5);
    assert!(Store::init(&store.root, &design()).is_err());
}

#[test]
fn history_follows_both_parents_and_rejects_ambiguous_bases() {
    let (_tmp, store) = project();
    store.branch("blue", 1).unwrap();
    let commit = |branch, head, merge| {
        store
            .commit(branch, head, &design(), "Change", merge)
            .unwrap()
    };
    let a = commit("main", 1, None);
    let b = commit("blue", 1, None);
    let c = commit("main", a, Some(b));
    let d = commit("blue", b, Some(a));
    assert_eq!(store.base(a, b), Ok(1));
    assert_eq!(store.base(c, b), Ok(b));
    assert!(store.base(c, d).unwrap_err().contains("ambiguous"));
    let rows = store.log(c).unwrap();
    assert_eq!(
        rows[0],
        json!({"revision":c,"message":"Change","parents":[a,b]})
    );
    assert_eq!(rows.as_array().unwrap().len(), 4);
}

#[test]
fn two_writers_on_one_parent_cannot_lose_an_update() {
    let (_tmp, store) = project();
    let start = Barrier::new(2);
    let publish = || {
        let writer = Store::open(&store.root).unwrap();
        start.wait();
        writer.commit("main", 1, &design(), "Concurrent", None)
    };
    let result = std::thread::scope(|s| {
        let other = s.spawn(publish);
        [publish(), other.join().unwrap()]
    });
    assert_eq!(
        result
            .iter()
            .filter(|r| r.as_ref().is_ok_and(|id| *id == 2))
            .count(),
        1
    );
    assert_eq!(
        result
            .iter()
            .filter(|r| r.as_ref().is_err_and(|e| e.contains("stale")))
            .count(),
        1
    );
    assert_eq!(store.resolve("main"), Ok(2));
}

#[test]
fn invalid_refs_or_missing_history_are_not_silently_accepted() {
    let (_tmp, store) = project();
    for name in ["main", "..", "sub/folder", "bad space", "4", "+3", ""] {
        assert!(store.branch(name, 1).is_err());
    }
    assert!(store.resolve("0").is_err());
    assert!(store.branch("new", 1000).is_err());
    assert!(store.commit("main", 1, &design(), "", None).is_err());
    assert!(store
        .commit("main", 1, &design(), "Missing", Some(99))
        .is_err());
    store.branch("blue", 1).unwrap();
    store.branch("green", 1).unwrap();
    fs::remove_file(store.entry(2)).unwrap();
    assert!(Store::open(&store.root).is_err());
}

#[test]
fn corruption_is_detected_before_use_or_reuse() {
    let (_tmp, store) = project();
    let objects = store.root.join("objects");
    let first = fs::read_dir(objects)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(&first, b"{}").unwrap();
    assert!(store.read(1).unwrap_err().contains("corrupt"));
    assert!(store.commit("main", 1, &design(), "Retry", None).is_err());
    assert_eq!(store.resolve("main"), Ok(1));
    assert_eq!(fs::read(&first).unwrap(), b"{}");
}

#[test]
fn simultaneous_commits_to_different_branches_both_publish() {
    let (_tmp, store) = project();
    store.branch("blue", 1).unwrap();
    let start = Barrier::new(2);
    let publish = |branch: &str| {
        let mut model = design();
        model.scene.name = branch.into();
        start.wait();
        store.commit(branch, 1, &model, branch, None).unwrap()
    };
    let (main, blue) = std::thread::scope(|s| {
        let other = s.spawn(|| publish("blue"));
        (publish("main"), other.join().unwrap())
    });
    assert_ne!(main, blue);
    for (name, revision) in [("main", main), ("blue", blue)] {
        assert_eq!(store.resolve(name), Ok(revision));
        assert_eq!(store.read(revision).unwrap().scene.name, name);
        assert_eq!(store.base(main, blue), Ok(1));
    }
}
