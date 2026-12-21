use super::*;

fn request() -> Value {
    let mut args = descriptor(TOOL).unwrap()["inputSchema"]["examples"][2].clone();
    args["ifRevision"] = json!(1);
    args
}

#[test]
fn timing_schema_requires_both_limits_and_smooth_motion() {
    let schema = &descriptor(TOOL).unwrap()["inputSchema"];
    let timing = &schema["properties"]["timing"];
    assert_eq!(timing["required"], json!(["limits"]));
    assert_eq!(timing["properties"]["mode"]["default"], "fixed");
    let axis = &timing["properties"]["limits"]["additionalProperties"];
    assert_eq!(axis["required"], json!(["speed", "acceleration"]));
    for field in ["speed", "acceleration"] {
        assert_eq!(axis["properties"][field]["exclusiveMinimum"], 0);
    }
    assert_eq!(schema["if"]["required"], json!(["timing"]));
    assert_eq!(schema["then"]["properties"]["ease"]["const"], "smooth");
}

#[test]
fn stretched_goal_times_and_motion_match_on_both_transports() {
    let args = request();
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":fixture()}),
            json!({"op":TOOL,"args":args}),
        ],
    );
    let out = &nd[1]["result"];
    let r = &out["report"];
    assert_eq!(r["status"], "routed", "{}", nd[1]);
    assert_eq!(r["pass"], true);
    let profile = &r["timing"];
    assert_eq!(profile["pass"], true);
    let end = profile["duration"].as_f64().unwrap();
    // 360 mm at 180 mm/s needs at least three seconds with cubic easing.
    assert!(end >= 3.);
    assert_eq!(out["motion"]["duration"], end);
    assert_eq!(out["motion"]["joints"][0]["ease"], "smooth");
    for stop in [&r["stops"][1], &r["goals"]["samples"][1]] {
        assert_eq!(stop["time"].as_f64(), Some(2.));
        assert_eq!(stop["scheduledTime"], end);
    }
    let axes = profile["joints"].as_array().unwrap();
    assert_eq!(axes.len(), 2);
    for axis in axes {
        let id = axis["id"].as_str().unwrap();
        let limits = &args["timing"]["limits"][id];
        for (peak, bound) in [("peakSpeed", "speed"), ("peakAcceleration", "acceleration")] {
            assert!(axis[peak].as_f64().unwrap() <= limits[bound].as_f64().unwrap() + 1e-10);
        }
    }
    let replay = json!({"plan":out["motion"],"ifRevision":1});
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", fixture()),
            call(2, TOOL, args),
            call(3, "simulate_motion", replay),
        ],
    );
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    let simulation = &rpc[3]["result"]["structuredContent"];
    assert_eq!(simulation["revision"], 1);
    assert_eq!(simulation["report"]["pass"], true);
}

#[test]
fn missing_deadline_is_a_planning_result_but_missing_limits_are_invalid() {
    let mut fixed = request();
    fixed["timing"].as_object_mut().unwrap().remove("mode");
    let mut missing = fixed.clone();
    missing["timing"]["limits"]
        .as_object_mut()
        .unwrap()
        .remove("lift");
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", fixture()),
            call(2, TOOL, fixed),
            call(3, TOOL, missing),
            call(4, "inspect", json!({"name":"carriage"})),
        ],
    );
    assert_eq!(rpc[2]["result"]["isError"], false);
    let out = &rpc[2]["result"]["structuredContent"];
    let r = &out["report"];
    assert_eq!(r["status"], "timing_failed");
    assert_eq!(r["pass"], false);
    assert_eq!(r["timing"]["mode"], "fixed");
    let leg = &r["timing"]["legs"][0];
    assert!(leg["required"].as_f64().unwrap() > 2.);
    assert_eq!(leg["pass"], false);
    assert_eq!(out.get("motion"), Some(&Value::Null));
    assert_eq!(rpc[3]["result"]["isError"], true);
    assert_eq!(rpc[4]["result"]["structuredContent"]["revision"], 1);
}

#[test]
fn timing_requires_named_fields_to_change_the_clock() {
    let mut s = Session::default();
    operations::run(&mut s, "load", fixture()).unwrap();
    let limits = request()["timing"]["limits"].clone();
    for timing in [
        json!(["stretch", limits]),
        json!({"mode":{"stretch":null},"limits":limits}),
        json!({"mode":"stretch","limits":{"feed":[0.18,0.5],"lift":limits["lift"]}}),
    ] {
        let mut args = request();
        args.as_object_mut().unwrap().remove("ifRevision");
        args["timing"] = timing;
        assert!(operations::run(&mut s, TOOL, args).is_err());
    }
}

#[test]
fn stretch_respects_the_motion_duration_cap() {
    let mut args = request();
    args["timing"]["limits"]["feed"]["speed"] = json!(0.001);
    let replies = exchange(
        false,
        &[
            json!({"op":"load","args":fixture()}),
            json!({"op":TOOL,"args":args}),
        ],
    );
    let out = &replies[1]["result"];
    let report = &out["report"];
    assert_eq!(report["status"], "timing_failed");
    assert_eq!(report["pass"], false);
    assert!(report["timing"]["duration"].as_f64().unwrap() > 120.);
    assert_eq!(report["timing"]["legs"][0]["pass"], false);
    assert_eq!(out.get("motion"), Some(&Value::Null));
}
