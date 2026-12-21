use super::*;

fn gap() -> Value {
    let stop = |name: &str, z: f64| {
        json!({"name":name,
        "shape":{"type":"box","center":[0.2,0,z],"size":[0.02,0.1,0.14]}})
    };
    json!({"scene":{"name":"Narrow gap","version":1,"parts":[
        {"name":"carriage","shape":{"type":"box","size":[0.04,0.04,0.24]}},
        stop("Top",0.115),stop("Bottom",-0.115)
    ]}})
}

fn turning_example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][1].clone()
}

#[test]
fn narrow_gap_requires_a_turn_and_both_transports_return_the_same_motion() {
    let mut args = turning_example();
    args["ifRevision"] = json!(1);
    let mut blocked = args.clone();
    blocked["request"].as_object_mut().unwrap().remove("turn");
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":gap()}),
            json!({"op":TOOL,"args":blocked}),
            json!({"op":TOOL,"args":args}),
        ],
    );
    assert_eq!(nd[1]["ok"], false);
    assert_eq!(nd[2]["ok"], true, "{}", nd[2]);
    let out = &nd[2]["result"];
    let path = out["route"]["path"].as_array().unwrap();
    assert_eq!(path[0]["angle"].as_f64(), Some(0.));
    assert_eq!(path.last().unwrap()["angle"].as_f64(), Some(0.));
    assert_eq!(out["route"]["rotationDegrees"].as_f64(), Some(180.));
    assert!(path.windows(2).any(|pair| {
        pair[0]["offset"][0].as_f64().unwrap() < 0.2
            && pair[1]["offset"][0].as_f64().unwrap() >= 0.2
            && pair.iter().all(|p| p["angle"].as_f64() == Some(90.))
    }));
    let joints = out["motion"]["joints"].as_array().unwrap();
    assert!(joints
        .iter()
        .any(|j| j["id"] == "Turn" && j["kind"] == "hinge"));
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", gap()),
            call(2, TOOL, args),
            call(
                3,
                "simulate_motion",
                json!({"plan":out["motion"],"ifRevision":1}),
            ),
        ],
    );
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    assert_eq!(
        rpc[3]["result"]["structuredContent"]["report"]["pass"], true,
        "{}",
        rpc[3]
    );
}

#[test]
fn repeated_waypoint_can_require_an_in_place_turn_and_return() {
    let mut session = Session::default();
    operations::run(&mut session, "load", gap()).unwrap();
    let mut args = turning_example();
    args["request"]["waypoints"] = json!([[0, 0, 0], [0, 0, 0]]);
    args["request"]["turn"] = json!({
        "axis":[0,2,0],"pivot":[0,0,0],"angles":[90,-60],"atWaypoints":[-60,0]
    });
    let out = operations::run(&mut session, TOOL, args).unwrap();
    let route = &out["route"];
    assert_eq!(route["length"].as_f64(), Some(0.));
    assert_eq!(route["rotationDegrees"].as_f64(), Some(120.));
    let first = route["waypointIndices"][0].as_u64().unwrap() as usize;
    assert_eq!(route["path"][first]["angle"].as_f64(), Some(-60.));
    let sim = operations::run(
        &mut session,
        "simulate_motion",
        json!({"plan":out["motion"],"ifRevision":1}),
    )
    .unwrap();
    assert_eq!(sim["report"]["pass"], true);
}

#[test]
fn tool_schema_and_runtime_require_valid_turn_settings() {
    let schema =
        &descriptor(TOOL).unwrap()["inputSchema"]["properties"]["request"]["properties"]["turn"];
    assert_eq!(schema["required"], json!(["axis", "pivot", "angles"]));
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["properties"]["angles"]["maxItems"], 8);
    assert_eq!(schema["properties"]["angles"]["uniqueItems"], true);
    let mut session = Session::default();
    operations::run(&mut session, "load", gap()).unwrap();
    for (key, invalid) in [
        ("axis", json!([0, 0, 0])),
        ("pivot", Value::Null),
        ("angles", json!([0, 90])),
        ("angles", json!([90, 90])),
        ("angles", json!([90, 181])),
        ("atWaypoints", json!([45])),
        ("atWaypoints", json!([0, 0])),
        ("atWaypoints", Value::Null),
        ("typo", json!(0)),
    ] {
        let mut args = turning_example();
        args["request"]["turn"][key] = invalid;
        assert!(
            operations::run(&mut session, TOOL, args.clone()).is_err(),
            "{args}"
        );
    }
}
