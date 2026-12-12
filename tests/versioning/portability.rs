use super::*;

#[test]
fn portable_snapshots_keep_roles_and_locks_without_requiring_the_old_history() {
    let p = Project::new();
    p.edit(
        "main",
        json!([{"op":"group","id":"cap","role":"guard","members":["arm"],"locked":true}]),
        true,
    );
    p.run(&["export", "design", "main", "--snapshot", "-o", "copy.json"]);
    p.run(&["init", "copy.json", "-o", "copy"]);
    let view = p.run(&["show", "copy", "1", "role:guard"]);
    assert_eq!(view["parts"], 1);
    assert_eq!(view["groups"]["cap"]["locked"], true);
    let patch = json!({"base":1,"message":"Try painting","ops":[paint("@cap","#889900")]});
    fs::write(p.file("paint.json"), patch.to_string()).unwrap();
    p.invoke(&["edit", "copy", "main", "paint.json"], false);
    assert_eq!(p.run(&["branches", "copy"]), json!({"main":1}));
}

#[test]
fn scene_exports_cannot_pollute_the_event_log_or_the_object_store() {
    let p = Project::new();
    for file in [
        "design/events/v1-2.json",
        "design/objects/part.json",
        "design/objects/../events/next.json",
    ] {
        p.invoke(&["export", "design", "main", "-o", file], false);
        assert!(!p.file(file).exists());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(p.file("design/events"), p.file("shortcut")).unwrap();
        p.invoke(
            &["export", "design", "main", "-o", "shortcut/v1-2.json"],
            false,
        );
    }
    p.run(&["branch", "design", "red"]);
    assert_eq!(p.branches(), json!({"main":1,"red":1}));
}

#[test]
fn malformed_edits_and_duplicate_selectors_never_move_a_branch() {
    let p = Project::new();
    let duplicate = r##"{"base":1,"message":"Typo","ops":[{"op":"remove","select":"arm","select":"fan.fin"}]}"##;
    fs::write(p.file("bad.json"), duplicate).unwrap();
    p.invoke(&["edit", "design", "main", "bad.json"], false);
    assert_eq!(p.branches(), json!({"main":1}));
    p.edit(
        "main",
        json!([{"op":"transform","select":"fan.*","offset":[1.0e14,0,0]}]),
        false,
    );
    p.edit("main", json!([{"op":"remove","select":"*"}]), false);
}
