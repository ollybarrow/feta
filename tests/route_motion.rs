//! Exercise the path planner through its public files and the baked clip.
use feta::{animation::pose, inspect::part_bounds};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

type Point = [f64; 3];

#[derive(Deserialize)]
struct Stop {
    offset: Point,
    time: f64,
}

fn write(dir: &Path, file: &str, value: &Value) {
    fs::write(dir.join(file), value.to_string()).unwrap();
}

fn read(dir: &Path, file: &str) -> Value {
    serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap()
}

fn run(dir: &Path, args: &str, ok: bool) {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args}: {out:?}");
    let _: Value = serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap();
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let block = |name: &str, center: Point, size: Point| json!({"name":name,"shape":{"type":"box","center":center,"size":size}});
    // Only the fin can hit this 5 mm wall. The body clears it by 60 mm.
    let scene = json!({"version":1,"name":"Carrier","parts":[
        block("body", [0.;3], [0.16;3]),
        block("fin", [0.,0.14,0.], [0.08,0.12,0.12]),
        block("wall", [0.43,0.19,0.], [0.005,0.1,0.38])
    ]});
    let group = json!({"role":"assembly","members":["body","fin"]});
    write(tmp.path(), "scene.json", &scene);
    let snapshot = json!({"scene":scene,"groups":{"load":group}});
    write(tmp.path(), "snapshot.json", &snapshot);
    tmp
}

fn request() -> Value {
    json!({"parts":["body","fin"],"waypoints":[[1,0,0]],"clearance":0.04,
           "bounds":[[0,0,0],[1,0,0.6]],"duration":1,"fps":1})
}

fn assert_pose(dir: &Path, file: &str, time: f64, [x, y, z]: Point) {
    let bytes = fs::read(dir.join(file)).unwrap();
    let frame = dir.join("frame.glb");
    fs::write(&frame, pose(&bytes, time).unwrap()).unwrap();
    let parts = part_bounds(&frame).unwrap();
    for (name, expected) in [
        ("body", [x, y, z]),
        ("fin", [x, y + 0.14, z]),
        ("wall", [0.43, 0.19, 0.]),
    ] {
        let b = parts.iter().find(|p| p.name == name).unwrap();
        for (i, target) in expected.into_iter().enumerate() {
            let actual = f64::from(b.min[i] + b.max[i]) / 2.;
            assert!(
                (actual - target).abs() < 2e-5,
                "{name}: {actual} vs {target}"
            );
        }
    }
}

#[test]
fn sweeps_the_whole_assembly_between_frames_and_replays_the_detour() {
    for source in ["snapshot.json", "static.glb"] {
        let tmp = fixture();
        let dir = tmp.path();
        let mut plan = request();
        if source == "snapshot.json" {
            plan["parts"] = json!(["@load"]);
        } else {
            run(dir, "build scene.json -o static.glb", true);
        }
        write(dir, "go.json", &plan);
        run(
            dir,
            &format!("route-motion {source} go.json --editor -o out"),
            true,
        );
        assert!(dir.join("out/editor.html").is_file());
        let route = read(dir, "out/route.json");
        assert_eq!(route["direct"], false);
        assert!(route["length"].as_f64().unwrap() > 1.);
        let path: Vec<Stop> = serde_json::from_value(route["path"].clone()).unwrap();
        assert_eq!(path[0].offset, [0.; 3]);
        assert_eq!(path.last().unwrap().offset, [1., 0., 0.]);
        assert_eq!(path[0].time, 0.);
        assert_eq!(path.last().unwrap().time, 1.);
        let mut crossing = None;
        for pair in path.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let [x, y, z] = a.offset;
            assert_eq!(y, 0.);
            assert!((0.0..=0.6).contains(&z));
            assert!(b.time > a.time);
            if x <= 0.43 && b.offset[0] > 0.43 {
                let t = (0.43 - x) / (b.offset[0] - x);
                let height = z + (b.offset[2] - z) * t;
                // Wall half-depth + fin half-depth + requested gap.
                assert!(height >= 0.19 + 0.06 + 0.04 - 2e-5);
                crossing = Some((a.time + (b.time - a.time) * t, [0.43, y, height]));
            }
        }
        let (time, offset) = crossing.unwrap();
        let report = read(dir, "out/report.json");
        assert_eq!(report["pass"], true);
        assert_eq!(report["attempts"][0]["fps"], 1);
        let checks = report["attempts"][0]["checks"].as_array().unwrap();
        assert!(checks
            .iter()
            .any(|c| c["kind"] == "clearance" && c["min"] == 0.04 && c["pass"] == true));
        run(
            dir,
            &format!("animate {source} out/motion.json -o replay"),
            true,
        );
        for file in ["out/model.glb", "replay/model.glb"] {
            assert_pose(dir, file, time, offset);
            assert_pose(dir, file, 1., [1., 0., 0.]);
        }
        run(
            dir,
            &format!("animate {source} out/motion.json --editor edit.html"),
            true,
        );
        assert!(dir.join("edit.html").is_file());
    }
}

#[test]
fn free_path_and_required_stops_use_offsets_from_rest() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut plan = json!({"parts":["body","fin"],"waypoints":[[0.2,0,0]],"clearance":0.04});
    write(dir, "go.json", &plan);
    run(dir, "route-motion scene.json go.json -o straight", true);
    let route = read(dir, "straight/route.json");
    assert_eq!(route["direct"], true);
    assert!((route["length"].as_f64().unwrap() - 0.2).abs() < 1e-6);
    let motion = read(dir, "straight/motion.json");
    assert_eq!(motion["duration"].as_f64(), Some(3.));
    assert_eq!(motion["fps"], 24);

    plan["waypoints"] = json!([[0.2, 0.04, -0.06], [0.1, 0, 0]]);
    write(dir, "go.json", &plan);
    run(dir, "route-motion scene.json go.json -o via", true);
    let route = read(dir, "via/route.json");
    let path: Vec<Stop> = serde_json::from_value(route["path"].clone()).unwrap();
    let stop = path
        .iter()
        .find(|s| s.offset == [0.2, 0.04, -0.06])
        .unwrap();
    assert_pose(dir, "via/model.glb", stop.time, stop.offset);
    assert_pose(dir, "via/model.glb", 3., [0.1, 0., 0.]);
}

#[path = "route_motion/rejections.rs"]
mod rejections;
