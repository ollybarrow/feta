use super::{cue, fixture, run, LABELED};
use serde_json::{json, Value};
use std::{fs, process::Command};

#[test]
fn render_accepts_one_frame_cues_and_protects_the_result() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut cue = cue();
    cue["start"] = json!(0);
    cue["end"] = json!(1);
    fs::write(dir.join("one.json"), json!({"cues":[cue]}).to_string()).unwrap();
    let render = || {
        Command::new(env!("CARGO_BIN_EXE_feta"))
            .env("FETA_UPDATE_CHECK", "0")
            .current_dir(dir)
            .args([
                "render",
                "scene.json",
                "--size",
                "480x270",
                "--callouts",
                "one.json",
                "-o",
                "part.png",
            ])
            .output()
            .unwrap()
    };
    let first = render();
    assert!(first.status.success(), "{first:?}");
    let proof: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(proof["callouts"][0]["status"], "visible");
    let bytes = fs::read(dir.join("part.png")).unwrap();
    assert!(!render().status.success());
    assert!(bytes == fs::read(dir.join("part.png")).unwrap());
}

#[test]
#[ignore = "requires FFmpeg with libx264"]
fn encoded_labels_follow_the_same_visibility_as_the_proofs() {
    let tmp = fixture();
    let dir = tmp.path();
    let report = run(dir, &format!("{LABELED} -o labels.mp4"), true);
    assert_eq!(report["frames"], 7);
    let decoded = Command::new("ffmpeg")
        .current_dir(dir)
        .args([
            "-v",
            "error",
            "-i",
            "labels.mp4",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(decoded.status.success());
    let stride = 480 * 270 * 3;
    assert_eq!(decoded.stdout.len(), stride * 7);
    for (i, rgb) in decoded.stdout.chunks_exact(stride).enumerate() {
        // White card in the upper left, sampled away from its rounded border.
        let white = (20..46)
            .flat_map(|y| (20..66).map(move |x| (y * 480 + x) * 3))
            .filter(|&k| rgb[k..k + 3].iter().all(|&v| v > 200))
            .count();
        assert_eq!(
            white > 500,
            matches!(i, 1 | 2 | 4),
            "frame {i}: {white} white pixels"
        );
    }
}
