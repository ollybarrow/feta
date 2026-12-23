mod animation;
mod fit_surface;
mod joint_path;
mod motion_coordination;
mod motion_envelope;
mod motion_path;
mod motion_review;
mod solve_motion;
mod surface_error;
mod verify_surfaces;
use super::*;

fn put() -> Value {
    json!({"part":{"name":"bar","shape":{"type":"box","size":[1,0.1,0.2]}}})
}

fn variant() -> Value {
    json!({"ifRevision":1,"groups":{"shaft":{"role":"rotor","members":["bar"]}},
        "overrides":{"radius":0.75},
        "plan":{
            "parameters":{"radius":1,"width":{"$mul":[2,"$radius"]}},
            "dimensions":[{"part":"bar","path":"/shape/size/0","value":"$width"}],
            "edits":[{"op":"paint","select":"@shaft","color":"#123ABC"}]
        }
    })
}

fn spin() -> Value {
    let mut req = variant();
    req["overrides"]["angle"] = json!(720);
    let p = &mut req["plan"];
    p["parameters"]["angle"] = json!(180);
    p["name"] = json!("rotate");
    p["duration"] = json!(1);
    p["fps"] = json!(12);
    p["joints"] = json!([{"id":"axle","kind":"hinge","parts":["role:rotor"],"axis":[0,1,0],
        "pivot":[0,0,0],"limits":[0,360],"keys":[[0,0],[1,"$angle"]]}]);
    p["checks"] = json!([{"kind":"travel","joint":"axle","min":360},{"kind":"loop","max":0.0001}]);
    p["repairs"] = json!([{"angle":360}]);
    req
}

#[test]
fn preview_variant_without_modifying_session_in_both_transports() {
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", put()),
            call(2, "parametric", variant()),
            call(3, "inspect", json!({"name":"bar"})),
        ],
    );
    let nd = exchange(
        false,
        &[
            json!({"op":"put","args":put()}),
            json!({"op":"parametric","args":variant()}),
            json!({"op":"inspect","args":{"name":"bar"}}),
        ],
    );
    let out = &nd[1]["result"];
    assert_eq!(out, &rpc[2]["result"]["structuredContent"]);
    assert_eq!(out["parameters"]["width"], 1.5);
    assert_eq!(out["groups"]["shaft"]["members"], json!(["bar"]));
    assert_eq!(out["scene"]["parts"][0]["shape"]["size"][0], 1.5);
    assert_eq!(out["scene"]["parts"][0]["color"], "#123ABC");
    assert_eq!(out["revision"], 1);
    assert_eq!(nd[2]["result"], rpc[3]["result"]["structuredContent"]);
    assert_eq!(nd[2]["result"]["source"]["shape"]["size"][0], 1.);
    assert_eq!(nd[2]["result"]["revision"], 1);
}

#[test]
fn constraints_are_advertised_and_applied_in_both_transports() {
    let mut request = variant();
    request["plan"]["edits"] = json!([{"op":"put","part":{
        "name":"end cap","shape":{"type":"box","size":[0.5,0.5,0.5]}
    }}]);
    request["plan"]["constraints"] = json!([
        {"type":"align","axis":"x","target":"end cap","anchor":"min",
            "reference":"bar","reference_anchor":"max","offset":"$radius"}
    ]);
    let replies = exchange(
        true,
        &[
            hello(),
            ready(),
            method(1, "tools/list"),
            call(2, "put", put()),
            call(3, "parametric", request.clone()),
        ],
    );
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    for name in ["parametric", "animate"] {
        let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
        let plan = &tool["inputSchema"]["properties"]["plan"];
        assert_eq!(plan["properties"]["constraints"]["type"], "array");
    }
    let result = &replies[3]["result"]["structuredContent"];
    assert_eq!(result["scene"]["parts"][1]["shape"]["center"][0], 1.75);
    let lines = exchange(
        false,
        &[
            json!({"op":"put","args":put()}),
            json!({"op":"parametric","args":request}),
        ],
    );
    assert_eq!(&lines[1]["result"], result);
}

#[test]
fn rejects_stale_revisions_unknown_fields_and_locked_edits() {
    for (op, mut locked) in [("parametric", variant()), ("animate", spin())] {
        locked["groups"]["shaft"]["locked"] = json!(true);
        let replies = exchange(
            false,
            &[
                json!({"op":"put","args":put()}),
                json!({"op":op,"args":{"ifRevision":0}}),
                json!({"op":op,"args":{"plan":{},"path":"wrong.glb"}}),
                json!({"op":op,"args":locked}),
                json!({"op":op,"args":{"plan":{"typo":[]}}}),
                json!({"op":op,"args":{"plan":{},"overrides":{"typo":1}}}),
                json!({"op":"inspect"}),
            ],
        );
        assert_eq!(replies[1]["error"]["code"], "revision_conflict");
        for bad in &replies[2..6] {
            assert_eq!(bad["error"]["code"], "invalid_request");
        }
        assert!(replies[3]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("locked"));
        assert_eq!(replies[6]["result"]["revision"], 1);
    }
}
