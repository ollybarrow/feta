use super::*;

#[test]
fn blocked_or_invalid_routes_publish_no_clip_and_existing_files_are_safe() {
    let tmp = fixture();
    let dir = tmp.path();
    for (i, changes) in [
        json!({"bounds":[[0,0,0],[1,0,0]]}),
        json!({"waypoints":[[0.43,0,0]]}),
        json!({"waypoints":[[1.1,0,0]]}),
        json!({"clearance":-0.1}),
        json!({"obstacles":["fin"]}),
        json!({"parts":["missing"]}),
        json!({"waypoints":[]}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut plan = request();
        plan.as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        write(dir, "go.json", &plan);
        run(
            dir,
            &format!("route-motion scene.json go.json -o bad{i}"),
            false,
        );
        assert!(!dir.join(format!("bad{i}/model.glb")).exists());
    }
    write(dir, "go.json", &request());
    fs::create_dir(dir.join("old")).unwrap();
    fs::write(dir.join("old/model.glb"), b"keep").unwrap();
    run(dir, "route-motion scene.json go.json -o old", false);
    assert_eq!(fs::read(dir.join("old/model.glb")).unwrap(), b"keep");
    assert_eq!(fs::read_dir(dir.join("old")).unwrap().count(), 1);
}

#[test]
fn a_later_edit_outside_the_planned_envelope_fails_native_replay() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut input = request();
    input["waypoints"] = json!([[0.1, 0, 0]]);
    input["bounds"] = json!([[0, 0, 0], [0.12, 0, 0]]);
    write(dir, "go.json", &input);
    run(dir, "route-motion scene.json go.json -o out", true);
    let mut plan = read(dir, "out/motion.json");
    assert_eq!(plan["joints"][0]["limits"], json!([0.0, 0.12]));
    plan["joints"][0]["keys"][1][1] = json!(0.2);
    write(dir, "unsafe.json", &plan);
    run(dir, "animate scene.json unsafe.json -o edited", false);
    assert_eq!(
        read(dir, "edited/report.json")["attempts"][0]["joints"][0]["pass"],
        false
    );
    assert!(!dir.join("edited/model.glb").exists());
}
