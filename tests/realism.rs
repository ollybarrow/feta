#[path = "realism/pixels.rs"]
mod image;
use image::pixels;
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const VIDEO: &str = "video panel.json --size 128x72 --seconds 1 --fps 5";

fn scene() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let model = json!({"version":1,"name":"Panel","parts":[
        {"name":"body","color":"#34608B","shape":{"type":"box","size":[0.16,0.09,0.02]}},
        {"name":"badge","color":"#F43916","shape":{"type":"box","center":[0,0,0.012],"size":[0.045,0.035,0.004]}},
        {"name":"stripe","color":"#E8D990","shape":{"type":"box","center":[0.055,0,0.012],"size":[0.013,0.08,0.004]}}
    ]});
    fs::write(dir.path().join("panel.json"), model.to_string()).unwrap();
    dir
}

fn run(dir: &Path, args: &str, success: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .env_remove("GEMINI_API_KEY")
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{args}: {out:?}");
    serde_json::from_slice(if success { &out.stdout } else { &out.stderr }).unwrap()
}

#[test]
fn protected_badge_keeps_its_original_shading() {
    let tmp = scene();
    let dir = tmp.path();
    let frame = format!("{VIDEO} --preset orbit --frame 0");
    run(dir, &format!("{frame} -o plain.png"), true);
    let args = format!(
        "{frame} --realism commercial --style luxury --finish body=satin \
        --finish stripe=rubber --protect badge --preserve-geometry -o styled.png"
    );
    let result = run(dir, &args, true);
    let look = &result["realism"];
    assert_eq!(look["mode"], "commercial");
    assert_eq!(look["luxury"], true);
    assert_eq!(look["provider"], "local");
    assert_eq!(look["geometryLocked"], true);
    assert_eq!(look["finishes"]["body"], "satin");
    assert_eq!(look["protected"], json!(["badge"]));
    let plain = pixels(dir, "plain.png");
    let styled = pixels(dir, "styled.png");
    let center = 36 * 128 + 64;
    assert!(plain[center][0] > plain[center][2]);
    assert_eq!(plain[center], styled[center]);
    assert_ne!(plain[center - 30], styled[center - 30]);
    run(dir, &args, false);
    assert_eq!(pixels(dir, "styled.png"), styled);
}

#[test]
fn still_uses_the_same_renderer() {
    let tmp = scene();
    let dir = tmp.path();
    run(dir, "build panel.json -o panel.glb", true);
    let result = run(
        dir,
        "render panel.glb --realism cinematic --size 128x72 -o still.png",
        true,
    );
    assert_eq!(result["realism"]["mode"], "cinematic");
    let image = pixels(dir, "still.png");
    assert_ne!(image[0], image[36 * 128 + 64]);
}

#[test]
fn bad_finishes_targets_and_conflicts_leave_no_file() {
    let tmp = scene();
    for options in [
        "--finish missing=satin",
        "--finish body=absent",
        "--protect missing",
        "--finish body=satin --finish body=rubber",
        "--finish body=satin --protect body",
    ] {
        let args = format!("{VIDEO} {options} --frame 0 -o invalid.png");
        run(tmp.path(), &args, false);
        assert!(!tmp.path().join("invalid.png").exists());
    }
}

#[test]
fn one_frame_shots_export_once_and_keys_round_trip_as_local_references() {
    let tmp = scene();
    let dir = tmp.path();
    let args = format!("{VIDEO} --realism commercial --keyframes keys");
    assert_eq!(run(dir, &args, true)["count"], 4);
    let path = dir.join("keys/manifest.json");
    let manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (i, (shot, frame)) in [(0, 0), (1, 1), (2, 2), (2, 4)].into_iter().enumerate() {
        let entry = &manifest["frames"][i];
        assert_eq!(entry["shot"], shot);
        assert_eq!(entry["frame"], frame);
        assert_eq!(entry["file"], format!("frame-{frame:05}.png"));
        pixels(&dir.join("keys"), entry["file"].as_str().unwrap());
    }
    let refs = "--reference 0=keys/frame-00000.png --reference 2=keys/frame-00002.png";
    let report = run(
        dir,
        &format!("{VIDEO} {refs} --frame 1 -o graded.png"),
        true,
    );
    let references = &report["realism"]["references"];
    assert_eq!(references[0]["frame"], 0);
    assert_eq!(references[1]["frame"], 2);
    assert_eq!(references[1]["match"]["meanAbsoluteErrorBefore"], 0.);
    assert!(references[1]["match"]["alignment"].as_f64().unwrap() > 0.5);
    assert_eq!(
        pixels(dir, "graded.png"),
        pixels(&dir.join("keys"), "frame-00001.png")
    );
    let duplicate = "--reference keys/frame-00000.png --reference 0=keys/frame-00000.png";
    run(
        dir,
        &format!("{VIDEO} {duplicate} --frame 0 -o duplicate.png"),
        false,
    );
    assert!(!dir.join("duplicate.png").exists());
    fs::write(&path, b"keep").unwrap();
    run(dir, &args, false);
    assert_eq!(fs::read(path).unwrap(), b"keep");
}

#[test]
fn a_static_shot_holds_a_single_grade_until_the_end() {
    let tmp = scene();
    let dir = tmp.path();
    let plan = json!({"size":[128,72],"fps":24,"shots":[{
        "frames":3000, "from":[5,10,1],"to":[5,10,1]
    }]});
    fs::write(dir.join("hold.json"), plan.to_string()).unwrap();
    let args = "video panel.json --storyboard hold.json --realism commercial";
    run(dir, &format!("{args} --frame 0 -o start.png"), true);
    run(
        dir,
        &format!("{args} --reference start.png --frame 2999 -o end.png"),
        true,
    );
    assert_eq!(pixels(dir, "start.png"), pixels(dir, "end.png"));
}

#[test]
fn enhancement_requires_a_key_and_cannot_run_while_planning() {
    let tmp = scene();
    let dir = tmp.path();
    let args = format!("{VIDEO} --enhance nano-banana-3");
    let error = run(dir, &format!("{args} --frame 0 -o online.png"), false);
    assert!(error["error"]["message"]
        .as_str()
        .unwrap()
        .contains("GEMINI_API_KEY"));
    let plan = run(dir, &format!("{args} --plan -o plan.json"), false);
    assert!(plan["error"]["message"].as_str().unwrap().contains("plan"));
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
#[ignore = "requires FFmpeg with libx264"]
fn audit_checks_only_frames_in_the_same_shot() {
    let tmp = scene();
    let args = format!("{VIDEO} --realism cinematic -o short.mp4");
    let result = run(tmp.path(), &args, true);
    let audit = &result["realism"]["audit"];
    assert_eq!(audit["frames"], 5);
    assert_eq!(audit["comparisons"], 2);
    assert_eq!(audit["triplets"], 1);
    assert!(audit["warnings"].is_array());
}

#[test]
fn online_movie_checks_encoder_before_any_request() {
    let tmp = scene();
    let output = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(tmp.path())
        .env("PATH", tmp.path())
        .env("FETA_UPDATE_CHECK", "0")
        .env_remove("GEMINI_API_KEY")
        .args(format!("{VIDEO} --enhance nano-banana-3 -o film.mp4").split_whitespace())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("FFmpeg"));
}
