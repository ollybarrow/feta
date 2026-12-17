use super::pixels;
use base64::{engine::general_purpose::STANDARD, Engine};
use png::ColorType::Rgba;
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn exchange(command: &str, messages: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_feta"))
        .arg(command)
        .env("FETA_UPDATE_CHECK", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    for msg in messages {
        writeln!(child.stdin.as_mut().unwrap(), "{msg}").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn agents_receive_the_same_alpha_png_with_material_opacity_preserved() {
    let put = json!({"part":{"name":"pane","material":{"alpha_mode":"blend","opacity":0.5},
        "shape":{"type":"box","size":[1,1,0.1]}}});
    let lines = exchange(
        "serve",
        &[
            json!({"op":"put","args":put}),
            json!({"op":"preview","args":{"size":64,"view":"front","background":"transparent"}}),
            json!({"op":"preview","args":{"size":64,"studio":true,"transparent":true,"keepShadow":true}}),
            json!({"op":"preview","args":{"background":"red"}}),
            json!({"op":"preview","args":{"background":"studio","transparent":true}}),
            json!({"op":"preview","args":{"transparent":true,"keepShadow":true}}),
            json!({"op":"inspect"}),
        ],
    );
    assert_eq!(lines[0]["ok"], true);
    let data = &lines[1]["result"]["pngBase64"];
    let rgba = pixels(&STANDARD.decode(data.as_str().unwrap()).unwrap(), Rgba);
    assert_eq!(rgba[3], 0);
    // Sample inside one triangle of the single-sided, half-opaque pane.
    assert!((127..=128).contains(&rgba[4 * (32 * 64 + 30) + 3]));
    assert_eq!(lines[2]["ok"], true);
    for reply in &lines[3..6] {
        assert_eq!(reply["ok"], false);
    }
    assert_eq!(lines[6]["result"]["revision"], 1);

    let mcp = exchange(
        "mcp",
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","clientInfo":{"name":"test","version":"1"},"capabilities":{}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"put","arguments":put}}),
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"preview",
            "arguments":{"size":64,"view":"front","transparent":true}}}),
        ],
    );
    let preview = mcp[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "preview")
        .unwrap();
    assert_eq!(
        preview["inputSchema"]["properties"]["resolution"]["enum"],
        json!(["4k"])
    );
    for key in ["background", "transparent", "keepShadow"] {
        assert!(
            preview["inputSchema"]["properties"].get(key).is_some(),
            "{key}"
        );
    }
    let image = &mcp[3]["result"]["content"][0];
    assert_eq!(image["mimeType"], "image/png");
    assert_eq!(&image["data"], data);
}
