use super::*;

fn discs() -> Value {
    let disc = |name: &str, z: f64| {
        json!({"name":name,"shape":{"type":"lathe","axis":[1,0,0],
        "origin":[0,0.4,z],"profile":[[-0.05,0.4],[0.05,0.4]],"segments":32}})
    };
    json!({"scene":{"version":1,"name":"demo","parts":[disc("one",0.),disc("two",1.5)]}})
}
fn cube() -> Value {
    json!({"part":{"name":"wheel","shape":{"type":"box","size":[1,1,1]}}})
}
#[test]
fn default_session_analysis_and_opt_in_animation_are_read_only() {
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":discs()}),
            json!({"op":"understand"}),
            json!({"op":"understand","args":{"ifRevision":1,"animate":true}}),
            json!({"op":"inspect"}),
        ],
    );
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", discs()),
            call(2, "understand", json!({})),
            call(3, "understand", json!({"ifRevision":1,"animate":true})),
            call(4, "inspect", json!({})),
        ],
    );
    let study = &nd[1]["result"];
    assert_eq!(study, &rpc[2]["result"]["structuredContent"]);
    assert_eq!(study["assembly"]["recognized"], true);
    assert_eq!(study["revision"], 1);
    assert_eq!(study["plan"]["joints"].as_array().unwrap().len(), 2);
    assert!(study.get("dataBase64").is_none());
    let file = &rpc[3]["result"]["content"][0]["resource"];
    let meta = &rpc[3]["result"]["structuredContent"];
    assert_eq!(file["mimeType"], "model/gltf-binary");
    assert_eq!(file["blob"], nd[2]["result"]["dataBase64"]);
    assert_eq!(meta["assembly"], study["assembly"]);
    assert!(meta.get("dataBase64").is_none());
    assert_eq!(meta["report"]["pass"], true);
    let bytes = STANDARD.decode(file["blob"].as_str().unwrap()).unwrap();
    assert_eq!(meta["bytes"], bytes.len());
    assert!(crate::animation::pose(&bytes, 0.5).is_ok());
    assert_eq!(nd[3]["result"], rpc[4]["result"]["structuredContent"]);
    assert_eq!(nd[3]["result"]["revision"], 1);
}
#[test]
fn static_glb_and_insufficient_evidence() {
    for standard in [true, false] {
        let export = exchange(
            false,
            &[
                json!({"op":"load","args":discs()}),
                json!({"op":"export","args":{"format":"glb","standard":standard}}),
            ],
        );
        let args = json!({"glbBase64":export[1]["result"]["dataBase64"],"animate":true});
        let rpc = exchange(
            true,
            &[
                hello(),
                ready(),
                call(1, "put", cube()),
                call(2, "understand", args.clone()),
                call(3, "understand", json!({"animate":true})),
            ],
        );
        let nd = exchange(
            false,
            &[
                json!({"op":"understand","args":args}),
                json!({"op":"put","args":cube()}),
                json!({"op":"understand","args":{"animate":true}}),
            ],
        );
        assert_eq!(nd[0]["result"]["revision"], 0);
        assert_eq!(rpc[2]["result"]["structuredContent"]["revision"], 1);
        assert_eq!(
            rpc[2]["result"]["content"][0]["resource"]["blob"],
            nd[0]["result"]["dataBase64"]
        );
        assert_eq!(nd[0]["result"]["report"]["pass"], true);
        let none = &nd[2]["result"];
        assert_eq!(none, &rpc[3]["result"]["structuredContent"]);
        assert_eq!(none["assembly"]["recognized"], false);
        assert_eq!(none["plan"], Value::Null);
        assert_eq!(none["revision"], 1);
        assert!(none.get("dataBase64").is_none());
    }
}

#[test]
fn rejects_invalid_bytes_flags_and_stale_session() {
    let replies = exchange(
        false,
        &[
            json!({"op":"put","args":cube()}),
            json!({"op":"understand","args":{"ifRevision":0,"glbBase64":"not base64"}}),
            json!({"op":"understand","args":{"glbBase64":"!"}}),
            json!({"op":"understand","args":{"glbBase64":STANDARD.encode(b"bad glb")}}),
            json!({"op":"understand","args":{"path":"external.glb"}}),
            json!({"op":"understand","args":{"animate":"yes"}}),
            json!({"op":"inspect"}),
        ],
    );
    assert_eq!(replies[1]["error"]["code"], "revision_conflict");
    for invalid in &replies[2..6] {
        assert_eq!(invalid["error"]["code"], "invalid_request");
    }
    assert_eq!(replies[6]["result"]["revision"], 1);
}
