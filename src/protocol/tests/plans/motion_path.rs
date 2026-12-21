mod turn;
use super::*;

const TOOL: &str = "plan_motion_path";

fn fixture() -> Value {
    json!({"scene":{"name":"Transfer","version":1,"parts":[
        {"name":"carriage","shape":{"type":"box","size":[0.04,0.04,0.04]}},
        {"name":"stop","shape":{"type":"box","center":[0.2,0,0],"size":[0.06,0.09,0.09]}}
    ]}})
}

fn example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][0].clone()
}

#[test]
fn motion_paths_are_discoverable_and_distinct_from_collision_tests() {
    let mut s = Session::default();
    for query in [
        "move the part around obstacles",
        "collision-free path",
        "motion planning",
        "rotate a part through a narrow gap",
        "turn the part sideways to fit",
    ] {
        let hits = operations::run(
            &mut s,
            "discover_tools",
            json!({"query":query,"limit":1,"details":true}),
        )
        .unwrap();
        assert_eq!(hits["ranked"][0], TOOL, "{query}");
        let hit = &hits["groups"]["motion"][0];
        assert_eq!(hit["readOnly"], true);
        assert_eq!(hit["required"], json!(["request"]));
    }
    let tools = tools::descriptors(Mode::Full, true);
    let t = tools.iter().find(|t| t["name"] == TOOL).unwrap();
    assert_eq!(
        t["annotations"],
        json!({"readOnlyHint":true,"openWorldHint":false})
    );
    let properties = &t["inputSchema"]["properties"];
    let request = &properties["request"];
    assert_eq!(request["additionalProperties"], false);
    assert_eq!(request["properties"]["waypoints"]["maxItems"], 16);
    assert_eq!(
        properties["groups"],
        descriptor("animate").unwrap()["inputSchema"]["properties"]["groups"]
    );
}

#[test]
fn both_transports_return_the_same_replayable_detour() {
    let load = fixture();
    let mut args = example();
    args["ifRevision"] = json!(1);
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":load}),
            json!({"op":TOOL,"args":args}),
        ],
    );
    assert_eq!(nd[1]["ok"], true, "{}", nd[1]);
    let out = &nd[1]["result"];
    assert_eq!(out["route"]["direct"], false);
    assert_eq!(out["route"]["moving"], json!(["carriage"]));
    assert_eq!(out["route"]["obstacles"], json!(["stop"]));
    let path = out["route"]["path"].as_array().unwrap();
    assert!(path.len() > 2);
    assert_eq!(path.last().unwrap()["offset"][0].as_f64(), Some(0.4));
    assert_eq!(out["motion"]["fps"], 24);
    assert_eq!(out["revision"], 1);
    assert!(out.get("dataBase64").is_none());

    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", load),
            call(2, TOOL, args),
            call(
                3,
                "simulate_motion",
                json!({"plan":out["motion"],"ifRevision":1}),
            ),
            call(4, "inspect", json!({"name":"carriage"})),
        ],
    );
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    let report = &rpc[3]["result"]["structuredContent"]["report"];
    assert_eq!(report["pass"], true, "{}", rpc[3]);
    assert!(report["attempts"][0]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|check| check["kind"] == "clearance" && check["pass"] == true));
    assert_eq!(rpc[4]["result"]["structuredContent"]["revision"], 1);
}

#[test]
fn group_selectors_and_revision_guard_apply_to_the_live_scene() {
    let mut s = Session::default();
    operations::run(&mut s, "load", fixture()).unwrap();
    let before = s.inspect(None).unwrap();
    let mut args = example();
    args["groups"] = json!({"loader":{"role":"payload","members":["carriage"]}});
    args["request"]["parts"] = json!(["@loader"]);
    let out = operations::run(&mut s, TOOL, args.clone()).unwrap();
    assert_eq!(
        out["motion"],
        operations::run(&mut s, TOOL, example()).unwrap()["motion"]
    );
    let mut stale = args.clone();
    stale["ifRevision"] = json!(0);
    assert_eq!(
        operations::run(&mut s, TOOL, stale).unwrap_err().code,
        "revision_conflict"
    );
    let mut malformed = args.clone();
    malformed["groups"]["loader"] = json!(["payload", ["carriage"]]);
    let mut typo = args.clone();
    typo["request"]["clearence"] = json!(0.1);
    args["request"]["bounds"] = json!([[0, 0, 0], [0.4, 0, 0]]);
    for invalid in [
        json!({}),
        json!({"request":"path.json"}),
        malformed,
        typo,
        args,
    ] {
        assert!(
            operations::run(&mut s, TOOL, invalid.clone()).is_err(),
            "{invalid}"
        );
    }
    assert_eq!(s.inspect(None).unwrap(), before);
}
