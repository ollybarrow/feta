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
fn failed_motion_returns_evidence_and_success_replays_the_same_glb() {
    for standard in [false, true] {
        let mut repair = spin();
        repair["repair"] = json!(true);
        repair["standard"] = json!(standard);
        let rpc = exchange(
            true,
            &[
                hello(),
                ready(),
                call(1, "put", put()),
                call(2, "animate", spin()),
                call(3, "animate", repair.clone()),
                call(4, "inspect", json!({"name":"bar"})),
            ],
        );
        let nd = exchange(
            false,
            &[
                json!({"op":"put","args":put()}),
                json!({"op":"animate","args":spin()}),
                json!({"op":"animate","args":repair}),
                json!({"op":"inspect","args":{"name":"bar"}}),
            ],
        );
        let failed = &rpc[2]["result"];
        assert_eq!(failed["isError"], true);
        assert_eq!(failed["content"][0]["type"], "text");
        assert_eq!(failed["content"].as_array().unwrap().len(), 1);
        assert_eq!(nd[1]["ok"], false);
        assert!(nd[1].get("result").is_none());
        assert_eq!(nd[1]["error"], failed["structuredContent"]["error"]);
        assert_eq!(nd[1]["error"]["code"], "motion_failed");
        let report = &nd[1]["error"]["report"];
        assert_eq!(report["pass"], false);
        assert_eq!(report["attempts"][0]["joints"][0]["pass"], false);

        let ok = &rpc[3]["result"];
        let file = &ok["content"][0]["resource"];
        assert_eq!(file["mimeType"], "model/gltf-binary");
        assert_eq!(file["blob"], nd[2]["result"]["dataBase64"]);
        let meta = &ok["structuredContent"];
        assert!(meta.get("dataBase64").is_none());
        assert_eq!(meta["report"]["repaired"], true);
        assert_eq!(meta["plan"]["parameters"]["angle"], 360.);
        assert_eq!(meta["plan"]["parameters"]["radius"], 0.75);
        let bytes = STANDARD.decode(file["blob"].as_str().unwrap()).unwrap();
        assert_eq!(meta["bytes"], bytes.len());
        assert!(crate::animation::pose(&bytes, 0.25).is_ok());
        let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let doc: Value = serde_json::from_slice(&bytes[20..20 + len]).unwrap();
        assert_eq!(doc["animations"][0]["name"], "rotate");
        assert_eq!(doc.get("extensionsRequired").is_none(), standard);
        let replay = json!({"plan":meta["plan"],"groups":repair["groups"],"standard":standard});
        let runs = exchange(
            false,
            &[
                json!({"op":"put","args":put()}),
                json!({"op":"animate","args":replay}),
            ],
        );
        assert_eq!(runs[1]["result"]["dataBase64"], file["blob"]);
        assert_eq!(nd[3]["result"], rpc[4]["result"]["structuredContent"]);
        assert_eq!(nd[3]["result"]["revision"], 1);
        assert_eq!(nd[3]["result"]["source"]["shape"]["size"][0], 1.);
    }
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
