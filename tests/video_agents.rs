use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn part() -> Value {
    json!({"name":"Camera","color":"#C55122","shape":{"type":"box","size":[0.16,0.08,0.04]}})
}

fn scene() -> Session {
    let mut s = Session::default();
    run(&mut s, "put", json!({"part":part()})).unwrap();
    s
}

fn check_png(encoded: &Value) {
    let bytes = STANDARD.decode(encoded.as_str().unwrap()).unwrap();
    let mut reader = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (160, 90));
    let stride = info.color_type.samples();
    assert!(pixels.chunks_exact(stride).any(|p| p != &pixels[..stride]));
}

#[test]
fn filmmakers_can_find_tools_without_knowing_operation_names() {
    let mut s = Session::default();
    for (query, expected) in [
        ("make a sizzle reel", "plan_video"),
        ("product turntable", "plan_video"),
        ("preview a shot", "video_frame"),
        ("realistic video frame", "video_frame"),
        ("realistic keyframe preview", "video_frame"),
    ] {
        let page = run(&mut s, "discover_tools", json!({"query":query})).unwrap();
        assert_eq!(page["ranked"][0], expected, "{query}: {page}");
    }
}

#[test]
fn discover_plan_and_render_without_touching_the_session() {
    let mut s = scene();
    let before = s.inspect(None).unwrap();
    let tools = run(
        &mut s,
        "discover_tools",
        json!({"query":"video","details":true}),
    )
    .unwrap();
    for name in ["plan_video", "video_frame"] {
        assert!(tools["groups"]
            .as_object()
            .unwrap()
            .values()
            .any(|group| group
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["name"] == name && item["readOnly"] == true)));
    }
    let plan = run(
        &mut s,
        "plan_video",
        json!({"preset":"orbit","seconds":2,"fps":12,
        "size":[160,90],"focus":"Camera","background":"#243446","ifRevision":1}),
    )
    .unwrap();
    assert_eq!(plan["frames"], 24);
    assert_eq!(plan["storyboard"]["shots"][0]["focus"], "Camera");
    assert_eq!(plan["storyboard"]["shots"][0]["background"], "#243446");
    let proof = run(
        &mut s,
        "video_frame",
        json!({"storyboard":plan["storyboard"],
        "frame":6,"ifRevision":plan["revision"]}),
    )
    .unwrap();
    check_png(&proof["pngBase64"]);
    assert_eq!(proof["frame"], 6);
    assert_eq!(proof["revision"], 1);
    assert_eq!(s.inspect(None).unwrap(), before);
}

#[test]
fn native_keyframe_finishes_are_optional_local_and_read_only() {
    let mut s = scene();
    let before = s.inspect(None).unwrap();
    let mut render = |mut args: Value| {
        args["storyboard"] = json!({"fps":24,"size":[160,90],
            "shots":[{"frames":1,"from":[15,20,1],"to":[15,20,1]}]});
        args["frame"] = json!(0);
        run(&mut s, "video_frame", args).map(|mut result| result["pngBase64"].take())
    };
    let plain = render(json!({})).unwrap();
    let finish = render(json!({"finishes":{"Camera":"leather"}})).unwrap();
    check_png(&finish);
    assert!(plain != finish);
    let commercial = json!({"realism":"commercial","finishes":{"Camera":"leather"}});
    assert!(finish == render(commercial).unwrap());
    let styled = json!({"realism":"cinematic","style":"luxury","protect":["Camera"]});
    check_png(&render(styled).unwrap());
    for invalid in [
        json!({"style":"unknown"}),
        json!({"realism":"unknown"}),
        json!({"finishes":{"Camera":"unknown"}}),
        json!({"protect":["Absent"]}),
        json!({"reference":"private.png"}),
        json!({"enhance":"nano-banana-3"}),
    ] {
        assert!(render(invalid.clone()).is_err(), "{invalid}");
    }
    assert_eq!(s.inspect(None).unwrap(), before);
}

#[test]
fn rejects_stale_plans_bad_targets_and_frame_indices() {
    let mut s = scene();
    for args in [
        json!({"focus":"missing"}),
        json!({"fps":0}),
        json!({"size":[160,91]}),
        json!({"background":"transparent"}),
        json!({"output":"disk.mp4"}),
    ] {
        assert!(run(&mut s, "plan_video", args).is_err());
    }
    let board = run(&mut s, "plan_video", json!({})).unwrap()["storyboard"].take();
    let stale = run(
        &mut s,
        "video_frame",
        json!({"storyboard":board,"frame":0,"ifRevision":0}),
    )
    .unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    assert!(run(
        &mut s,
        "video_frame",
        json!({"storyboard":board,"frame":144})
    )
    .is_err());
    assert_eq!(s.revision, 1);
}

#[test]
fn mcp_frame_has_one_image_and_separate_metadata() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(["mcp", "--compact"])
        .env("FETA_UPDATE_CHECK", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let call = |id, name: &str, args| {
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
        "params":{"name":name,"arguments":args}})
    };
    let mut stdin = child.stdin.take().unwrap();
    for request in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25",
            "clientInfo":{"name":"video","version":"1"},"capabilities":{}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        call(2, "put", json!({"part":part()})),
        call(
            3,
            "video_frame",
            json!({"frame":1,"storyboard":{"fps":12,"size":[160,90],
            "shots":[{"frames":6,"from":[0,10,1],"to":[30,10,1]}]}}),
        ),
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let last = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .next_back()
        .unwrap();
    let response: Value = serde_json::from_str(last).unwrap();
    let result = &response["result"];
    assert_eq!(result["structuredContent"]["revision"], 1, "{response}");
    assert!(result["structuredContent"].get("pngBase64").is_none());
    assert!(!result["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("pngBase64"));
    assert_eq!(result["content"].as_array().unwrap().len(), 2);
    assert_eq!(result["content"][1]["mimeType"], "image/png");
    check_png(&result["content"][1]["data"]);
}
