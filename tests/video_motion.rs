//! A red slider moves left toward a fixed blue stop. Identical views on
//! either side of a cut make an accidental clock reset visible.
use serde_json::json;
use std::{fs, path::Path, process::Command};

const NATIVE: &str = "scene.json --motion move.json";
const BOARD: &str = "--storyboard cuts.json";

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let scene = json!({"version":1,"name":"Travel","parts":[
        {"name":"stop","color":"#0044FF","shape":{"type":"box","center":[-0.45,0,0],"size":[0.18,0.18,0.1]}},
        {"name":"slide","color":"#FA1605","shape":{"type":"box","center":[0.45,0,0],"size":[0.18,0.18,0.1]}}
    ]});
    let mut motion = json!({"name":"Feed","duration":1,"fps":2,
        "joints":[{"id":"feed","parts":["slide"],"kind":"slider",
                   "axis":[-1,0,0],"keys":[[0,0],[1,0.6]]}],
        "checks":[{"kind":"travel","joint":"feed","min":0.5}]
    });
    let shot = |n| json!({"frames":n,"from":[0,0,1],"to":[0,0,1],"background":"#181818"});
    let board = json!({"fps":4,"size":[160,90],"shots":[shot(2),shot(5)]});
    fs::write(dir.join("scene.json"), scene.to_string()).unwrap();
    fs::write(dir.join("cuts.json"), board.to_string()).unwrap();
    fs::write(dir.join("move.json"), motion.to_string()).unwrap();
    motion["checks"][0]["min"] = json!(0.7);
    fs::write(dir.join("fail.json"), motion.to_string()).unwrap();
    tmp
}

fn run(dir: &Path, args: &str, success: bool) {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{args}: {out:?}");
    if !success {
        assert!(!String::from_utf8_lossy(&out.stderr).contains("panicked"));
    }
}

fn check_position(rgb: &[u8], stride: usize, expected: usize) {
    let (mut sum, mut count) = (0_usize, 0_usize);
    for (i, p) in rgb.chunks_exact(stride).enumerate() {
        if p[0].saturating_sub(p[1].max(p[2])) > 50 {
            sum += i % 160;
            count += 1;
        }
    }
    assert!(count > 80, "missing slider");
    let x = sum / count;
    assert!(
        x.abs_diff(expected) <= 4,
        "slider at {x}, expected {expected}"
    );
}

fn check_png(path: &Path, x: usize) {
    let bytes = fs::read(path).unwrap();
    let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!((info.width, info.height), (160, 90));
    check_position(&data, info.color_type.samples(), x);
}

fn frame(dir: &Path, source: &str, index: usize, x: usize) {
    let name = format!("proof-{index}.png");
    let args = format!("video {source} {BOARD} --frame {index} -o {name}");
    run(dir, &args, true);
    check_png(&dir.join(name), x);
}

#[test]
fn native_motion_interpolates_across_cuts_and_holds_without_reframing() {
    let tmp = fixture();
    // 4 fps video samples a 2 fps clip. The first pose spans 1.08 m,
    // so 0.6 m travel should cover about 82 of the 160 pixels.
    for (i, x) in [141, 121, 100, 80, 59, 59, 59].into_iter().enumerate() {
        frame(tmp.path(), NATIVE, i, x);
    }
}

#[test]
fn named_focus_follows_the_moving_part() {
    let tmp = fixture();
    let source = format!("{NATIVE} --focus slide");
    for i in [0, 2, 6] {
        frame(tmp.path(), &source, i, 80);
    }
}

#[test]
fn animated_glbs_require_opt_in_for_both_export_profiles() {
    for profile in ["", "--standard"] {
        let tmp = fixture();
        let dir = tmp.path();
        let args = format!("animate scene.json move.json {profile} -o clip");
        run(dir, &args, true);
        frame(dir, "clip/model.glb", 5, 141);
        frame(dir, "clip/model.glb --play", 1, 121);
        frame(dir, "clip/model.glb --play", 6, 59);
    }
}

#[test]
fn commercial_keyframes_and_references_use_the_correct_pose() {
    let tmp = fixture();
    let dir = tmp.path();
    let source = format!("{NATIVE} --realism commercial");
    run(
        dir,
        &format!("video {source} {BOARD} --keyframes keys"),
        true,
    );
    for (i, x) in [(0, 141), (1, 121), (2, 100), (6, 59)] {
        check_png(&dir.join(format!("keys/frame-{i:05}.png")), x);
    }
    let graded = format!("{source} --reference 6=keys/frame-00006.png");
    frame(dir, &graded, 6, 59);
}

#[test]
fn invalid_playback_and_failed_checks_publish_nothing() {
    let tmp = fixture();
    let dir = tmp.path();
    run(dir, "build scene.json -o static.glb", true);
    let before = fs::read_dir(dir).unwrap().count();
    for source in [
        "static.glb --play",
        "scene.json --motion move.json --play",
        "scene.json --motion fail.json",
    ] {
        let args = format!("video {source} {BOARD} --frame 0 -o invalid.png");
        run(dir, &args, false);
    }
    run(
        dir,
        "video scene.json --motion fail.json --plan -o bad.json",
        false,
    );
    assert_eq!(fs::read_dir(dir).unwrap().count(), before);
}

#[test]
#[ignore = "requires FFmpeg with libx264"]
fn movie_contains_the_same_motion_as_png_proofs() {
    let tmp = fixture();
    let dir = tmp.path();
    run(dir, &format!("video {NATIVE} {BOARD} -o slide.mp4"), true);
    let decoded = Command::new("ffmpeg")
        .current_dir(dir)
        .args([
            "-v",
            "error",
            "-i",
            "slide.mp4",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(decoded.status.success(), "{:?}", decoded.stderr);
    let size = 160 * 90 * 3;
    assert_eq!(decoded.stdout.len(), 7 * size);
    for (i, x) in [(0, 141), (2, 100), (6, 59)] {
        check_position(&decoded.stdout[i * size..(i + 1) * size], 3, x);
    }
}

#[test]
fn motion_can_drive_a_static_standard_glb() {
    let tmp = fixture();
    let dir = tmp.path();
    run(dir, "build scene.json --standard -o plain.glb", true);
    frame(dir, "plain.glb --motion move.json", 3, 80);
    frame(dir, "plain.glb", 4, 141);
}

#[test]
fn replayed_glb_matches_native_render_passes() {
    let tmp = fixture();
    let dir = tmp.path();
    run(dir, "animate scene.json move.json -o clip", true);
    for (name, source) in [("replay", "clip/model.glb --play"), ("native", NATIVE)] {
        let args = format!("video {source} {BOARD} --frame 3 --passes {name} --mask slide");
        run(dir, &args, true);
    }
    for layer in ["beauty", "depth", "normal", "parts", "mask"] {
        let read = |name| fs::read(dir.join(format!("{name}/000003/{layer}.png"))).unwrap();
        assert!(read("replay") == read("native"), "{layer}");
    }
}
