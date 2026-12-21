use super::*;

fn request() -> Value {
    let mut args = descriptor(TOOL).unwrap()["inputSchema"]["examples"][1].clone();
    args["ifRevision"] = json!(1);
    args
}

#[test]
fn a_stationary_guess_routes_to_a_world_goal_and_replays_on_the_same_revision() {
    let args = request();
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":fixture()}),
            json!({"op":TOOL,"args":args}),
        ],
    );
    let out = &nd[1]["result"];
    assert_eq!(out["report"]["status"], "routed", "{}", nd[1]);
    assert_eq!(out["report"]["pass"], true);
    let goals = &out["report"]["goals"];
    assert_eq!(goals["pass"], true);
    assert_eq!(goals["samples"].as_array().unwrap().len(), 2);
    assert!(goals["maxError"].as_f64().unwrap() <= 0.001);
    let end = goals["samples"][1]["actual"][0].as_f64().unwrap();
    assert!((end - 0.36).abs() <= 0.001);
    assert_eq!(out["motion"]["checks"], args["plan"]["checks"]);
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
fn unreachable_goal_is_a_planning_result_and_malformed_goals_are_rejected() {
    let mut far = request();
    far["goals"]["targets"][1][1] = json!(1);
    let mut invalid = request();
    invalid["goals"]["angleTolerance"] = json!(1);
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", fixture()),
            call(2, TOOL, far),
            call(3, TOOL, invalid),
            call(4, "inspect", json!({"name":"carriage"})),
        ],
    );
    assert_eq!(rpc[2]["result"]["isError"], false);
    let out = &rpc[2]["result"]["structuredContent"];
    assert_eq!(out["report"]["status"], "unreachable");
    assert_eq!(out["report"]["pass"], false);
    assert_eq!(out.get("motion"), Some(&Value::Null));
    assert_eq!(rpc[3]["result"]["isError"], true);
    assert_eq!(rpc[4]["result"]["structuredContent"]["revision"], 1);
}
