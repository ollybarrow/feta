//! An offline editor must show exactly the frames and parts a final render will use.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const RAIL: &str = "Rail</script><b>sample</b>";
const MOTION: &str = "--motion slide.json --callouts cues.json --range 1:3";

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let scene = json!({"version":1,"name":"Switch","parts":[
        {"name":RAIL,"shape":{"type":"box","center":[0,-0.2,-0.15],"size":[1,0.08,0.1]}},
        {"name":"Button","shape":{"type":"box","center":[0.4,0,0],"size":[0.14,0.14,0.1]}}
    ]});
    let motion = json!({"name":"Glide","duration":1,"fps":2,"joints":[
        {"id":"feed","kind":"slider","axis":[-1,0,0],"parts":["Button"],"keys":[[0,0],[1,0.8]]}
    ]});
    let shot = |n| json!({"frames":n,"from":[0,0,1],"to":[0,0,1]});
    let cuts = json!({"fps":4,"size":[320,240],"shots":[shot(2),shot(3)]});
    let cues = json!({"accent":"#ED4218","cues":[
        {"part":"Button","text":"Slide","detail":"</script>","slot":"topLeft","start":0,"end":4},
        {"part":RAIL,"text":"Rail","slot":"topLeft","start":4,"end":5}
    ]});
    for (name, data) in [
        ("switch", scene),
        ("slide", motion),
        ("cuts", cuts),
        ("cues", cues),
    ] {
        fs::write(dir.path().join(format!("{name}.json")), data.to_string()).unwrap();
    }
    dir
}

fn run(dir: &Path, args: &str, ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .args(["video", "switch.json", "--storyboard", "cuts.json"])
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args}: {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn film(dir: &Path, report: &Value) -> Value {
    assert_eq!(report["editor"], "review.html");
    let html = fs::read_to_string(dir.join("review.html")).unwrap();
    assert_eq!(report["bytes"], html.len());
    assert!(!html.contains(RAIL));
    assert!(!html.contains("<script src="));
    let (_, data) = html.split_once(r#"id="film""#).unwrap();
    let (_, data) = data.split_once('>').unwrap();
    let (data, _) = data.split_once("</script>").unwrap();
    assert!(!data.contains('<'));
    let film: Value = serde_json::from_str(data).unwrap();
    assert_eq!(film["size"], json!([320, 240]));
    assert_eq!(report["size"], film["size"]);
    assert_eq!(film["fps"], 4);
    assert_eq!(report["fps"], film["fps"]);
    assert_eq!(report["totalFrames"], 5);
    assert_eq!(report["frames"], film["frames"].as_array().unwrap().len());
    film
}

#[test]
fn range_across_cut_keeps_motion_clean_plates_and_the_full_cue_sheet() {
    let tmp = fixture();
    let dir = tmp.path();
    let report = run(dir, &format!("--editor review.html {MOTION}"), true);
    assert_eq!(report["range"], json!([1, 3]));
    let film = film(dir, &report);
    let read =
        |file: &str| serde_json::from_slice::<Value>(&fs::read(dir.join(file)).unwrap()).unwrap();
    assert_eq!(film["callouts"], read("cues.json"));
    assert_eq!(film["storyboard"]["shots"][1]["frames"], 3);
    let frames = film["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 2);
    assert!(frames[0]["ids"] != frames[1]["ids"]);
    run(dir, &format!("--passes layers {MOTION}"), true);
    let manifest = read("layers/manifest.json");
    for (i, frame) in frames.iter().enumerate() {
        let index = i + 1;
        assert_eq!(frame["frame"], index);
        assert_eq!(frame["shot"], i);
        assert_eq!(frame["parts"], manifest["frames"][i]["parts"]);
        let layer = |key: &str| fs::read(dir.join(format!("layers/{index:06}/{key}.png"))).unwrap();
        let decode = |key: &str| STANDARD.decode(frame[key].as_str().unwrap()).unwrap();
        assert!(decode("ids") == layer("parts"));
        let plate = decode("plate");
        assert!(plate == layer("clean"));
        assert!(plate != layer("beauty"));
    }
}

#[test]
fn single_frame_editor_starts_without_a_cue_sheet_and_refuses_overwrite() {
    let tmp = fixture();
    let dir = tmp.path();
    let report = run(dir, "--editor review.html --frame 4", true);
    let film = film(dir, &report);
    assert_eq!(report["range"], json!([4, 5]));
    assert_eq!(report["frames"], 1);
    assert!(film["callouts"].is_null());
    assert_eq!(film["frames"][0]["frame"], 4);
    assert_eq!(film["frames"][0]["shot"], 1);
    let path = dir.join("review.html");
    let bytes = fs::read(&path).unwrap();
    run(dir, "--editor review.html --frame 0", false);
    assert!(fs::read(path).unwrap() == bytes);
}

#[test]
fn conflicting_or_invalid_settings_do_not_publish_even_a_partial_editor() {
    let tmp = fixture();
    let dir = tmp.path();
    let count = || fs::read_dir(dir).unwrap().count();
    let files = count();
    for flags in [
        "--range 1:1",
        "--range 0:6",
        "--range 1:3 --frame 2",
        "--frame 5",
        "--size 320x238",
        "--size 238x320",
        "--plan",
        "--passes layers",
        "--mask Button",
        "--depth-range 1",
        "--keyframes keys",
        "--editor duplicate.html",
        "--frame 0 -o proof.png",
    ] {
        run(dir, &format!("--editor bad.html {flags}"), false);
        assert_eq!(count(), files, "{flags}");
    }
    run(dir, "--editor bad.png --frame 1", false);
    assert_eq!(count(), files);

    // An invalid cue outside a single-frame preview would break the full-film handoff.
    let path = dir.join("cues.json");
    let mut plan: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    plan["cues"][1]["part"] = json!("Missing");
    fs::write(path, plan.to_string()).unwrap();
    run(
        dir,
        "--editor bad.html --frame 0 --callouts cues.json",
        false,
    );
    assert_eq!(count(), files);
}
