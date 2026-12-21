mod goals;
mod timing;
use super::*;

const TOOL: &str = "plan_joint_path";

fn fixture() -> Value {
    json!({"scene":{"name":"Gantry","version":1,"parts":[
        {"name":"carriage","shape":{"type":"box","size":[0.04,0.04,0.04]}},
        {"name":"stop","shape":{"type":"box","size":[0.012,0.09,0.08],"center":[0.18,0,0]}}
    ]}})
}

fn example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][0].clone()
}

#[test]
fn agents_can_discover_the_read_only_planner_and_its_limits() {
    let mut s = Session::default();
    for query in [
        "route joints",
        "route a robot arm around obstacles",
        "joint space planning",
        "route between Cartesian goals",
        "inverse kinematics around obstacles",
        "route tool poses",
        "joint speed limits",
        "joint acceleration limits",
        "retime a robot arm",
    ] {
        let hits = operations::run(
            &mut s,
            "discover_tools",
            json!({"query":query,"limit":1,"details":true}),
        )
        .unwrap();
        assert_eq!(hits["ranked"][0], TOOL, "{query}");
        assert_eq!(hits["groups"]["motion"][0]["readOnly"], true);
    }
    let tools = tools::descriptors(Mode::Full, true);
    let t = tools.iter().find(|t| t["name"] == TOOL).unwrap();
    assert_eq!(
        t["annotations"],
        json!({"readOnlyHint":true,"openWorldHint":false})
    );
    let schema = &t["inputSchema"];
    assert_eq!(schema["required"], json!(["plan", "controls"]));
    let props = &schema["properties"];
    assert_eq!(props["controls"]["maxItems"], 12);
    assert_eq!(props["controls"]["uniqueItems"], true);
    assert_eq!(props["iterations"]["default"], 512);
    assert_eq!(props["substeps"]["default"], 4);
    let goals = &props["goals"];
    assert_eq!(goals["required"], json!(["part", "point", "targets"]));
    assert_eq!(goals["properties"]["targets"]["maxItems"], 256);
    assert_eq!(goals["properties"]["orientations"]["maxItems"], 256);
    assert_eq!(
        goals["dependentRequired"]["angleTolerance"],
        json!(["orientations"])
    );
    assert_eq!(goals["additionalProperties"], false);
    let fields = &props["plan"]["properties"];
    assert_eq!(
        fields["checks"]["contains"]["properties"]["kind"]["const"],
        "clearance"
    );
    assert!(fields.get("parameters").is_none());
}

#[test]
fn both_transports_detour_a_group_and_replay_on_the_same_revision() {
    let mut args = example();
    args["ifRevision"] = json!(1);
    args["groups"] = json!({"head":{"role":"payload","members":["carriage"]}});
    args["plan"]["joints"][1]["parts"] = json!(["@head"]);
    args["plan"]["checks"][0]["a"] = json!(["role:payload"]);
    let mut stale = args.clone();
    stale["ifRevision"] = json!(0);
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":fixture()}),
            json!({"op":TOOL,"args":args}),
            json!({"op":TOOL,"args":stale}),
            json!({"op":"inspect","args":{"name":"carriage"}}),
        ],
    );
    let out = &nd[1]["result"];
    assert_eq!(out["report"]["pass"], true, "{}", nd[1]);
    assert_eq!(out["report"]["status"], "routed");
    assert_eq!(out["revision"], 1);
    assert_eq!(out["motion"]["checks"], args["plan"]["checks"]);
    let lift = &out["motion"]["joints"][1];
    assert_eq!(lift["parts"], json!(["part:carriage"]));
    // The stop rises 45 mm, the carriage extends 20 mm below centre,
    // and the request requires another 5 mm of clearance.
    assert!(lift["keys"]
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k[1].as_f64().unwrap() > 0.069));
    assert_eq!(nd[2]["error"]["code"], "revision_conflict");
    assert_eq!(nd[3]["result"]["revision"], 1);
    let replay = json!({"groups":args["groups"],"plan":out["motion"],"ifRevision":1});
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", fixture()),
            call(2, TOOL, args),
            call(3, "simulate_motion", replay.clone()),
            call(4, "review_motion", replay),
        ],
    );
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    let simulation = &rpc[3]["result"]["structuredContent"];
    assert_eq!(simulation["revision"], 1);
    assert_eq!(simulation["report"]["pass"], true);
    let review = &rpc[4]["result"]["structuredContent"]["report"];
    assert_eq!(review["clearancePass"], true);
}

#[test]
fn a_blocked_required_pose_yields_diagnostics_and_no_motion() {
    let mut args = example();
    args["plan"]["joints"][0]["keys"] = json!([[0, 0], [1, 0.18], [2, 0.36]]);
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", fixture()),
            call(2, TOOL, args),
        ],
    );
    assert_eq!(rpc[2]["result"]["isError"], false);
    let out = &rpc[2]["result"]["structuredContent"];
    assert_eq!(out["revision"], 1);
    assert_eq!(out["report"]["pass"], false);
    assert_eq!(out["report"]["status"], "blocked");
    assert_eq!(out.get("motion"), Some(&Value::Null));
}

#[test]
fn rejected_arguments_leave_the_scene_unchanged() {
    let mut s = Session::default();
    operations::run(&mut s, "load", fixture()).unwrap();
    let before = s.inspect(None).unwrap();
    for (key, value) in [
        ("groups", json!({"head":["carriage"]})),
        ("iterations", json!(0)),
        ("iterations", json!(4097)),
        ("substeps", json!(17)),
        ("controls", json!(["lift", "lift"])),
        ("controls", json!([])),
        ("path", json!("scene.json")),
    ] {
        let mut bad = example();
        bad[key] = value;
        assert!(operations::run(&mut s, TOOL, bad).is_err(), "{key}");
    }
    assert_eq!(s.inspect(None).unwrap(), before);
}
