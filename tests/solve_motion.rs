//! Compare a Cartesian request, the solved joint coordinates and actual GLB playback.
use feta::inspect::part_bounds;
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

#[path = "solve_motion/ember.rs"]
mod ember;
#[path = "solve_motion/failures.rs"]
mod failures;
#[path = "solve_motion/orientation.rs"]
mod orientation;
#[path = "solve_motion/refine.rs"]
mod refine;

fn run(dir: &Path, args: &str, ok: bool) {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .env("FETA_UPDATE_CHECK", "0")
        .current_dir(dir)
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args}: {out:?}");
}

fn read(dir: &Path, file: &str) -> Value {
    serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap()
}

fn write(dir: &Path, file: &str, data: &Value) {
    fs::write(dir.join(file), data.to_string()).unwrap();
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let scene = json!({"name":"Arm","version":1,"unit":"mm","parts":[
        {"name":"Tool tip","shape":{"type":"box","size":[60,20,30],"center":[500,100,0]}},
        {"name":"Stand","shape":{"type":"box","size":[80,80,80]}}
    ]});
    write(tmp.path(), "arm.json", &scene);
    write(tmp.path(), "request.json", &request());
    tmp
}

fn request() -> Value {
    // The tool hangs 100 mm below the wrist. A driven hinge keeps it vertical.
    // The fixed Z program and the targets each add a time between video frames.
    json!({
        "part":"Tool tip","point":[0.5,0.1,0],"tolerance":0.0001,
        "controls":["extend","swing"],
        "targets":[[0,0.5,0.1,0],[0.375,0.6,0.4,0.0375],[1,0.35,0.55,0.1]],
        "plan":{"name":"Out and up","duration":1,"fps":4,"joints":[
            {"id":"level","kind":"hinge","axis":[0,0,1],"pivot":[0.5,0.2,0],
             "parent":"extend","drive":{"joint":"swing","ratio":-1},"limits":[-80,10],
             "parts":["Tool *"]},
            {"id":"swing","kind":"hinge","axis":[0,0,1],"pivot":[0.1,0.2,0],
             "parent":"feed","limits":[-10,80],"keys":[[0,0]]},
            {"id":"extend","kind":"slider","axis":[1,0,0],"parent":"swing",
             "limits":[-0.05,0.25],"keys":[[0,0]]},
            {"id":"feed","kind":"slider","axis":[0,0,1],"keys":[[0,0],[0.625,0.0625],[1,0.1]]}
        ],"checks":[{"kind":"travel","joint":"swing","min":55}]}
    })
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        .sqrt()
}

fn check_path(dir: &Path, report: &Value) {
    let times = [0., 0.25, 0.375, 0.5, 0.625, 0.75, 1.];
    let samples = report["samples"].as_array().unwrap();
    assert_eq!(samples.len(), times.len());
    let mut worst = 0_f64;
    for (i, (&time, sample)) in times.iter().zip(samples).enumerate() {
        assert_eq!(sample["time"].as_f64(), Some(time));
        let (start, end, u) = if time <= 0.375 {
            ([0.5, 0.1, 0.], [0.6, 0.4, 0.0375], time / 0.375)
        } else {
            (
                [0.6, 0.4, 0.0375],
                [0.35, 0.55, 0.1],
                (time - 0.375) / 0.625,
            )
        };
        let target = std::array::from_fn(|k| start[k] + u * (end[k] - start[k]));
        let r = 0.4 + sample["values"]["extend"].as_f64().unwrap();
        let angle = sample["values"]["swing"].as_f64().unwrap().to_radians();
        let actual = [0.1 + r * angle.cos(), 0.1 + r * angle.sin(), 0.1 * time];
        let error = distance(target, actual);
        let reported = |key: &str| serde_json::from_value(sample[key].clone()).unwrap();
        assert!(distance(target, reported("target")) < 1e-10);
        assert!(distance(actual, reported("actual")) < 1e-10);
        assert!((sample["error"].as_f64().unwrap() - error).abs() < 1e-10);
        assert!(error <= 0.0001, "miss at {time}s: {error}");
        worst = worst.max(error);

        run(
            dir,
            &format!("pose out/model.glb --time {time} -o {i}.glb"),
            true,
        );
        let parts = part_bounds(&dir.join(format!("{i}.glb"))).unwrap();
        let tip = parts.iter().find(|p| p.name == "Tool tip").unwrap();
        let center = std::array::from_fn(|k| f64::from(tip.min[k] + tip.max[k]) * 0.5);
        assert!(
            distance(center, actual) < 2e-5,
            "{time}s: {center:?} vs {actual:?}"
        );
    }
    assert!((report["maxError"].as_f64().unwrap() - worst).abs() < 1e-10);
}

#[test]
fn driven_wrist_tracks_targets_in_a_moving_base_and_replays_on_native_and_glb() {
    for source in ["arm.json", "arm.glb"] {
        let tmp = fixture();
        let dir = tmp.path();
        if source == "arm.glb" {
            run(dir, "build arm.json -o arm.glb", true);
        }
        let cmd = format!("solve-motion {source} request.json --review -o out");
        run(dir, &cmd, true);
        let report = read(dir, "out/report.json");
        assert_eq!(report["pass"], true);
        assert_eq!(read(dir, "out/checks.json")["pass"], true);
        check_path(dir, &report);
        let motion = read(dir, "out/motion.json");
        assert_eq!(motion["checks"], request()["plan"]["checks"]);
        let joints = motion["joints"].as_array().unwrap();
        let joint = |id: &str| joints.iter().find(|j| j["id"] == id).unwrap();
        assert_eq!(
            joint("level")["drive"],
            request()["plan"]["joints"][0]["drive"]
        );
        assert_eq!(
            joint("feed")["keys"],
            request()["plan"]["joints"][3]["keys"]
        );
        run(
            dir,
            &format!("animate {source} out/motion.json -o replay"),
            true,
        );
        assert_eq!(
            fs::read(dir.join("out/model.glb")).unwrap(),
            fs::read(dir.join("replay/model.glb")).unwrap()
        );
        let page = fs::read_to_string(dir.join("out/review.html")).unwrap();
        assert!(!page.contains("<script src="));
        run(dir, &cmd, false);
        assert_eq!(read(dir, "out/report.json"), report);
    }
}

#[test]
fn smooth_targets_drive_a_motor_outside_the_tool_branch() {
    let tmp = fixture();
    let dir = tmp.path();
    // The motor moves a separate part. Both nested slides depend on that
    // motor through drives, so the total tool X is 0.7 - 3 * motor.
    let spec = json!({
        "part":"Tool tip","point":[0.5,0.1,0],"ease":"smooth","controls":["motor"],
        "targets":[[0,0.5,0.1,0],[1,0.8,0.1,0]],
        "plan":{"name":"Coupled","duration":1,"fps":4,"joints":[
            {"id":"motor","kind":"slider","axis":[0,0,1],"parts":["Stand"],
             "keys":[[0,0]],"limits":[-0.3,0.3]},
            {"id":"outer","kind":"slider","axis":[1,0,0],
             "drive":{"joint":"motor","ratio":-2,"offset":0.1},"limits":[-0.3,0.3]},
            {"id":"inner","kind":"slider","axis":[1,0,0],"parts":["Tool tip"],
             "parent":"outer","drive":{"joint":"outer","ratio":0.5,"offset":0.05}}
        ]}
    });
    write(dir, "request.json", &spec);
    run(dir, "solve-motion arm.json request.json -o out", true);
    let report = read(dir, "out/report.json");
    let samples = report["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 5);
    for (i, sample) in samples.iter().enumerate() {
        let t = i as f64 / 4.;
        let expected = 0.5 + 0.3 * t * t * (3. - 2. * t);
        let x = 0.7 - 3. * sample["values"]["motor"].as_f64().unwrap();
        assert!((x - expected).abs() <= 0.001, "{sample}");
    }
}
