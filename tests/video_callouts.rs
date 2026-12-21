//! A moving slider disappears under a cover at a cut, then comes back into view.
#[path = "video_callouts/outputs.rs"]
mod outputs;
use png::{BitDepth, ColorType};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const LABELED: &str = "--motion slide.json --callouts labels.json";

fn cue() -> Value {
    json!({"part":"slider","text":"Slider","detail":"Linear","slot":"topLeft","start":1,"end":5})
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let scene = json!({"version":1,"name":"Switch","parts":[
        {"name":"rail","shape":{"type":"box","center":[0,-0.2,-0.15],"size":[1,0.08,0.1]}},
        {"name":"cover","shape":{"type":"box","center":[0,0,0.15],"size":[0.22,0.22,0.1]}},
        {"name":"slider","shape":{"type":"box","center":[0.4,0,0],"size":[0.14,0.14,0.1]}}
    ]});
    let motion = json!({"name":"Glide","duration":1,"fps":2,"joints":[
        {"id":"feed","kind":"slider","axis":[-1,0,0],"parts":["slider"],"keys":[[0,0],[1,0.8]]}
    ]});
    let shot = |n| json!({"frames":n,"from":[0,0,1],"to":[0,0,1]});
    let cuts = json!({"fps":6,"size":[480,270],"shots":[shot(3),shot(4)]});
    let labels = json!({"cues":[cue()],"accent":"#E05423"});
    for (name, data) in [
        ("scene", scene),
        ("slide", motion),
        ("cuts", cuts),
        ("labels", labels),
    ] {
        fs::write(tmp.path().join(format!("{name}.json")), data.to_string()).unwrap();
    }
    tmp
}

fn run(dir: &Path, args: &str, ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .args(["video", "scene.json", "--storyboard", "cuts.json"])
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args}: {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn png(path: &Path, layer: &str, color: ColorType) -> Vec<u8> {
    let bytes = fs::read(path.join(format!("{layer}.png"))).unwrap();
    let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!((info.width, info.height), (480, 270));
    assert_eq!((info.color_type, info.bit_depth), (color, BitDepth::Eight));
    data
}

fn check_layers(path: &Path, visible: bool) {
    let overlay = png(path, "overlay", ColorType::Rgba);
    let clean = png(path, "clean", ColorType::Rgb);
    let beauty = png(path, "beauty", ColorType::Rgb);
    let mut painted = 0;
    for ((pixel, original), composite) in overlay
        .chunks_exact(4)
        .zip(clean.chunks_exact(3))
        .zip(beauty.chunks_exact(3))
    {
        if pixel[3] == 0 {
            assert_eq!(original, composite);
        } else {
            painted += 1;
            if pixel[3] == 255 {
                assert_eq!(&pixel[..3], composite);
            }
        }
    }
    assert_eq!(painted > 0, visible);
    assert!(painted < 480 * 270);
    assert_eq!(clean != beauty, visible);
}

#[test]
fn leader_tracks_visible_pixels_across_a_cut_then_expires() {
    let tmp = fixture();
    let dir = tmp.path();
    run(dir, &format!("{LABELED} --passes shots --range 1:6"), true);
    let root = dir.join("shots");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    assert!(manifest["layers"]["overlay"].is_string());
    assert!(manifest["layers"]["clean"].is_string());
    assert_eq!(manifest["callouts"]["cues"], json!([cue()]));
    let frames = manifest["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 5);
    let mut xs = Vec::new();
    for (index, frame) in (1..6).zip(frames) {
        assert_eq!(frame["frame"], index);
        let path = root.join(format!("{index:06}"));
        check_layers(&path, index != 3 && index != 5);
        let cues = frame["callouts"].as_array().unwrap();
        if index == 5 {
            assert!(cues.is_empty());
            continue;
        }
        assert_eq!(cues.len(), 1);
        let label = &cues[0];
        assert_eq!(label["part"], "slider");
        let part = frame["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "slider")
            .unwrap();
        assert_eq!(label["pixels"], part["pixels"]);
        if index == 3 {
            assert_eq!(label["status"], "hidden");
            assert_eq!(label["pixels"], 0);
            assert!(label["target"].is_null());
            continue;
        }
        assert_eq!(label["status"], "visible");
        let [x, y]: [usize; 2] = serde_json::from_value(label["target"].clone()).unwrap();
        assert!(x < 480 && y < 270);
        let ids = png(&path, "parts", ColorType::Rgb);
        let at = 3 * (y * 480 + x);
        let [r, g, b]: [u8; 3] = ids[at..at + 3].try_into().unwrap();
        assert_eq!(part["color"], format!("#{r:02X}{g:02X}{b:02X}"));
        xs.push(x);
    }
    assert!(xs[0] > xs[1] && xs[1] > 240 && xs[2] < 240);
    let before = run(dir, &format!("{LABELED} --frame 0 -o before.png"), true);
    assert_eq!(before["callouts"], json!([]));
    let proof = run(dir, &format!("{LABELED} --frame 2 -o proof.png"), true);
    assert_eq!(proof["callouts"], frames[1]["callouts"]);
    run(dir, "--motion slide.json --frame 2 -o plain.png", true);
    for (layer, file) in [("beauty", "proof"), ("clean", "plain")] {
        assert!(
            fs::read(root.join(format!("000002/{layer}.png"))).unwrap()
                == fs::read(dir.join(format!("{file}.png"))).unwrap()
        );
    }
}

#[test]
fn invalid_plans_leave_no_proof_or_partial_bundle() {
    let tmp = fixture();
    let dir = tmp.path();
    let count = || fs::read_dir(dir).unwrap().count();
    let files = count();
    for args in [
        "--plan -o plan.json",
        "--keyframes keys",
        "--callouts labels.json --passes shots",
    ] {
        run(dir, &format!("--callouts labels.json {args}"), false);
        assert_eq!(count(), files);
    }
    let change = |key: &str, value: Value| {
        let mut label = cue();
        label[key] = value;
        json!([label])
    };
    let mut other = cue();
    other["part"] = json!("rail");
    other["start"] = json!(4);
    for plan in [
        change("part", json!("missing")),
        change("end", json!(1)),
        change("end", json!(8)),
        change("slot", json!("top")),
        change("text", json!("W".repeat(65))),
        change("detail", json!("W".repeat(64))),
        json!([cue(), other]),
    ] {
        fs::write(dir.join("labels.json"), json!({"cues":plan}).to_string()).unwrap();
        run(
            dir,
            "--callouts labels.json --passes shots --frame 0",
            false,
        );
        assert_eq!(count(), files);
    }
    run(dir, "--callouts labels.json --frame 4 -o proof.png", false);
    let duplicate = format!(r#"{{"cues":[],"cues":[{}]}}"#, cue());
    fs::write(dir.join("labels.json"), duplicate).unwrap();
    run(dir, "--callouts labels.json --frame 2 -o proof.png", false);
    assert_eq!(count(), files);
}
