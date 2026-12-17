use super::*;

fn part(name: &str) -> Value {
    json!({"name":name,"shape":{"type":"box","size":[0.08,0.04,0.01]}})
}

fn review(id: u32, mode: Mode, args: Value) -> Value {
    if mode == Mode::Discover {
        call(
            id,
            "call_tool",
            json!({"name":"visual_review","arguments":args}),
        )
    } else {
        call(id, "visual_review", args)
    }
}

fn check_image(reply: &Value) -> Value {
    assert_eq!(reply["isError"], false);
    let blocks = reply["content"].as_array().unwrap();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0]["type"], "text");
    let metadata: Value = serde_json::from_str(blocks[0]["text"].as_str().unwrap()).unwrap();
    assert!(metadata.get("pngBase64").is_none());
    assert_eq!(blocks[1]["type"], "image");
    assert_eq!(blocks[1]["mimeType"], "image/png");
    let bytes = STANDARD
        .decode(blocks[1]["data"].as_str().unwrap())
        .unwrap();
    let reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (128, 128));
    metadata
}

#[test]
fn modes_expose_the_schema_and_keep_visual_evidence_bound_to_the_revision() {
    for mode in [Mode::Full, Mode::Compact, Mode::Discover] {
        let mut connection = mcp::Connection::new(mode);
        let mut session = Session::default();
        let mut send = |msg| connection.handle(&mut session, Ok(msg));
        send(hello()).unwrap();
        assert_eq!(send(ready()), None);
        let list = send(method(1, "tools/list")).unwrap();
        let descriptor = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "visual_review");
        if mode == Mode::Discover {
            assert!(descriptor.is_none());
        } else {
            let tool = descriptor.unwrap();
            assert_eq!(
                tool["annotations"],
                json!({"readOnlyHint":true,"openWorldHint":false})
            );
            assert_eq!(tool["inputSchema"]["properties"]["point"]["type"], "array");
        }
        let query = json!({"name":"visual_review"});
        let response = send(call(2, "discover_tools", query.clone())).unwrap();
        let discovered = &response["result"]["structuredContent"];
        assert_eq!(discovered["group"], "vision");
        let schema = &discovered["tool"]["inputSchema"];
        assert_eq!(schema["properties"]["ifRevision"]["type"], "integer");
        assert!(schema["examples"][0].is_object());
        if mode != Mode::Full {
            let full = send(call(3, "tool_schema", query)).unwrap();
            assert_eq!(full["result"]["structuredContent"], *schema);
        }

        let args = json!({
            "view":"front","size":128,"point":[64,64],"ifRevision":0,
            "scene":{"version":1,"name":"Example","parts":[part("plate")]}
        });
        let response = send(review(4, mode, args.clone())).unwrap();
        let result = &response["result"];
        let report = check_image(result);
        assert_eq!(result["structuredContent"], report);
        assert_eq!(report["pass"], true);
        assert_eq!(report["point"]["part"], "plate");
        assert_eq!(report["point"]["worldM"].as_array().unwrap().len(), 3);
        assert_eq!(report["revision"], 0);

        let mut silent = args.clone();
        silent["images"] = json!(false);
        let response = send(review(5, mode, silent)).unwrap();
        let result = &response["result"];
        assert_eq!(result["content"].as_array().unwrap().len(), 1);
        assert_eq!(result["structuredContent"]["point"], report["point"]);
        assert!(result["structuredContent"].get("pngBase64").is_none());

        let mut stale = args;
        stale["ifRevision"] = json!(1);
        let response = send(review(6, mode, stale)).unwrap();
        let result = &response["result"];
        assert_eq!(result["isError"], true);
        assert_eq!(result["content"].as_array().unwrap().len(), 1);
        assert_eq!(
            result["structuredContent"]["error"]["code"],
            "revision_conflict"
        );
        assert_eq!(session.revision, 0);
        assert!(session.meshes().is_empty());
    }
}

#[test]
fn legacy_clients_receive_the_same_inline_metadata_and_image_for_a_loaded_scene() {
    for version in ["2024-11-05", "2025-03-26"] {
        let mut init = hello();
        init["params"]["protocolVersion"] = json!(version);
        let responses = exchange(
            true,
            &[
                init,
                ready(),
                call(1, "put", json!({"part":part("base")})),
                call(2, "inspect", json!({"name":"base"})),
                call(
                    3,
                    "visual_review",
                    json!({"ifRevision":1,"view":"front","point":[64,64],"size":128,"images":true}),
                ),
                call(4, "inspect", json!({"name":"base"})),
            ],
        );
        let result = &responses[3]["result"];
        assert!(result.get("structuredContent").is_none());
        let metadata = check_image(result);
        assert_eq!(metadata["point"]["part"], "base");
        assert_eq!(metadata["revision"], 1);
        assert_eq!(responses[2]["result"]["isError"], false);
        assert_eq!(responses[2]["result"], responses[4]["result"]);
    }
}
