//! A slider crosses behind a cover exactly at a camera cut.
use png::{BitDepth, ColorType};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const MOTION: &str = "--motion slide.json --realism commercial";

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let scene = json!({"version":1,"name":"Control","parts":[
        {"name":"rail","shape":{"type":"box","center":[0,-0.2,-0.15],"size":[1,0.08,0.1]}},
        {"name":"cover","shape":{"type":"box","center":[0,0,0.15],"size":[0.22,0.22,0.1]}},
        {"name":"slider","color":"#FA1605","shape":{"type":"box","center":[0.4,0,0],"size":[0.14,0.14,0.1]}}
    ]});
    let motion = json!({"name":"Glide","duration":1,"fps":2,
        "joints":[{"id":"feed","parts":["slider"],"kind":"slider",
            "axis":[-1,0,0],"keys":[[0,0],[1,0.8]]}]
    });
    let shot = |n| json!({"frames":n,"from":[0,0,1],"to":[0,0,1]});
    let board = json!({"fps":4,"size":[160,90],"shots":[shot(2),shot(3)]});
    for (name, data) in [("rig", scene), ("slide", motion), ("cuts", board)] {
        fs::write(tmp.path().join(format!("{name}.json")), data.to_string()).unwrap();
    }
    tmp
}

fn run(dir: &Path, args: &str, ok: bool) {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .args(["video", "rig.json", "--storyboard", "cuts.json"])
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args}: {out:?}");
    if !ok {
        assert!(!String::from_utf8_lossy(&out.stderr).contains("panicked"));
    }
}

fn png(path: &Path, layer: &str, color: ColorType, depth: BitDepth) -> Vec<u8> {
    let bytes = fs::read(path.join(format!("{layer}.png"))).unwrap();
    let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!((info.width, info.height), (160, 90));
    assert_eq!((info.color_type, info.bit_depth), (color, depth));
    data
}

#[test]
fn moving_mask_tracks_visible_ids_and_beauty_across_cuts() {
    let tmp = fixture();
    let dir = tmp.path();
    run(
        dir,
        &format!("{MOTION} --passes export --range 1:4 --mask slider --depth-range 0.5"),
        true,
    );
    let root = dir.join("export");
    assert!(root.join("index.html").is_file());
    assert!(!root.join("000000").exists() && !root.join("000004").exists());
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["fps"], 4);
    assert_eq!(manifest["size"], json!([160, 90]));
    let frames = manifest["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 3);
    let mut palette = Vec::new();
    for (offset, f) in frames.iter().enumerate() {
        let i = offset + 1;
        assert_eq!(f["frame"], i);
        assert_eq!(f["dir"], format!("{i:06}"));
        assert_eq!(f["depthRange"], 0.5);
        assert_eq!(f["motionTimeSeconds"], i as f64 / 4.);
        assert_eq!(f["mask"], json!(["slider"]));
        let path = root.join(format!("{i:06}"));
        let part = f["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "slider")
            .unwrap();
        palette.push((part["id"].clone(), part["color"].clone()));
        let hex = part["color"].as_str().unwrap().strip_prefix('#').unwrap();
        let rgb = u32::from_str_radix(hex, 16).unwrap().to_be_bytes();
        let ids = png(&path, "parts", ColorType::Rgb, BitDepth::Eight);
        let mask = png(&path, "mask", ColorType::Grayscale, BitDepth::Eight);
        let depth = png(&path, "depth", ColorType::Grayscale, BitDepth::Sixteen);
        png(&path, "normal", ColorType::Rgb, BitDepth::Eight);
        let (mut visible, mut xs) = (0, Vec::new());
        for (j, pixel) in ids.chunks_exact(3).enumerate() {
            let hit = pixel != [0, 0, 0];
            assert_eq!(hit, depth[j * 2..j * 2 + 2] != [0, 0]);
            visible += usize::from(hit);
            if pixel == &rgb[1..] {
                assert_eq!(mask[j], 255);
                xs.push(j % 160);
            } else {
                assert_eq!(mask[j], 0);
            }
        }
        assert_eq!(f["foregroundPixels"], visible);
        assert_eq!(f["maskPixels"], xs.len());
        assert_eq!(part["pixels"], xs.len());
        if i == 2 {
            assert!(xs.is_empty());
        } else {
            assert!(!xs.is_empty());
            assert!(xs.iter().all(|&x| if i == 1 { x > 80 } else { x < 80 }));
        }
    }
    assert!(palette.windows(2).all(|pair| pair[0] == pair[1]));
    run(dir, &format!("{MOTION} --frame 3 -o proof.png"), true);
    assert_eq!(
        fs::read(root.join("000003/beauty.png")).unwrap(),
        fs::read(dir.join("proof.png")).unwrap()
    );
}

#[test]
fn single_frame_defaults_to_foreground_and_failures_leave_no_output() {
    let tmp = fixture();
    let dir = tmp.path();
    run(dir, "--passes one --frame 2", true);
    let path = dir.join("one/manifest.json");
    let original = fs::read(&path).unwrap();
    let manifest: Value = serde_json::from_slice(&original).unwrap();
    assert_eq!(manifest["frames"].as_array().unwrap().len(), 1);
    let f = &manifest["frames"][0];
    assert_eq!(f["frame"], 2);
    assert_eq!(f["foregroundPixels"], f["maskPixels"]);
    assert!(f["maskPixels"].as_u64().unwrap() > 0);
    let files = fs::read_dir(dir).unwrap().count();
    run(dir, "--passes one --frame 0", false);
    assert_eq!(fs::read(path).unwrap(), original);
    assert!(!dir.join("one/000000").exists());
    for opts in [
        "--mask missing",
        "--range 2:2",
        "--range 4:6",
        "--range 4:3",
        "--range 0:1 --frame 0",
        "--depth-range NaN",
        "--depth-range 0",
        "--plan",
        "--frame 5",
        "--frame 0 -o still.png",
    ] {
        run(dir, &format!("--passes bad {opts}"), false);
        assert_eq!(fs::read_dir(dir).unwrap().count(), files, "{opts}");
    }
}

#[test]
fn whole_board_combines_masks_and_keeps_part_names_as_data() {
    let tmp = fixture();
    let dir = tmp.path();
    let scene = dir.join("rig.json");
    let name = "rail</script><b>example</b>";
    let source = fs::read_to_string(&scene).unwrap();
    fs::write(&scene, source.replace("rail", name)).unwrap();
    run(dir, "--passes all --mask slider --mask cover", true);
    let data = fs::read(dir.join("all/manifest.json")).unwrap();
    let manifest: Value = serde_json::from_slice(&data).unwrap();
    let frames = manifest["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 5);
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame["frame"], index);
        let parts = frame["parts"].as_array().unwrap();
        let rail = parts.iter().find(|p| p["name"] == name).unwrap();
        let rest = rail["pixels"].as_u64().unwrap();
        let selected = frame["maskPixels"].as_u64().unwrap();
        assert!(rest > 0 && selected > 0);
        assert_eq!(frame["foregroundPixels"], rest + selected);
    }
    let viewer = fs::read_to_string(dir.join("all/index.html")).unwrap();
    assert!(!viewer.contains(name));
}
