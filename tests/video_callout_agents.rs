//! Tracked product labels work in a live session without a file or a movie encoder.
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn put() -> Value {
    json!({"part":{"name":"Lens","shape":{"type":"box","size":[1,1,0.5]}}})
}

fn frame() -> Value {
    json!({
        "ifRevision":1, "frame":1,
        "storyboard":{"size":[640,360],"fps":8,
            "shots":[{"from":[0,0,1],"to":[0,0,1],"frames":4}]},
        "callouts":{"accent":"#F05222","cues":[
            {"part":"Lens","text":"Optics","detail":"35 mm","slot":"topLeft","start":1,"end":3}
        ]}
    })
}

fn exchange(command: &str, messages: &[Value]) -> Value {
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
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let line = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .next_back()
        .unwrap();
    serde_json::from_str::<Value>(line).unwrap()["result"].take()
}

#[test]
fn overlay_and_tracking_metadata_survive_both_transports() {
    let mut args = frame();
    args["pass"] = json!("overlay");
    let mut report = exchange(
        "serve",
        &[
            json!({"op":"put","args":put()}),
            json!({"op":"video_frame","args":args}),
        ],
    );
    let png = report.as_object_mut().unwrap().remove("pngBase64").unwrap();
    assert_eq!(report["revision"], 1);
    let label = &report["passInfo"]["callouts"][0];
    assert_eq!(label["status"], "visible");
    assert_eq!(label["part"], "Lens");
    assert_eq!(label["target"].as_array().unwrap().len(), 2);
    let bytes = STANDARD.decode(png.as_str().unwrap()).unwrap();
    let mut reader = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!((info.width, info.height), (640, 360));
    assert!(data.chunks_exact(4).any(|p| p[3] > 0));
    assert!(data.chunks_exact(4).any(|p| p[3] == 0));
    let mcp = exchange(
        "mcp",
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "protocolVersion":"2025-11-25","clientInfo":{"name":"labels","version":"1"},"capabilities":{}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"put","arguments":put()}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"video_frame","arguments":args}}),
        ],
    );
    assert_eq!(mcp["structuredContent"], report);
    assert_eq!(mcp["content"][1]["mimeType"], "image/png");
    assert_eq!(mcp["content"][1]["data"], png);
}

#[test]
fn labels_apply_only_during_the_cue_and_leave_the_original_plate_available() {
    let mut session = Session::default();
    run(&mut session, "put", put()).unwrap();
    let before = session.inspect(None).unwrap();
    let mut render = |args| run(&mut session, "video_frame", args).unwrap();
    let mut args = frame();
    args.as_object_mut().unwrap().remove("callouts");
    let original = render(args);
    assert!(original.get("callouts").is_none());
    let mut args = frame();
    let labeled = render(args.clone());
    assert_eq!(labeled["callouts"][0]["status"], "visible");
    assert!(labeled["pngBase64"] != original["pngBase64"]);
    args["pass"] = json!("clean");
    let clean = render(args);
    assert!(clean["pngBase64"] == original["pngBase64"]);
    let mut expired = frame();
    expired["frame"] = json!(3);
    let result = render(expired);
    assert_eq!(result["callouts"], json!([]));
    assert!(result["pngBase64"] == original["pngBase64"]);
    assert_eq!(session.inspect(None).unwrap(), before);
}

#[test]
fn discover_labels_and_reject_incomplete_or_stale_requests() {
    let mut session = Session::default();
    run(&mut session, "put", put()).unwrap();
    for query in ["tracked callouts", "label moving parts", "overlay graphics"] {
        let hits = run(
            &mut session,
            "discover_tools",
            json!({"query":query,"limit":1}),
        )
        .unwrap();
        assert_eq!(hits["ranked"][0], "video_frame", "{query}");
    }
    let schema = run(
        &mut session,
        "discover_tools",
        json!({"name":"video_frame"}),
    )
    .unwrap();
    let cues = &schema["tool"]["inputSchema"]["properties"]["callouts"]["properties"]["cues"];
    assert_eq!(cues["maxItems"], 128);
    assert_eq!(
        cues["items"]["properties"]["slot"]["enum"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    let mut stale = frame();
    stale["ifRevision"] = json!(0);
    assert_eq!(
        run(&mut session, "video_frame", stale).unwrap_err().code,
        "revision_conflict"
    );
    for key in ["overlay", "clean"] {
        let mut args = frame();
        args.as_object_mut().unwrap().remove("callouts");
        args["pass"] = json!(key);
        assert!(run(&mut session, "video_frame", args).is_err(), "{key}");
    }
    for invalid in [
        Value::Null,
        json!({}),
        json!({"cues":[]}),
        json!({"cues":[["Lens","Label",null,"topRight",0,1,0]]}),
        json!("labels.json"),
    ] {
        let mut args = frame();
        args["callouts"] = invalid;
        assert!(run(&mut session, "video_frame", args).is_err());
    }
    let mut args = frame();
    args["callouts"]["cues"][0]["part"] = json!("Gone");
    assert!(run(&mut session, "video_frame", args).is_err());
    assert_eq!(session.revision, 1);
}
