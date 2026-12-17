//! Exercise PNGs from the public commands and both agent transports.
#[path = "background/agents.rs"]
mod agents;
#[path = "background/studio.rs"]
mod studio;

use png::ColorType::{Rgb, Rgba};
use serde_json::json;
use std::{fs, path::Path, process::Command};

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
