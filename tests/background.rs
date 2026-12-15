//! Exercise PNGs from the public commands and both agent transports.
use base64::{engine::general_purpose::STANDARD, Engine};
use png::ColorType::{Rgb, Rgba};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn run(dir: &Path, args: &[&str], ok: bool) {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let scene = json!({"version":1,"name":"Box","parts":[
        {"name":"block","color":"#c73519","shape":{"type":"box","size":[1,1,1]}}
    ]});
    fs::write(tmp.path().join("box.json"), scene.to_string()).unwrap();
    run(tmp.path(), &["build", "box.json", "-o", "box.glb"], true);
    tmp
}

fn pixels(bytes: &[u8], format: png::ColorType) -> Vec<u8> {
    let mut reader = png::Decoder::new(bytes).read_info().unwrap();
    assert_eq!(reader.info().color_type, format);
    let mut data = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut data).unwrap();
    data
}

#[test]
fn studio_has_clear_corners_opaque_surfaces_and_partial_edges_with_optional_shadows() {
    let tmp = fixture();
    let render = |opts: &[&str]| {
        let mut args = vec![
            "render",
            "box.glb",
            "--size",
            "64x64",
            "--samples",
            "4",
            "-o",
            "out.png",
        ];
        args.extend_from_slice(opts);
        run(tmp.path(), &args, true);
        fs::read(tmp.path().join("out.png")).unwrap()
    };
    let cutout = pixels(&render(&["--transparent"]), Rgba);
    let center = 4 * (32 * 64 + 32);
    assert_eq!(cutout[3], 0);
    assert_eq!(cutout[center + 3], 255);
    assert!(cutout.chunks_exact(4).any(|p| (1..255).contains(&p[3])));

    // A uniformly lit face keeps its full RGB at the silhouette. Only
    // coverage changes, so compositing cannot introduce a dark fringe.
    let face = pixels(
        &render(&["--transparent", "--view", "front", "--bounces", "0"]),
        Rgba,
    );
    let edge = face
        .chunks_exact(4)
        .find(|p| (1..255).contains(&p[3]))
        .unwrap();
    for channel in 0..3 {
        assert!(edge[channel].abs_diff(face[center + channel]) <= 2);
    }

    let shadow = pixels(
        &render(&["--background", "transparent", "--keep-shadow"]),
        Rgba,
    );
    assert_eq!(&shadow[center..center + 4], &cutout[center..center + 4]);
    assert!(cutout
        .chunks_exact(4)
        .zip(shadow.chunks_exact(4))
        .any(|(a, b)| a[3] == 0 && (1..255).contains(&b[3])));

    let solid = pixels(
        &render(&["--background", "#008aFf", "--exposure", "-2"]),
        Rgb,
    );
    assert_eq!(&solid[..3], &[0, 138, 255]);
    assert_eq!(render(&[]), render(&["--background", "studio"]));
}

#[test]
fn quick_previews_and_individual_inspection_frames_allow_transparency() {
    let tmp = fixture();
    let dir = tmp.path();
    run(
        dir,
        &["preview", "box.json", "--transparent", "-o", "cutout.png"],
        true,
    );
    run(
        dir,
        &[
            "preview",
            "box.json",
            "-o",
            "flat.png",
            "--background",
            "#abcdef",
        ],
        true,
    );
    assert_eq!(
        &pixels(&fs::read(dir.join("flat.png")).unwrap(), Rgb)[..3],
        &[171, 205, 239]
    );

    run(
        dir,
        &["render", "box.glb", "-o", "views", "--transparent"],
        true,
    );
    for name in ["cutout", "views/hero", "views/front", "views/side"] {
        let image = pixels(&fs::read(dir.join(format!("{name}.png"))).unwrap(), Rgba);
        assert_eq!(image[3], 0, "{name}");
        assert!(image.chunks_exact(4).any(|p| p[3] == 255), "{name}");
    }
    pixels(&fs::read(dir.join("views/board.png")).unwrap(), Rgb);
}

#[test]
fn invalid_backgrounds_leave_files_untouched() {
    let tmp = fixture();
    let output = tmp.path().join("existing.png");
    fs::write(&output, b"existing").unwrap();
    for (verb, input) in [("render", "box.glb"), ("preview", "box.json")] {
        for flags in [
            &["--transparent", "--transparent"][..],
            &["--transparent", "--background", "#ffffff"],
            &["--background", "#fff"],
            &["--background", "#ffffgg"],
            &["--keep-shadow"],
        ] {
            let mut args = vec![verb, input, "-o", "existing.png"];
            args.extend_from_slice(flags);
            run(tmp.path(), &args, false);
            assert_eq!(fs::read(&output).unwrap(), b"existing");
        }
    }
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

#[test]
fn studio_resolves_translucent_layers_and_cutouts_even_at_one_sample() {
    let dir = tempfile::tempdir().unwrap();
    let render = |material: Value, count: usize| {
        let parts: Vec<_> = (0..count)
            .map(|i| {
                json!({
                    "name":format!("pane{i}"), "material":material,
                    "shape":{"type":"box","center":[0,0,i as f32 * 0.2],"size":[1,1,0.1]}
                })
            })
            .collect();
        let scene = json!({"version":1,"name":"panes","parts":parts});
        fs::write(dir.path().join("panes.json"), scene.to_string()).unwrap();
        run(
            dir.path(),
            &[
                "preview",
                "panes.json",
                "-o",
                "test.png",
                "--studio",
                "--samples",
                "1",
                "--size",
                "64",
                "--view",
                "front",
                "--transparent",
            ],
            true,
        );
        let image = pixels(&fs::read(dir.path().join("test.png")).unwrap(), Rgba);
        image[4 * (32 * 64 + 30) + 3]
    };
    let blend = json!({"alpha_mode":"blend","opacity":0.5});
    assert_eq!(render(blend.clone(), 1), 128);
    assert_eq!(render(blend, 2), 191);
    assert_eq!(
        render(
            json!({"alpha_mode":"mask","opacity":0.25,"alpha_cutoff":0.5}),
            1
        ),
        0
    );
    assert_eq!(
        render(
            json!({"alpha_mode":"mask","opacity":0.75,"alpha_cutoff":0.5}),
            1
        ),
        255
    );
}
