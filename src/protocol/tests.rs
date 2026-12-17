mod compatibility;
mod export;
mod history;
mod plans;
mod reverse;
mod understand;
mod visual_review;

use super::*;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::io::Cursor;

fn exchange(mcp: bool, lines: &[Value]) -> Vec<Value> {
    let input = lines
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let mut output = Vec::new();
    serve_io(mcp, Cursor::new(input), &mut output).unwrap();
    serde_json::Deserializer::from_slice(&output)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn hello() -> Value {
    json!({"jsonrpc":"2.0","id":"hello","method":"initialize","params":{
        "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}
    }})
}

fn ready() -> Value {
    json!({"jsonrpc":"2.0","method":"notifications/initialized"})
}

fn method(id: u32, name: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":name})
}

fn call(id: u32, name: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}})
}

#[test]
fn mcp_tool_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("cube.glb");
    let replies = exchange(
        true,
        &[
            hello(),
            ready(),
            method(1, "tools/list"),
            call(
                2,
                "load",
                json!({"scene":{"version":1,"name":"demo","parts":[]}}),
            ),
            call(
                3,
                "put",
                json!({"part":{"name":"cube","shape":{"type":"box","size":[1,2,3]}},"ifRevision":1}),
            ),
            call(
                4,
                "edit",
                json!({"name":"cube","changes":{"color":"#ff0000"},"ifRevision":2}),
            ),
            call(5, "inspect", json!({"name":"cube"})),
            call(6, "export", json!({"path":path,"ifRevision":3})),
            call(7, "schema", json!({})),
            call(8, "remove", json!({"name":"cube","ifRevision":3})),
            call(9, "inspect", json!({})),
        ],
    );
    assert_eq!(replies.len(), 10);
    assert_eq!(replies[0]["id"], "hello");
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-11-25");
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools
        .iter()
        .map(|t| {
            assert_eq!(t["inputSchema"]["type"], "object");
            assert!(!t["description"].as_str().unwrap().is_empty());
            t["name"].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        &names[..20],
        [
            "load",
            "put",
            "edit",
            "remove",
            "inspect",
            "preview",
            "export",
            "batch",
            "assembly",
            "electronics",
            "tolerance",
            "wiring",
            "print",
            "history",
            "parametric",
            "animate",
            "reverse",
            "understand",
            "schema",
            "check_update"
        ]
    );
    for reply in &replies[2..] {
        let r = &reply["result"];
        assert_eq!(r["isError"], false);
        let text: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, r["structuredContent"]);
    }
    assert_eq!(
        replies[5]["result"]["structuredContent"]["source"]["color"],
        "#ff0000"
    );
    assert_eq!(replies[9]["result"]["structuredContent"]["parts"], 0);
    assert_eq!(&std::fs::read(path).unwrap()[..4], b"glTF");
}

#[test]
fn mcp_preview_and_failures() {
    let lines = [
        method(0, "tools/list"),
        hello(),
        method(1, "tools/list"),
        ready(),
        method(2, "bogus"),
        call(3, "bogus", json!({})),
        call(4, "inspect", Value::Null),
        call(
            5,
            "put",
            json!({"part":{"name":"cube","shape":{"type":"box","size":[1,2,3]}}}),
        ),
        call(6, "preview", json!({"size":96,"view":"side"})),
        call(7, "preview", json!({"view":"tilted"})),
        method(8, "ping"),
    ];
    let replies = exchange(true, &lines);
    assert_eq!(replies.len(), 10);
    for (idx, code) in [
        (0, -32002),
        (2, -32002),
        (3, -32601),
        (4, -32602),
        (5, -32602),
    ] {
        assert_eq!(replies[idx]["error"]["code"], code);
    }
    let preview = &replies[7]["result"];
    assert!(preview.get("structuredContent").is_none());
    let img = &preview["content"][0];
    assert_eq!(img["mimeType"], "image/png");
    let bytes = STANDARD.decode(img["data"].as_str().unwrap()).unwrap();
    let reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (96, 96));
    assert_eq!(replies[8]["result"]["structuredContent"]["revision"], 1);
    assert_eq!(replies[8]["result"]["isError"], true);
    assert_eq!(replies[9]["result"], json!({}));
}

#[test]
fn ndjson_rejects_duplicate_fields_without_mutation() {
    let input = br#"{"id":"a","op":"put","args":{"part":{"name":"box","shape":{"type":"box","size":[1,2,3],"size":[4,5,6]}}}}
{"id":5,"op":"inspect"}"#;
    let mut output = Vec::new();
    serve_io(false, Cursor::new(input), &mut output).unwrap();
    let rows: Vec<Value> = serde_json::Deserializer::from_slice(&output)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(rows[0]["error"]["code"], "invalid_request");
    assert_eq!(rows[1]["id"], 5);
    assert_eq!(rows[1]["result"]["parts"], 0);
}

#[test]
fn transport_bounds_and_rpc_parse_errors() {
    let bad = vec![b' '; MAX_INPUT + 1];
    assert!(serve_io(false, Cursor::new(bad), Vec::new()).is_err());
    let mut output = Vec::new();
    serve_io(true, Cursor::new(b"{\n[]\n"), &mut output).unwrap();
    let r: Vec<Value> = serde_json::Deserializer::from_slice(&output)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(r[0]["error"]["code"], -32700);
    assert_eq!(r[1]["error"]["code"], -32600);
}
