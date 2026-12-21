use super::*;

fn turning_example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][1].clone()
}

#[test]
fn both_transports_schedule_two_crossing_helices() {
    // Two full turns in opposite directions. Both rise 30 mm and would
    // reach the same point after a quarter turn and again after half a turn.
    let mut args = turning_example();
    args["ifRevision"] = json!(1);
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":fixture()}),
            json!({"op":TOOL,"args":args}),
        ],
    );
    assert_eq!(nd[1]["ok"], true, "{}", nd[1]);
    let out = &nd[1]["result"];
    let schedule = &out["schedule"];
    assert!(schedule["delayFrames"].as_u64().unwrap() > 0);
    let joints = out["motion"]["joints"].as_array().unwrap();
    for (i, payload) in schedule["payloads"].as_array().unwrap().iter().enumerate() {
        let req = &args["request"]["payloads"][i];
        let angle = req["waypoints"][0]["angle"].as_f64();
        assert_eq!(payload["turn"]["angles"][0].as_f64(), angle);
        for wait in payload["waits"].as_array().unwrap() {
            assert!(wait["angle"].is_number());
        }
        let id = format!("Turn {}", req["id"].as_str().unwrap());
        let hinge = joints.iter().find(|j| j["id"] == id).unwrap();
        assert_eq!(hinge["kind"], "hinge");
        assert!(hinge["parent"].is_string());
        let last = hinge["keys"].as_array().unwrap().last().unwrap();
        assert_eq!(last[1].as_f64(), angle);
    }

    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", fixture()),
            call(2, TOOL, args),
            call(
                3,
                "review_motion",
                json!({"plan":out["baseline"],"ifRevision":1}),
            ),
            call(
                4,
                "simulate_motion",
                json!({"plan":out["motion"],"ifRevision":1}),
            ),
        ],
    );
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    assert_eq!(
        rpc[3]["result"]["structuredContent"]["report"]["clearancePass"],
        false
    );
    assert_eq!(
        rpc[4]["result"]["structuredContent"]["report"]["pass"],
        true
    );
}

#[test]
fn only_turning_payloads_accept_and_require_an_angle_at_every_waypoint() {
    let schema = &descriptor(TOOL).unwrap()["inputSchema"]["properties"]["request"];
    let item = &schema["properties"]["payloads"]["items"];
    let props = &item["properties"];
    assert_eq!(props["turn"]["required"], json!(["axis", "pivot"]));
    let angle = &props["waypoints"]["items"]["properties"]["angle"];
    assert_eq!(angle["minimum"], -3600);
    assert_eq!(angle["maximum"], 3600);
    assert_eq!(item["if"]["required"], json!(["turn"]));
    assert_eq!(
        item["then"]["properties"]["waypoints"]["items"]["required"],
        json!(["angle"])
    );
    assert_eq!(
        item["else"]["properties"]["waypoints"]["items"]["not"]["required"],
        json!(["angle"])
    );

    let mut s = Session::default();
    operations::run(&mut s, "load", fixture()).unwrap();
    let mut missing = turning_example();
    missing["request"]["payloads"][0]["waypoints"][0]
        .as_object_mut()
        .unwrap()
        .remove("angle");
    let mut extra = example();
    extra["request"]["payloads"][0]["waypoints"][0]["angle"] = json!(0);
    let mut fast = turning_example();
    fast["request"]["payloads"][0]["waypoints"][0]["frames"] = json!(3);
    for invalid in [missing, extra, fast] {
        assert!(operations::run(&mut s, TOOL, invalid).is_err());
    }
}
