//! The offline director needs real, selectable geometry and the same camera and motion as video.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const STOP: &str = "Stop</script><b>sample</b>";
const PRESET: &str =
    "--preset orbit --fps 4 --seconds 2 --size 320x240 --focus Slide --background #124578";

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let scene = json!({"version":1,"name":"Travel","parts":[
        {"name":STOP,"color":"#0044FF","shape":{"type":"box","center":[-0.5,0,0],"size":[0.25,0.5,0.25]}},
        {"name":"Slide","color":"#FF4400","shape":{"type":"box","center":[0.5,0,0],"size":[0.25,0.5,0.25]}}
    ]});
    let motion = json!({"name":"Feed","duration":1,"fps":2,"joints":[
        {"id":"feed","kind":"slider","axis":[-1,0,0],"parts":["Slide"],"keys":[[0,0.125],[1,0.625]]}
    ]});
    let shot = |n| json!({"frames":n,"from":[0,0,1],"to":[15,0,1]});
    let cuts = json!({"fps":4,"size":[320,240],"shots":[shot(2),shot(5)]});
    let cues = json!({"cues":[{"part":"Slide","text":"Feed","slot":"topLeft","start":0,"end":4}]});
    for (name, data) in [
        ("scene", scene.clone()),
        ("snapshot", json!({"scene":scene})),
        ("move", motion),
        ("cuts", cuts),
        ("labels", cues),
    ] {
        fs::write(tmp.path().join(format!("{name}.json")), data.to_string()).unwrap();
    }
    tmp
}

fn run(dir: &Path, args: &str, ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args}: {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn project(dir: &Path, source: &str, file: &str, animated: bool) -> Value {
    let args = format!("video {source} --director {file}");
    let report = run(dir, &args, true);
    let html = fs::read_to_string(dir.join(file)).unwrap();
    assert_eq!(report["director"], file);
    assert_eq!(report["bytes"], html.len());
    assert_eq!(report["parts"], 2);
    assert_eq!(report["animated"], animated);
    assert_eq!(report["size"], json!([320, 240]));
    assert_eq!(report["fps"], 4);
    assert!(!html.contains(STOP));
    assert!(!html.contains("<script src="));
    let (_, data) = html
        .split_once(r#"<script id="project" type="application/json">"#)
        .unwrap();
    let (data, _) = data.split_once("</script>").unwrap();
    assert!(!data.contains('<'));
    let project: Value = serde_json::from_str(data).unwrap();
    assert_eq!(project["scene"]["parts"].as_array().unwrap().len(), 2);
    let board = &project["storyboard"];
    assert_eq!(*board, run(dir, &format!("video {source} --plan"), true));
    assert_eq!(board["size"], report["size"]);
    assert_eq!(board["fps"], report["fps"]);
    let shots = board["shots"].as_array().unwrap();
    let frames: u64 = shots.iter().map(|s| s["frames"].as_u64().unwrap()).sum();
    assert_eq!(report["shots"], shots.len());
    assert_eq!(report["frames"], frames);
    project
}

fn decode(value: &Value) -> Vec<u8> {
    STANDARD.decode(value.as_str().unwrap()).unwrap()
}

#[test]
fn snapshot_preserves_camera_and_indexed_part_geometry() {
    let tmp = fixture();
    let dir = tmp.path();
    let source = format!("snapshot.json {PRESET}");
    let page = project(dir, &source, "orbit.html", false);
    fs::write(dir.join("plan.json"), page["storyboard"].to_string()).unwrap();
    let proof = "video scene.json --storyboard plan.json --frame 7 -o proof.png";
    run(dir, proof, true);
    assert!(dir.join("proof.png").is_file());

    let scene = &page["scene"];
    assert_eq!(scene.get("motion"), Some(&Value::Null));
    assert_eq!(scene["center"], json!([0., 0., 0.]));
    assert_eq!(scene["half"], json!([0.625, 0.25, 0.125]));
    let vertices = decode(&scene["vertices"]);
    let indices = decode(&scene["indices"]);
    assert_eq!(indices.len(), 72 * 4);
    assert_eq!(vertices.len() % 32, 0);
    let mut names = Vec::new();
    for (i, part) in scene["parts"].as_array().unwrap().iter().enumerate() {
        let name = part["name"].as_str().unwrap();
        names.push(name);
        let (x, rgba): (f32, [u8; 4]) = if name == STOP {
            (-0.5, [0, 68, 255, 255])
        } else {
            (0.5, [255, 68, 0, 255])
        };
        assert_eq!(part["center"], json!([x, 0., 0.]));
        assert_eq!(part["half"], json!([0.125, 0.25, 0.125]));
        assert_eq!(part["start"], i * 36);
        assert_eq!(part["count"], 36);
        for index in indices.chunks_exact(4).skip(i * 36).take(36) {
            let offset = u32::from_le_bytes(index.try_into().unwrap()) as usize * 32;
            let v = &vertices[offset..offset + 32];
            let px = f32::from_le_bytes(v[..4].try_into().unwrap());
            assert_eq!((px - x).abs(), 0.125);
            let normal = v[12..24]
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes(b.try_into().unwrap()));
            assert_eq!(normal.map(|n| n * n).sum::<f32>(), 1.);
            assert_eq!(v[24..28], rgba);
        }
    }
    assert!(names.contains(&STOP) && names.contains(&"Slide"));
    let original = fs::read(dir.join("orbit.html")).unwrap();
    run(dir, "video scene.json --director orbit.html", false);
    assert!(original == fs::read(dir.join("orbit.html")).unwrap());
}

#[test]
fn motion_and_packed_replay_agree_on_first_pose_and_travel_across_a_cut() {
    let tmp = fixture();
    let dir = tmp.path();
    run(dir, "animate scene.json move.json -o clip", true);
    for (file, source) in [
        ("scene.html", "scene.json --motion move.json"),
        ("glb.html", "clip/model.glb --play"),
    ] {
        let args = format!("{source} --storyboard cuts.json --focus Slide");
        let page = project(dir, &args, file, true);
        let scene = &page["scene"];
        let motion = &scene["motion"];
        assert_eq!(motion["duration"].as_f64(), Some(1.));
        assert_eq!(motion["fps"], 4);
        assert_eq!(motion["frames"], 5);
        let tracks = motion["tracks"].as_array().unwrap();
        assert_eq!(tracks.len(), 2);
        let parts = scene["parts"].as_array().unwrap();
        let i = parts.iter().position(|p| p["name"] == "Slide").unwrap();
        assert!(tracks[1 - i].is_null());
        assert!((parts[i]["center"][0].as_f64().unwrap() - 0.375).abs() < 1e-4);
        let track = decode(&tracks[i]);
        assert_eq!(track.len(), 5 * 12 * 4);
        for (frame, matrix) in track.chunks_exact(48).enumerate() {
            let dx = -0.125 * frame as f32;
            let expected = [1., 0., 0., 0., 1., 0., 0., 0., 1., dx, 0., 0.];
            for (bytes, target) in matrix.chunks_exact(4).zip(expected) {
                let n = f32::from_le_bytes(bytes.try_into().unwrap());
                assert!(
                    (n - target).abs() < 1e-5,
                    "{file}, frame {frame}: {n} vs {target}"
                );
            }
        }
    }
}

#[test]
fn conflicts_and_invalid_inputs_publish_nothing() {
    let tmp = fixture();
    let dir = tmp.path();
    let count = || fs::read_dir(dir).unwrap().count();
    let before = count();
    for flag in [
        "--frame 1",
        "--plan",
        "--passes layers",
        "--range 0:1",
        "-o film.mp4",
        "--realism commercial",
        "--callouts labels.json",
        "--editor labels.html",
        "--keyframes keys",
        "--director another.html",
        "--focus Missing",
        "--play",
    ] {
        let args = format!("video scene.json --director bad.html {flag}");
        run(dir, &args, false);
        assert_eq!(count(), before, "{args}");
    }
    run(dir, "video scene.json --director bad.png", false);
    let still = "render scene.json --realism commercial --director bad.html";
    run(dir, still, false);
    assert_eq!(count(), before);
}
