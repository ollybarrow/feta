use super::*;
use crate::project::Group;
use serde_json::json;

fn model(names: &str) -> Snapshot {
    let parts: Vec<_> = names
        .chars()
        .map(|name| {
            json!({
                "name":name.to_string(),
                "shape":{"type":"box","center":[name as u32,0,0],"size":[1,2,3]}
            })
        })
        .collect();
    serde_json::from_value(json!({"scene":{"version":1,"name":"Fixture","parts":parts}})).unwrap()
}

fn grouped(names: &str) -> Snapshot {
    let mut s = model(names);
    s.groups.insert(
        "pair".into(),
        Group {
            role: "supports".into(),
            members: names
                .chars()
                .filter(|c| *c == 'A' || *c == 'B')
                .map(|c| c.to_string())
                .collect(),
            parent: None,
            locked: false,
        },
    );
    s
}

fn variants(base: &Snapshot, source: &Snapshot) -> (tempfile::TempDir, Store) {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::init(&temp.path().join("fixture"), base).unwrap();
    store.branch("source", 1).unwrap();
    store.commit("source", 1, source, "Change", None).unwrap();
    (temp, store)
}

#[test]
fn incoming_reorder_and_insert_survive_whole_merge() {
    let source = model("BCA");
    let (_tmp, store) = variants(&model("AB"), &source);
    let rev = merge(&store, "main", "source", None).unwrap();
    assert_eq!(store.read(rev).unwrap(), source);
    assert_eq!(store.log(rev).unwrap()[0]["parents"], json!([1, 2]));
}

#[test]
fn incoming_order_keeps_local_changes_and_interleaves_additions() {
    let mut ours = model("ABCX");
    ours.scene.parts[1].color = Some("#009900".into());
    let mut want = model("BCYAX");
    want.scene.parts[0].color = Some("#009900".into());
    let actual = combine(&model("ABC"), &ours, &model("BCYA"), None).unwrap();
    assert_eq!(actual, want);
    let simultaneous = combine(&model("ABC"), &model("AXBC"), &model("AYBC"), None).unwrap();
    assert_eq!(simultaneous, model("AXYBC"));
}

#[test]
fn divergent_reorders_and_inconsistent_insert_positions_are_conflicts() {
    for (ours, theirs) in [("BCA", "CAB"), ("BAC", "AXBC"), ("ABXC", "AXBC")] {
        let (_tmp, store) = variants(&model("ABC"), &model(theirs));
        let ours = store
            .commit("main", 1, &model(ours), "Local", None)
            .unwrap();
        let err = merge(&store, "main", "source", None).unwrap_err();
        assert!(err.contains("order"), "{err}");
        assert_eq!(store.resolve("main"), Ok(ours));
    }
}

#[test]
fn selective_deletion_then_whole_merge_keeps_remaining_pruning_and_group_edits() {
    let mut source = grouped("C");
    source.groups.get_mut("pair").unwrap().role = "fittings".into();
    let (_tmp, store) = variants(&grouped("ABC"), &source);
    let first = merge(&store, "main", "source", Some("A")).unwrap();
    assert_eq!(store.read(first).unwrap(), grouped("BC"));
    let whole = merge(&store, "main", "source", None).unwrap();
    assert_eq!(store.read(whole).unwrap(), source);
}

#[test]
fn disjoint_automatic_group_pruning_allows_deletions_but_keeps_guards() {
    let base = grouped("ABC");
    let mut ours = grouped("BC");
    let mut theirs = grouped("AC");
    assert_eq!(combine(&base, &ours, &theirs, None).unwrap(), grouped("C"));
    ours.groups.get_mut("pair").unwrap().locked = true;
    assert!(combine(&base, &ours, &theirs, None)
        .unwrap_err()
        .contains("locked"));
    ours.groups.get_mut("pair").unwrap().role = "cap".into();
    theirs.groups.get_mut("pair").unwrap().role = "frame".into();
    assert!(combine(&base, &ours, &theirs, None)
        .unwrap_err()
        .contains("conflict"));
}

#[test]
fn adding_a_member_that_the_other_branch_deleted_does_not_lose_the_new_reference() {
    let base = grouped("ABC");
    let mut ours = base.clone();
    ours.groups
        .get_mut("pair")
        .unwrap()
        .members
        .push("C".into());
    let err = combine(&base, &ours, &grouped("AB"), None).unwrap_err();
    assert!(err.contains("missing part"), "{err}");
}
