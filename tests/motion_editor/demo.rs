use super::{cli, fs, Value};

#[test]
fn turntable_plan_round_trips_through_the_editor_into_a_four_shot_film() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for file in ["deck.json", "deck-motion.json", "deck-film.json"] {
        fs::copy(format!("examples/motion/{file}"), dir.join(file)).unwrap();
    }
    let info = cli(
        dir,
        "animate deck.json deck-motion.json --editor edit.html",
        true,
    );
    assert_eq!(info["joints"], 4);
    let html = fs::read_to_string(dir.join("edit.html")).unwrap();
    let data = html
        .split_once(r#"<script id="project" type="application/json">"#)
        .unwrap()
        .1;
    let project: Value = serde_json::from_str(data.split_once("</script>").unwrap().0).unwrap();
    let mut plan = project["plan"].clone();
    let platter = &mut plan["joints"][0];
    assert_eq!(platter["id"], "platter");
    // After spin-up, 45 rpm is 270 degrees per second for 3.4 seconds.
    assert_eq!(platter["keys"][2], serde_json::json!([0.6, -40]));
    assert_eq!(platter["keys"][3], serde_json::json!([4, -720]));
    platter["keys"][3][1] = (-958).into();
    fs::write(dir.join("motion.json"), plan.to_string()).unwrap();

    cli(dir, "animate deck.json motion.json -o clip", true);
    let report: Value =
        serde_json::from_slice(&fs::read(dir.join("clip/report.json")).unwrap()).unwrap();
    let checks = report["attempts"][0]["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 5);
    assert!(checks.iter().all(|c| c["pass"] == true));
    assert_eq!(checks[1]["span"], 958.0);
    let board = cli(
        dir,
        "video clip/model.glb --play --storyboard deck-film.json --plan -o cuts.json",
        true,
    );
    let shots = board["shots"].as_array().unwrap();
    assert_eq!(shots.len(), 4);
    let frames: u64 = shots.iter().map(|s| s["frames"].as_u64().unwrap()).sum();
    assert_eq!(frames, 60);
    assert_eq!(board["fps"], 15);
}
