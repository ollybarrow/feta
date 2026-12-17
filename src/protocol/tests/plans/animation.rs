use super::*;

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
fn both_transports_deliver_the_same_accepted_fbx_animation() {
    let mut req = spin();
    req["format"] = json!("fbx");
    let mut good = req.clone();
    good["repair"] = json!(true);
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", put()),
            call(2, "animate", req.clone()),
            call(3, "animate", good.clone()),
        ],
    );
    assert_eq!(
        rpc[2]["result"]["structuredContent"]["error"]["code"],
        "motion_failed"
    );
    let success = &rpc[3]["result"];
    let file = &success["content"][0]["resource"];
    let result = &success["structuredContent"];
    assert_eq!(result["report"]["profile"], "fbx");
    assert_eq!(result["plan"]["parameters"]["angle"], 360.);
    assert!(file["uri"].as_str().unwrap().ends_with(".fbx"));
    assert_eq!(file["mimeType"], "application/octet-stream");
    let data = STANDARD.decode(file["blob"].as_str().unwrap()).unwrap();
    assert_eq!(result["bytes"], data.len());
    assert!(String::from_utf8(data).unwrap().contains("AnimationStack:"));
    let mut invalid = good.clone();
    invalid["standard"] = json!(true);
    let lines = exchange(
        false,
        &[
            json!({"op":"put","args":put()}),
            json!({"op":"animate","args":good}),
            json!({"op":"animate","args":invalid}),
        ],
    );
    assert_eq!(lines[1]["result"]["dataBase64"], file["blob"]);
    assert_eq!(lines[2]["ok"], false);
}
