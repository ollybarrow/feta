//! Verify the published schedule against motion replay and the baked geometry.
use feta::{animation::pose, inspect::part_bounds};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn write(dir: &Path, file: &str, value: &Value) {
    fs::write(dir.join(file), value.to_string()).unwrap();
}

fn read(dir: &Path, file: &str) -> Value {
    serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap()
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

fn request() -> Value {
    json!({"fps":2, "clearance":0.01, "probe":0.2, "payloads":[
        {"id":"West", "parts":["Red *"],"waypoints":[{"offset":[1,0,0],"frames":4}]},
        {"id":"South","parts":["Blue"],"waypoints":[{"offset":[0,0,1],"frames":4}]}
    ]})
}

fn block(name: &str, center: [f64; 3]) -> Value {
    json!({"name":name,"shape":{"type":"box","center":center,"size":[0.14,0.14,0.14]}})
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let scene = json!({"version":1,"name":"Crossing","parts":[
        block("Red box",[-0.5,0.,0.]),block("Red cap",[-0.5,0.14,0.]),
        block("Blue",[0.,0.,-0.5])
    ]});
    write(tmp.path(), "scene.json", &scene);
    write(tmp.path(), "go.json", &request());
    tmp
}

fn check_clip(dir: &Path, progress: &[[usize; 2]]) {
    let bytes = fs::read(dir.join("out/model.glb")).unwrap();
    let frame = dir.join("sample.glb");
    // Validate both the scheduled keys and the in-between poses of every part.
    for tick in 0usize..=12 {
        let i = tick / 2;
        let offsets = [0, 1].map(|k| {
            let a = progress[i][k];
            let b = progress[tick.div_ceil(2)][k];
            (a + b) as f64 / 8. - 0.5
        });
        let [x, z] = offsets;
        assert!(x.abs().max(z.abs()) > 0.15);
        fs::write(&frame, pose(&bytes, tick as f64 / 4.).unwrap()).unwrap();
        let parts = part_bounds(&frame).unwrap();
        for (name, center) in [
            ("Red box", [x, 0., 0.]),
            ("Red cap", [x, 0.14, 0.]),
            ("Blue", [0., 0., z]),
        ] {
            let part = parts.iter().find(|b| b.name == name).unwrap();
            for (axis, target) in center.into_iter().enumerate() {
                let actual = f64::from(part.min[axis] + part.max[axis]) / 2.;
                assert!(
                    (actual - target).abs() < 2e-5,
                    "{name} at tick {tick}: {actual} vs {target}"
                );
            }
        }
    }
}

#[test]
fn optimal_wait_avoids_a_collision_between_frames_and_replays() {
    for source in ["scene.json", "static.glb"] {
        let tmp = fixture();
        let dir = tmp.path();
        if source == "static.glb" {
            run(dir, "build scene.json -o static.glb", true);
        }
        let args = format!("coordinate-motion {source} go.json --review -o out");
        let result = run(dir, &args, true);
        let schedule = read(dir, "out/schedule.json");
        let conflicts = &result["baselineConflicts"];
        assert_eq!(conflicts, &schedule["baselineConflicts"]);
        assert!(!conflicts.as_array().unwrap().is_empty());
        // Waiting one frame clears the crossing at every key, but puts both
        // centres 0.125 m from the junction halfway through the next step.
        // A two-frame delay allows 0.25 m of separation on at least one axis.
        for data in [&result, &schedule] {
            assert_eq!(data["nominalFrames"], 4);
            assert_eq!(data["delayFrames"], 2);
            assert_eq!(data["frames"], 6);
        }
        let states: Vec<[usize; 2]> = serde_json::from_value(schedule["progress"].clone()).unwrap();
        assert_eq!(states.len(), 7);
        assert_eq!(states[0], [0, 0]);
        assert_eq!(states[6], [4, 4]);
        for i in 0..2 {
            for pair in states.windows(2) {
                assert!((pair[0][i]..=pair[0][i] + 1).contains(&pair[1][i]));
            }
            let finish = states.iter().position(|s| s[i] == 4).unwrap();
            let info = &schedule["payloads"][i];
            assert_eq!(info["finishFrame"], finish);
            assert_eq!(info["arrivals"], json!([finish]));
            assert_eq!(info["waitFrames"], finish - 4);
        }
        check_clip(dir, &states);
        let motion = read(dir, "out/motion.json");
        let baseline = read(dir, "out/baseline.json");
        assert_eq!(motion["duration"].as_f64(), Some(3.));
        assert_eq!(baseline["duration"], motion["duration"]);
        assert_eq!(baseline["checks"], motion["checks"]);
        assert_eq!(read(dir, "out/report.json")["pass"], true);
        run(
            dir,
            &format!("animate {source} out/motion.json -o replay"),
            true,
        );
        assert_eq!(
            fs::read(dir.join("replay/model.glb")).unwrap(),
            fs::read(dir.join("out/model.glb")).unwrap()
        );
        run(
            dir,
            &format!("animate {source} out/baseline.json -o blocked"),
            false,
        );
        assert_eq!(read(dir, "blocked/report.json")["pass"], false);
        assert!(!dir.join("blocked/model.glb").exists());
        let html = fs::read_to_string(dir.join("out/review.html")).unwrap();
        let (_, rest) = html
            .split_once(r#"<script id="project" type="application/json">"#)
            .unwrap();
        let data: Value = serde_json::from_str(rest.split_once("</script>").unwrap().0).unwrap();
        assert_eq!(data["review"]["report"]["clearancePass"], false);
        assert_eq!(
            data["review"]["alternative"]["report"]["clearancePass"],
            true
        );
        run(dir, &args, false);
        assert_eq!(read(dir, "out/schedule.json"), schedule);
    }
}

#[path = "coordinate_motion/oracle.rs"]
mod oracle;
#[path = "coordinate_motion/rejections.rs"]
mod rejections;
#[path = "coordinate_motion/turns.rs"]
mod turns;

#[test]
fn four_loaded_stations_exchange_places_twice_without_a_free_spot() {
    // Each goal is occupied at the start of a leg. Only a simultaneous
    // departure is possible. The second set of offsets is relative to rest.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let corners = [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]];
    let mut parts = Vec::new();
    let mut payloads = Vec::new();
    for (i, &corner) in corners.iter().enumerate() {
        let id = format!("Box{i}");
        parts.push(block(&id, corner));
        let offset = |n: usize| [0, 1, 2].map(|a| corners[(i + n) % 4][a] - corner[a]);
        payloads.push(json!({"id":id,"parts":[id],"waypoints":[
            {"offset":offset(1),"frames":1},{"offset":offset(2),"frames":1}
        ]}));
    }
    write(
        dir,
        "scene.json",
        &json!({"version":1,"name":"Ring","parts":parts}),
    );
    write(
        dir,
        "go.json",
        &json!({"clearance":0.01,"payloads":payloads}),
    );
    run(dir, "coordinate-motion scene.json go.json -o ring", true);
    let schedule = read(dir, "ring/schedule.json");
    assert_eq!(schedule["delayFrames"], 0);
    assert_eq!(schedule["baselineConflicts"], json!([]));
    assert_eq!(
        schedule["progress"],
        json!([[0, 0, 0, 0], [1, 1, 1, 1], [2, 2, 2, 2]])
    );
    for item in schedule["payloads"].as_array().unwrap() {
        assert_eq!(item["arrivals"], json!([1, 2]));
    }
    assert_eq!(read(dir, "ring/motion.json")["fps"], 24);
}
