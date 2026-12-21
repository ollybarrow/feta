use super::*;

#[test]
fn a_mid_leg_wait_is_necessary_and_costs_no_extra_frames() {
    // Blue visits Red's start at tick 1 and its destination at tick 3.
    // Starting Red late blocks Blue's first move. Running Red straight
    // through parks it in Blue's way. To finish in the four ticks Blue
    // needs, Red must move on ticks 1 and 4 and wait at the midpoint.
    let tmp = fixture();
    let dir = tmp.path();
    let mut plan = request();
    plan["payloads"][0]["waypoints"][0]["frames"] = json!(2);
    plan["payloads"][1]["waypoints"] = json!([
        {"offset":[-0.5,0,0.5],"frames":1},
        {"offset":[0,0,1],"frames":1},
        {"offset":[0.5,0,0.5],"frames":1},
        {"offset":[0.5,0,0],"frames":1}
    ]);
    write(dir, "go.json", &plan);
    run(dir, "coordinate-motion scene.json go.json -o out", true);
    let schedule = read(dir, "out/schedule.json");
    assert_eq!(schedule["delayFrames"], 0);
    assert_eq!(
        schedule["progress"],
        json!([[0, 0], [1, 1], [1, 2], [1, 3], [2, 4]])
    );
    let red = &schedule["payloads"][0];
    assert_eq!(red["waitFrames"], 2);
    assert_eq!(
        red["waits"],
        json!([{"startFrame":1,"endFrame":3,"offset":[0.5,0.0,0.0]}])
    );
    // The two equal slider values must survive key compression at 2 fps.
    assert_eq!(
        read(dir, "out/motion.json")["joints"][0]["keys"],
        json!([[0.0, 0.0], [0.5, 0.5], [1.5, 0.5], [2.0, 1.0]])
    );
}

#[test]
fn review_warns_of_a_swept_crossing_even_when_all_samples_pass() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut plan = request();
    for payload in plan["payloads"].as_array_mut().unwrap() {
        payload["waypoints"][0]["frames"] = json!(1);
    }
    write(dir, "go.json", &plan);
    run(
        dir,
        "coordinate-motion scene.json go.json --review -o out",
        true,
    );
    let html = fs::read_to_string(dir.join("out/review.html")).unwrap();
    let (_, data) = html
        .split_once(r#"<script id="project" type="application/json">"#)
        .unwrap();
    let page: Value = serde_json::from_str(data.split_once("</script>").unwrap().0).unwrap();
    let review = &page["review"];
    assert_eq!(review["report"]["clearancePass"], true);
    assert_eq!(review["alternative"]["report"]["clearancePass"], true);
    let schedule = &review["schedule"];
    assert_eq!(schedule, &read(dir, "out/schedule.json"));
    assert_eq!(schedule["delayFrames"], 1);
    let hit = schedule["baselineConflicts"][0]["frame"].as_f64().unwrap();
    assert!((0.34..0.35).contains(&hit));
}
