use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let model = json!({"version":1, "name":"Stand", "parts":[
        {"name":"base","color":"#274770","shape":{"type":"box","size":[2,0.2,1]}},
        {"name":"post","color":"#e44318","shape":{"type":"box","center":[0.7,0.6,0.1],"size":[0.3,1,0.2]}}
    ]});
    fs::write(tmp.path().join("stand.json"), model.to_string()).unwrap();
    tmp
}

fn run(dir: &Path, args: &str, ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

#[test]
fn showcase_plan_round_trips_and_checks_even_the_last_shot() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut plan = run(
        dir,
        "video stand.json --plan --4k --seconds 4 --fps 12 -o cuts.json",
        true,
    );
    assert_eq!(plan["size"], json!([3840, 2160]));
    let saved = fs::read(dir.join("cuts.json")).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&saved).unwrap(), plan);
    assert_eq!(plan["fps"], 12);
    let shots = plan["shots"].as_array().unwrap();
    assert_eq!(shots.len(), 3);
    let total: u64 = shots.iter().map(|s| s["frames"].as_u64().unwrap()).sum();
    assert_eq!(total, 48);
    let path = dir.join("film.json");
    fs::write(&path, plan.to_string()).unwrap();
    let replay = "video stand.json --storyboard film.json --plan";
    assert_eq!(run(dir, replay, true), plan);
    plan["shots"][2]["frames"] = json!(0);
    fs::write(&path, plan.to_string()).unwrap();
    run(dir, replay, false);
}

#[test]
fn portrait_frames_use_the_editable_orbit_on_a_packed_glb() {
    let tmp = fixture();
    let dir = tmp.path();
    run(dir, "build stand.json -o stand.glb", true);
    let plan = run(
        dir,
        "video stand.json --preset orbit --plan --seconds 1 --fps 8",
        true,
    );
    assert_eq!(plan["shots"].as_array().unwrap().len(), 1);
    fs::write(dir.join("film.json"), plan.to_string()).unwrap();
    let frame = |index: &str, path: &str, ok| {
        let args = format!(
            "video stand.glb --storyboard film.json --size 90x160 --frame {index} -o {path}"
        );
        run(dir, &args, ok);
    };
    frame("0", "start.png", true);
    frame("2", "quarter.png", true);
    let pixels = |file: &str| {
        let bytes = fs::read(dir.join(file)).unwrap();
        let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (90, 160));
        let mut data = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut data).unwrap();
        data
    };
    let start = pixels("start.png");
    assert_ne!(start, pixels("quarter.png"));
    frame("2", "start.png", false);
    assert_eq!(start, pixels("start.png"));
    frame("8", "past.png", false);
    assert!(!dir.join("past.png").exists());
}

#[test]
fn cut_switches_the_focal_part_and_anchor_on_the_first_frame_of_the_shot() {
    let tmp = fixture();
    let dir = tmp.path();
    let film = json!({"size":[160,90],"fps":6,"shots":[
        {"frames":3,"from":[0,0,1],"to":[0,0,1],"focus":"base"},
        {"frames":3,"from":[0,0,1],"to":[0,0,1],"focus":"post",
         "anchor":[0.75,0.5],"background":"#17304B"}
    ]});
    fs::write(dir.join("cuts.json"), film.to_string()).unwrap();
    for index in [2, 3] {
        let args =
            format!("video stand.json --storyboard cuts.json --frame {index} -o {index}.png");
        run(dir, &args, true);
        let bytes = fs::read(dir.join(format!("{index}.png"))).unwrap();
        let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size()];
        let channels = reader.next_frame(&mut data).unwrap().color_type.samples();
        let pixel = |x: usize| &data[(45 * 160 + x) * channels..][..3];
        if index == 2 {
            assert!(pixel(80)[2] > pixel(80)[0]);
        } else {
            assert_eq!(pixel(80), &[23, 48, 75]);
            assert!(pixel(120)[0] > pixel(120)[2]);
        }
    }
}

#[test]
fn plans_validate_named_parts_and_encoder_dimensions_without_ffmpeg() {
    let tmp = fixture();
    for (flag, value, ok) in [
        ("--focus", "post", true),
        ("--focus", "absent", false),
        ("--size", "161x90", false),
    ] {
        run(
            tmp.path(),
            &format!("video stand.json --plan {flag} {value}"),
            ok,
        );
    }
}

#[test]
fn missing_encoder_leaves_no_movie_or_partial_files() {
    let tmp = fixture();
    let dir = tmp.path();
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("PATH", dir)
        .env("FETA_UPDATE_CHECK", "0")
        .args(["video", "stand.json", "-o", "attempt.mp4"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("FFmpeg"));
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    assert!(dir.join("stand.json").is_file());
}

#[test]
#[ignore = "requires FFmpeg with libx264 and ffprobe"]
fn mp4_decodes_to_the_planned_frames_and_cannot_overwrite_a_movie() {
    let tmp = fixture();
    let dir = tmp.path();
    let args = "video stand.json --preset orbit --size 160x90 --seconds 1 --fps 6 -o clip.mp4";
    assert_eq!(run(dir, args, true)["frames"], 6);
    let output = Command::new("ffprobe")
        .current_dir(dir)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=codec_name,width,height,nb_read_frames,avg_frame_rate,pix_fmt",
            "-of",
            "json",
            "clip.mp4",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let info: Value = serde_json::from_slice(&output.stdout).unwrap();
    let stream = &info["streams"][0];
    assert_eq!(stream["codec_name"], "h264");
    assert_eq!(stream["pix_fmt"], "yuv420p");
    assert_eq!(stream["width"], 160);
    assert_eq!(stream["height"], 90);
    assert_eq!(stream["nb_read_frames"], "6");
    assert_eq!(stream["avg_frame_rate"], "6/1");
    let path = dir.join("clip.mp4");
    fs::write(&path, b"keep").unwrap();
    run(dir, args, false);
    assert_eq!(fs::read(path).unwrap(), b"keep");
}
