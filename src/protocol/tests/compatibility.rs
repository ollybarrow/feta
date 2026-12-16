use super::*;

fn handshake(version: &str) -> Value {
    let mut init = hello();
    init["params"]["protocolVersion"] = json!(version);
    init
}

fn text_data(item: &Value) -> Value {
    assert_eq!(item["type"], "text");
    serde_json::from_str(item["text"].as_str().unwrap()).unwrap()
}

#[test]
fn clients_negotiate_versions_and_legacy_exports_keep_their_metadata() {
    for version in [
        "2024-11-05",
        "2025-03-26",
        "2025-06-18",
        "2025-11-25",
        "future",
    ] {
        let replies = exchange(
            true,
            &[
                handshake(version),
                ready(),
                method(1, "tools/list"),
                call(
                    2,
                    "put",
                    json!({"part":{"name":"base","shape":{"type":"box","size":[0.1,0.01,0.06]}}}),
                ),
                call(3, "export", json!({"format":"glb"})),
                call(4, "remove", json!({"name":"absent"})),
            ],
        );
        let expected = if version == "future" {
            "2025-11-25"
        } else {
            version
        };
        assert_eq!(replies[0]["result"]["protocolVersion"], expected);
        assert!(replies[0]["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("check_update"));
        let tools = replies[1]["result"]["tools"].as_array().unwrap();
        for t in tools {
            match t["name"].as_str().unwrap() {
                _ if version == "2024-11-05" => assert!(t.get("annotations").is_none()),
                "check_update" => {
                    assert_eq!(
                        t["annotations"],
                        json!({"readOnlyHint":true,"openWorldHint":true})
                    );
                    assert_eq!(t["inputSchema"]["properties"], json!({}));
                }
                "inspect" | "preview" | "schema" => assert_eq!(
                    t["annotations"],
                    json!({"readOnlyHint":true,"openWorldHint":false})
                ),
                "put" | "export" | "history" => assert!(t.get("annotations").is_none()),
                _ => {}
            }
        }
        let put = &replies[2]["result"];
        let file = &replies[3]["result"];
        let error = &replies[4]["result"];
        assert_eq!(text_data(&put["content"][0])["revision"], 1);
        assert_eq!(error["isError"], true);
        assert_eq!(text_data(&error["content"][0])["revision"], 1);
        let resource = &file["content"][0]["resource"];
        let bytes = STANDARD.decode(resource["blob"].as_str().unwrap()).unwrap();
        assert_eq!(&bytes[..4], b"glTF");
        let metadata = json!({"revision":1,"bytes":bytes.len(),"mimeType":"model/gltf-binary","filename":"model.glb"});
        if matches!(version, "2024-11-05" | "2025-03-26") {
            assert_eq!(text_data(&file["content"][1]), metadata);
            for result in [put, file, error] {
                assert!(result.get("structuredContent").is_none());
            }
        } else {
            assert_eq!(file["structuredContent"], metadata);
            assert_eq!(put["structuredContent"], text_data(&put["content"][0]));
            assert_eq!(error["structuredContent"], text_data(&error["content"][0]));
        }
    }
}

#[test]
fn only_march_2025_accepts_batches_after_initialization() {
    let batch = json!([call(3,"put",json!({"part":{"name":"base","shape":{"type":"box","size":[1,2,3]}}})),
        {"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":99}},
        call(4,"inspect",json!({})),method(5,"bogus")]);
    let replies = exchange(
        true,
        &[
            handshake("2025-03-26"),
            batch.clone(),
            ready(),
            batch.clone(),
            json!([ready()]),
            method(6, "ping"),
        ],
    );
    assert_eq!(replies.len(), 4);
    assert_eq!(replies[1]["error"]["code"], -32600);
    let results = replies[2].as_array().unwrap();
    assert_eq!(results.len(), 3);
    assert_eq!(results[0]["id"], 3);
    assert_eq!(
        text_data(&results[1]["result"]["content"][0])["revision"],
        1
    );
    assert_eq!(results[2]["error"]["code"], -32601);
    assert_eq!(replies[3]["id"], 6);
    let current = exchange(
        true,
        &[hello(), ready(), batch, call(6, "inspect", json!({}))],
    );
    assert_eq!(current[1]["error"]["code"], -32600);
    assert_eq!(current[2]["result"]["structuredContent"]["revision"], 0);
}

#[test]
fn compact_discovery_preserves_tool_arguments_and_validation() {
    let mut connection = mcp::Connection::new(Mode::Compact);
    let mut session = Session::default();
    let mut send = |msg| connection.handle(&mut session, Ok(msg));
    let init = send(hello()).unwrap();
    assert!(init["result"]["instructions"]
        .as_str()
        .unwrap()
        .contains("tool_schema"));
    assert_eq!(send(ready()), None);
    let compact = send(method(1, "tools/list")).unwrap();
    let tools = compact["result"]["tools"].as_array().unwrap();
    let full = exchange(true, &[hello(), ready(), method(1, "tools/list")]);
    let standard = full[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), standard.len() + 1);
    assert!(compact.to_string().len() * 2 < full[1].to_string().len());
    for (small, big) in tools.iter().zip(standard) {
        assert_eq!(small["name"], big["name"]);
        let input = &small["inputSchema"];
        assert_eq!(input["required"], big["inputSchema"]["required"]);
        for (key, arg) in big["inputSchema"]["properties"].as_object().unwrap() {
            assert_eq!(
                input["properties"][key]["type"],
                arg["type"].as_str().unwrap_or("string")
            );
        }
        for keyword in ["$ref", "$defs", "oneOf", "anyOf", "allOf", "if", "then"] {
            assert!(!input.to_string().contains(&format!("\"{keyword}\":")));
        }
        let schema = send(call(2, "tool_schema", json!({"name":small["name"]}))).unwrap();
        assert_eq!(schema["result"]["structuredContent"], big["inputSchema"]);
    }
    assert_eq!(tools.last().unwrap()["name"], "tool_schema");
    for args in [
        json!({}),
        json!({"name":"unknown"}),
        json!({"name":"put","extra":true}),
    ] {
        assert_eq!(
            send(call(3, "tool_schema", args)).unwrap()["result"]["isError"],
            true
        );
    }
    assert_eq!(
        send(call(
            4,
            "put",
            json!({"part":{"name":"base","shape":{"type":"box","size":[1,2]}}})
        ))
        .unwrap()["result"]["isError"],
        true
    );
    assert_eq!(
        send(call(5, "inspect", json!({}))).unwrap()["result"]["structuredContent"]["revision"],
        0
    );
    assert_eq!(
        send(call(
            6,
            "put",
            json!({"part":{"name":"base","shape":{"type":"box","size":[1,2,3]}}})
        ))
        .unwrap()["result"]["structuredContent"]["revision"],
        1
    );
    assert_eq!(
        send(call(
            7,
            "export",
            json!({"format":"glb","path":"invalid.glb"})
        ))
        .unwrap()["result"]["isError"],
        true
    );
}
