mod ramps;
mod turn;
use super::*;

const TOOL: &str = "coordinate_motion";

fn fixture() -> Value {
    json!({"scene":{"name":"Crossing","version":1,"parts":[
        {"name":"Red pod","shape":{"type":"box","center":[-0.3,0,0],"size":[0.04,0.04,0.04]}},
        {"name":"Blue pod","shape":{"type":"box","center":[0,0,-0.3],"size":[0.04,0.04,0.04]}}
    ]}})
}

fn example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][0].clone()
}

#[test]
fn find_the_scheduler_and_inspect_its_input_contract() {
    let mut s = Session::default();
    for query in [
        "coordinate moving assemblies",
        "coordinate rotating assemblies",
        "crossing arcs",
        "crossing paths",
        "schedule payloads",
        "acceleration limits",
        "smooth braking",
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
    let props = &t["inputSchema"]["properties"];
    assert_eq!(
        props["groups"],
        descriptor("animate").unwrap()["inputSchema"]["properties"]["groups"]
    );
    let req = &props["request"]["properties"];
    assert_eq!(req["payloads"]["minItems"], 2);
    assert_eq!(req["payloads"]["maxItems"], 4);
    assert_eq!(req["fps"]["default"], 24);
    let leg = &req["payloads"]["items"]["properties"]["waypoints"]["items"];
    assert_eq!(leg["properties"]["frames"]["maximum"], 240);
    assert_eq!(leg["additionalProperties"], false);
}

#[test]
fn both_transports_schedule_crossing_paths_without_mutating_the_scene() {
    let load = fixture();
    let mut args = example();
    args["ifRevision"] = json!(1);
    args["groups"] = json!({
        "west":{"role":"eastbound","members":["Red pod"]},
        "south":{"role":"northbound","members":["Blue pod"]}
    });
    args["request"]["payloads"][0]["parts"] = json!(["@west"]);
    args["request"]["payloads"][1]["parts"] = json!(["role:northbound"]);
    let mut stale = args.clone();
    stale["ifRevision"] = json!(0);
    let mut overlap = args.clone();
    overlap["request"]["payloads"][1]["parts"] = json!(["Red pod"]);
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":load}),
            json!({"op":TOOL,"args":args}),
            json!({"op":TOOL,"args":stale}),
            json!({"op":TOOL,"args":overlap}),
            json!({"op":"inspect","args":{"name":"Blue pod"}}),
        ],
    );
    assert_eq!(nd[1]["ok"], true, "{}", nd[1]);
    let out = &nd[1]["result"];
    assert_eq!(out["revision"], 1);
    assert_eq!(out["schedule"]["nominalFrames"], 12);
    // With 50 mm steps and a required centre separation of 48 mm on
    // either axis, a one-frame delay would still collide between frames.
    assert_eq!(out["schedule"]["frames"], 14);
    assert_eq!(out["schedule"]["delayFrames"], 2);
    assert_eq!(out["motion"]["checks"], out["baseline"]["checks"]);
    assert_eq!(out["motion"]["duration"], out["baseline"]["duration"]);
    assert_eq!(nd[2]["error"]["code"], "revision_conflict");
    assert_eq!(nd[3]["error"]["code"], "invalid_request");
    assert_eq!(nd[4]["result"]["revision"], 1);

    let replay = |plan: &Value| json!({"plan":plan,"ifRevision":1});
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", load),
            call(2, TOOL, args),
            call(3, TOOL, stale),
            call(4, TOOL, overlap),
            call(5, "review_motion", replay(&out["baseline"])),
            call(6, "review_motion", replay(&out["motion"])),
            call(7, "simulate_motion", replay(&out["motion"])),
            call(8, "inspect", json!({"name":"Blue pod"})),
        ],
    );
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    for (i, code) in [(3, "revision_conflict"), (4, "invalid_request")] {
        assert_eq!(rpc[i]["result"]["structuredContent"]["error"]["code"], code);
    }
    let report = |i: usize| &rpc[i]["result"]["structuredContent"]["report"];
    assert_eq!(report(5)["clearancePass"], false);
    assert_eq!(report(6)["clearancePass"], true);
    assert_eq!(report(7)["pass"], true);
    assert_eq!(rpc[8]["result"]["structuredContent"], nd[4]["result"]);
}

#[test]
fn reject_malformed_requests_and_groups() {
    let mut s = Session::default();
    operations::run(&mut s, "load", fixture()).unwrap();
    let before = s.inspect(None).unwrap();
    let mut valid = example();
    valid["request"]["obstacles"] = json!([]);
    assert_eq!(
        operations::run(&mut s, TOOL, valid.clone()).unwrap()["revision"],
        1
    );
    for (path, value) in [
        ("/request/payloads/0/waypoints/0/frames", json!(0)),
        ("/request/payloads/0/waypoints/0/frames", json!(241)),
        ("/request/payloads/0/waypoints/0/offset", json!([1, 2])),
        ("/request/payloads/1/id", json!("Red")),
        ("/request/probe", json!(0.001)),
        ("/request/fps", json!(0)),
        ("/request/obstacles", json!(["Blue *"])),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(path).unwrap() = value;
        assert!(operations::run(&mut s, TOOL, invalid).is_err(), "{path}");
    }
    let mut malformed = valid.clone();
    malformed["groups"] = json!({"south":["northbound",["Blue pod"]]});
    valid["request"]["payloads"][0]["turn"] = json!(90);
    for invalid in [malformed, valid, json!({}), json!({"request":"paths.json"})] {
        assert!(operations::run(&mut s, TOOL, invalid).is_err());
    }
    assert_eq!(s.inspect(None).unwrap(), before);
}
