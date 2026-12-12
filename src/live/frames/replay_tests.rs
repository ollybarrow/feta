use super::*;

#[test]
fn scrubs_drafts_and_failures_without_mixing_round_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save(root, "status.json", json!({"status":"running"}));
    save(root, "source/scene.json", boxes(&["mutable"]));
    save(
        root,
        "rounds/base-1/error.json",
        json!({"error":"no scene"}),
    );
    save(root, "rounds/base-2/scene.json", boxes(&["draft"]));
    save(root, "rounds/01/scene.json", boxes(&["pad.l", "pad.r"]));
    save(
        root,
        "rounds/01/audit.json",
        json!({"pass":false,"issues":["Refit pads"],"results":[{
            "label":"Contact","parts":"pad.*","metric":"min","pass":false,"actual":[0.0,1.0],
            "target":[0.0,0.0],"tolerance":0.1,"names":["pad.l","pad.r"]
        }]}),
    );
    save(root, "rounds/02/scene.json", boxes(&["pad.l", "pad.r"]));
    save(
        root,
        "rounds/02/review.json",
        json!({"accept":false,"issues":["Reposition pad.l."]}),
    );
    fs::create_dir(root.join("rounds/03")).unwrap();
    fs::write(
        root.join("rounds/03/scene.json"),
        br#"{"parts":[{"shape":{}}"#,
    )
    .unwrap();
    fs::write(root.join("rounds/03/model.glb"), b"glTF").unwrap();
    let timeline = scan(root).unwrap();
    assert_eq!(timeline.len(), 4);
    assert_eq!(timeline[0].scene(Paint::Original).unwrap_err(), "no scene");
    assert_eq!(
        timeline[1].scene(Paint::Original).unwrap().parts[0].name,
        "draft"
    );
    assert_eq!(colors(&timeline[2], Paint::Defects), ["#a1abb8", "#ea4240"]);
    assert_eq!(
        colors(&timeline[2], Paint::Select("pad.*".into())),
        ["#ffaf2f"; 2]
    );
    assert_eq!(colors(&timeline[3], Paint::Defects), ["#ea4240", "#a1abb8"]);
    assert_eq!(timeline[3].issues, ["Reposition pad.l."]);
    let mut fixed = boxes(&["pad.l", "pad.r"]);
    fixed["parts"][1]["shape"]["size"] = json!([1, 2, 1]);
    save(root, "rounds/03/scene.json", fixed);
    save(
        root,
        "rounds/03/review.json",
        json!({"accept":true,"issues":[]}),
    );
    let mut updated = scan(root).unwrap();
    assert_eq!(timeline[..3], updated[..3]);
    assert_ne!(timeline[3], updated[3]);
    updated[3].inspect().unwrap();
    assert_eq!(updated[3].repair_count, 1);
    assert_eq!(colors(&updated[3], Paint::Defects), ["#ea4240", "#ffaf2f"]);
    assert_eq!(
        updated[3].scene(Paint::Original),
        timeline[3].scene(Paint::Original)
    );
    assert!(updated[4].issues.is_empty());
}

#[test]
fn preserves_superseded_component_conflicts_without_merging_them() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    component(root, "left", 7, "left");
    component(root, "right", 12, "right");
    save(root, "components/right/01/scene.json", boxes(&["left"]));
    save(
        root,
        "components/right/01/agent.timing.json",
        json!({"end_ms":8}),
    );
    save(
        root,
        "components/right/01/conflict.json",
        json!({"issues":["Duplicate left"]}),
    );
    let frames = scan(root).unwrap();
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[1].issues, ["Duplicate left"]);
    assert_eq!(colors(&frames[1], Paint::Defects), ["#ea4240"]);
    assert_eq!(colors(&frames[2], Paint::Owners), ["#31a495", "#eb913f"]);
}

#[test]
fn seeded_designs_inherit_ownership_without_claiming_new_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save(root, "team.json", json!({"jobs":[{"id":"left"}]}));
    save(root, "source/components/left/scene.json", boxes(&["panel"]));
    save(root, "rounds/01/scene.json", boxes(&["panel", "inset"]));
    save(
        root,
        "rounds/01/review.json",
        json!({"accept":true,"issues":[]}),
    );
    save(root, "rounds/01/superseded.json", json!({"revision":0}));
    let frames = scan(root).unwrap();
    assert_eq!(frames.len(), 1);
    assert!(frames[0].label.contains("Superseded"));
    assert_eq!(colors(&frames[0], Paint::Owners), ["#31a495", "#a1abb8"]);
}

#[test]
fn recovers_legacy_handoffs_with_only_a_glb() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = feta::session::Session::default();
    session
        .load(serde_json::from_value(boxes(&["top", "base"])).unwrap())
        .unwrap();
    let model = feta::glb::packed(&session.meshes()).unwrap();
    fs::write(dir.path().join("model.glb"), model).unwrap();
    let timeline = scan(dir.path()).unwrap();
    assert_eq!(timeline.len(), 1);
    assert_eq!(
        colors(&timeline[0], Paint::Select("base".into())),
        ["#a1abb8", "#ffaf2f"]
    );
}
