use super::*;

fn ramp_example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][2].clone()
}

#[test]
fn both_transports_plan_braking_for_the_same_crossing() {
    let mut args = ramp_example();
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
    assert_eq!(out["revision"], 1);
    let schedule = &out["schedule"];
    // The linear acceleration cap requires 23.54 travel frames. This
    // overrides Blue's requested minimum and sets Red's duration too.
    assert_eq!(schedule["nominalFrames"], 24);
    assert!(schedule["delayFrames"].as_u64().unwrap() > 0);
    for payload in schedule["payloads"].as_array().unwrap() {
        assert_eq!(payload["profile"]["kind"], "quintic");
        let leg = &payload["profile"]["legs"][0];
        assert_eq!(leg["frames"], 24);
        let speed = leg["peakSpeed"].as_f64().unwrap();
        assert!((speed - 0.5625).abs() < 1e-10);
        let acceleration = leg["peakAcceleration"].as_f64().unwrap();
        assert!((acceleration - 0.75_f64.sqrt()).abs() < 1e-10);
        // Single-leg moves can wait only before departure.
        for wait in payload["waits"].as_array().unwrap() {
            assert_eq!(wait["startFrame"], 0);
        }
    }
    let red = &schedule["payloads"][0]["profile"]["legs"][0];
    assert_eq!(red["degrees"].as_f64(), Some(-180.));
    assert_eq!(red["peakAngularSpeed"].as_f64(), Some(168.75));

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
fn optional_frame_counts_need_limits_for_every_moving_axis() {
    let info = descriptor(TOOL).unwrap();
    let item = &info["inputSchema"]["properties"]["request"]["properties"]["payloads"]["items"];
    let limits = &item["properties"]["limits"];
    assert_eq!(limits["additionalProperties"], false);
    assert_eq!(limits["properties"]["speed"]["exclusiveMinimum"], 0);
    assert_eq!(
        limits["dependentRequired"]["angularSpeed"],
        json!(["angularAcceleration"])
    );
    let mut session = Session::default();
    operations::run(&mut session, "load", fixture()).unwrap();
    for missing in [
        "limits",
        "speed",
        "acceleration",
        "angularSpeed",
        "angularAcceleration",
    ] {
        let mut args = ramp_example();
        let payload = &mut args["request"]["payloads"][0];
        let target = if missing == "limits" {
            payload
        } else {
            &mut payload["limits"]
        };
        target.as_object_mut().unwrap().remove(missing);
        assert!(
            operations::run(&mut session, TOOL, args).is_err(),
            "{missing}"
        );
    }
}
