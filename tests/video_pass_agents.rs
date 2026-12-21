use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use png::{BitDepth, ColorType};
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn part(name: &str, x: f64) -> Value {
    json!({"part":{"name":name,"shape":{"type":"box","size":[1,1,1],"center":[x,0,0]}}})
}

fn frame(mut fields: Value) -> Value {
    fields["frame"] = json!(0);
    fields["storyboard"] = json!({"fps":24,"size":[128,64],
        "shots":[{"frames":1,"from":[0,0,1],"to":[0,0,1]}]});
    fields
}

fn image(encoded: &Value, color: ColorType, depth: BitDepth) -> Vec<u8> {
    let bytes = STANDARD.decode(encoded.as_str().unwrap()).unwrap();
    let mut reader = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (128, 64));
    assert_eq!((info.color_type, info.bit_depth), (color, depth));
    pixels
}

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
fn depth_png_and_metadata_match_across_transports() {
    let put = part("body", 0.);
    let depth = frame(json!({"pass":"depth","depthRange":2.0,"ifRevision":1}));
    let lines = exchange(
        "serve",
        &[
            json!({"op":"put","args":put}),
            json!({"op":"video_frame","args":depth}),
        ],
    );
    let mut report = lines[1]["result"].clone();
    let png = report.as_object_mut().unwrap().remove("pngBase64").unwrap();
    assert_eq!(report["revision"], 1);
    assert_eq!(report["pass"], "depth");
    assert_eq!(report["passInfo"]["depthRange"], 2.0);
    let pixels = image(&png, ColorType::Grayscale, BitDepth::Sixteen);
    let i = 2 * (32 * 128 + 64);
    let z = u16::from_be_bytes([pixels[i], pixels[i + 1]]);
    assert_eq!(&pixels[..2], &[0, 0]);
    assert!(z > 32768 && z < 65535);
    let mcp = exchange(
        "mcp",
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","clientInfo":{"name":"passes","version":"1"},"capabilities":{}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"put","arguments":put}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"video_frame","arguments":depth}}),
        ],
    );
    let result = &mcp[2]["result"];
    assert_eq!(result["structuredContent"], report);
    assert_eq!(result["content"][1]["data"], png);
    assert_eq!(result["content"][1]["mimeType"], "image/png");
}

#[test]
fn mask_matches_visible_part_ids_and_ordinary_frames_are_unchanged() {
    let mut s = Session::default();
    run(&mut s, "put", part("left", -0.7)).unwrap();
    run(&mut s, "put", part("right", 0.7)).unwrap();
    let before = s.inspect(None).unwrap();
    let mut render = |fields| run(&mut s, "video_frame", frame(fields)).unwrap();
    let plain = render(json!({}));
    assert!(plain.get("passInfo").is_none() && plain.get("pass").is_none());
    let beauty = render(json!({"pass":"beauty"}));
    assert_eq!(plain["pngBase64"], beauty["pngBase64"]);
    let parts = render(json!({"pass":"parts"}));
    let ids = image(&parts["pngBase64"], ColorType::Rgb, BitDepth::Eight);
    let mask = render(json!({"pass":"mask","mask":["left"]}));
    let pixels = image(&mask["pngBase64"], ColorType::Grayscale, BitDepth::Eight);
    let table = parts["passInfo"]["parts"].as_array().unwrap();
    let left = table.iter().find(|item| item["name"] == "left").unwrap();
    let count = pixels.iter().filter(|&&v| v == 255).count();
    assert!(count > 0);
    assert_eq!(left["pixels"], count);
    assert_eq!(mask["passInfo"]["maskPixels"], count);
    for (rgb, pixel) in ids.chunks_exact(3).zip(pixels) {
        let color = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
        let included = left["color"].as_str().unwrap().eq_ignore_ascii_case(&color);
        assert_eq!(pixel, if included { 255 } else { 0 });
    }
    let all = render(json!({"pass":"mask"}));
    let info = &all["passInfo"];
    assert_eq!(info["maskPixels"], info["foregroundPixels"]);
    assert!(info["maskPixels"].as_u64().unwrap() > count as u64);
    let normals = render(json!({"pass":"normal"}));
    assert_eq!(normals["passInfo"]["camera"], info["camera"]);
    assert_eq!(s.inspect(None).unwrap(), before);
}

#[test]
fn discover_passes_and_reject_ambiguous_requests() {
    let mut s = Session::default();
    run(&mut s, "put", part("body", 0.)).unwrap();
    for query in [
        "depth map",
        "normal pass",
        "part mask",
        "object ID",
        "render passes",
    ] {
        let hits = run(&mut s, "discover_tools", json!({"query":query,"limit":1})).unwrap();
        assert_eq!(hits["ranked"][0], "video_frame", "{query}");
    }
    let schema = run(&mut s, "discover_tools", json!({"name":"video_frame"})).unwrap();
    let props = &schema["tool"]["inputSchema"]["properties"];
    assert_eq!(
        props["pass"]["enum"],
        json!(["beauty", "depth", "normal", "parts", "mask", "overlay", "clean"])
    );
    for invalid in [
        json!({"pass":null}),
        json!({"pass":"unknown"}),
        json!({"mask":["body"]}),
        json!({"pass":"mask","mask":null}),
        json!({"pass":"mask","mask":[]}),
        json!({"pass":"mask","mask":["body","body"]}),
        json!({"pass":"mask","mask":["missing"]}),
        json!({"pass":"depth","mask":["body"]}),
        json!({"pass":"parts","depthRange":1}),
        json!({"pass":"depth","depthRange":0}),
        json!({"pass":"depth","depthRange":1e80}),
    ] {
        assert!(
            run(&mut s, "video_frame", frame(invalid.clone())).is_err(),
            "{invalid}"
        );
    }
    assert_eq!(s.revision, 1);
}
