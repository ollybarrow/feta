//! Inspect the actual moving meshes between keys, including at one frame per second.
use feta::{animation::pose, inspect::part_bounds};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

#[path = "route_turn/rotation.rs"]
mod rotation;

type Point = [f64; 3];

#[derive(Deserialize, Clone, Copy)]
struct Step {
    offset: Point,
    time: f64,
    angle: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Route {
    path: Vec<Step>,
    waypoint_indices: Vec<usize>,
    length: f64,
    rotation_degrees: f64,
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

fn block(name: &str, center: Point, size: Point) -> Value {
    json!({"name":name,"shape":{"type":"box","center":center,"size":size}})
}

fn scene(parts: Vec<Value>) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let source = json!({"version":1,"name":"Turntable","parts":parts});
    write(tmp.path(), "scene.json", &source);
    tmp
}

fn assert_center(dir: &Path, model: &str, t: f64, part: &str, expected: Point) {
    let frame = dir.join("frame.glb");
    let bytes = fs::read(dir.join(model)).unwrap();
    fs::write(&frame, pose(&bytes, t).unwrap()).unwrap();
    let parts = part_bounds(&frame).unwrap();
    let b = parts.iter().find(|p| p.name == part).unwrap();
    for (i, value) in expected.iter().enumerate() {
        let actual = f64::from(b.min[i] + b.max[i]) / 2.;
        assert!(
            (actual - value).abs() < 2e-5,
            "{part} at {t}: {actual} vs {value}"
        );
    }
}

#[test]
fn turn_the_tray_sideways_in_a_gate_then_restore_its_heading() {
    for source in ["scene.json", "static.glb"] {
        // A 460 mm tray has to pass through a 180 mm gap. Only X travel is allowed.
        let tmp = scene(vec![
            block("tray", [-0.7, 0., 0.], [0.08, 0.04, 0.46]),
            block("marker", [-0.7, 0.035, 0.18], [0.03; 3]),
            block("east", [0., 0., 0.22], [0.05, 0.2, 0.26]),
            block("west", [0., 0., -0.22], [0.05, 0.2, 0.26]),
        ]);
        let dir = tmp.path();
        if source == "static.glb" {
            run(dir, "build scene.json -o static.glb", true);
        }
        let mut request = json!({
            "parts":["tray","marker"], "waypoints":[[1.4,0,0]],
            "bounds":[[0,0,0],[1.4,0,0]], "clearance":0.01, "duration":1, "fps":1
        });
        write(dir, "go.json", &request);
        run(
            dir,
            &format!("route-motion {source} go.json -o blocked"),
            false,
        );
        assert!(!dir.join("blocked/model.glb").exists());

        request["turn"] = json!({"axis":[0,2,0],"pivot":[-0.7,0,0],"angles":[90]});
        write(dir, "go.json", &request);
        run(
            dir,
            &format!("route-motion {source} go.json --editor -o out"),
            true,
        );
        assert!(dir.join("out/editor.html").is_file());
        assert_eq!(read(dir, "out/report.json")["pass"], true);
        let plan = read(dir, "out/motion.json");
        let joints = plan["joints"].as_array().unwrap();
        let turn = joints.iter().find(|j| j["id"] == "Turn").unwrap();
        assert_eq!(turn["kind"], "hinge");
        assert_eq!(turn["parent"], "Move X");
        assert_eq!(turn["parts"].as_array().unwrap().len(), 2);

        let route: Route = serde_json::from_value(read(dir, "out/route.json")).unwrap();
        assert_eq!(route.rotation_degrees, 180.);
        assert!((route.length - 1.4).abs() < 1e-9);
        assert_eq!(route.path[0].angle, 0.);
        assert_eq!(route.path.last().unwrap().angle, 0.);
        let mut crossing = None;
        for pair in route.path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            assert!(b.time > a.time);
            assert_eq!(a.offset == b.offset, a.angle != b.angle);
            let (x0, x1) = (a.offset[0], b.offset[0]);
            if x0 <= 0.7 && x1 > 0.7 {
                assert_eq!((a.angle, b.angle), (90., 90.));
                crossing = Some(a.time + (b.time - a.time) * (0.7 - x0) / (x1 - x0));
            }
        }
        let time = crossing.unwrap();
        run(
            dir,
            &format!("animate {source} out/motion.json -o replay"),
            true,
        );
        for model in ["out/model.glb", "replay/model.glb"] {
            assert_center(dir, model, time, "tray", [0.; 3]);
            assert_center(dir, model, time, "marker", [0.18, 0.035, 0.]);
            assert_center(dir, model, time, "east", [0., 0., 0.22]);
            assert_center(dir, model, 1., "marker", [0.7, 0.035, 0.18]);
        }
    }
}

#[test]
fn pulse_demo_fits_only_after_rotating_the_keyboard() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let model = include_bytes!("../examples/motion/passage.json");
    let plan = include_bytes!("../examples/motion/passage-route.json");
    fs::write(dir.join("pulse.json"), model).unwrap();
    fs::write(dir.join("allowed.json"), plan).unwrap();
    let mut request: Value = serde_json::from_slice(plan).unwrap();
    request.as_object_mut().unwrap().remove("turn");
    write(dir, "straight.json", &request);
    run(
        dir,
        "route-motion pulse.json straight.json -o blocked",
        false,
    );
    run(
        dir,
        "route-motion pulse.json allowed.json -o transfer",
        true,
    );
    let route: Route = serde_json::from_value(read(dir, "transfer/route.json")).unwrap();
    assert_eq!(route.rotation_degrees, 180.);
    let end = route.path[route.waypoint_indices[0]];
    assert_eq!(end.offset, [0.62, 0., 0.]);
    assert_eq!(end.angle, 0.);
    let report = read(dir, "transfer/report.json");
    assert_eq!(report["pass"], true);
    let check = &report["attempts"][0]["checks"][0];
    assert_eq!(check["min"], 0.008);
    let distance = check["nearest"]["distance"].as_f64().unwrap();
    assert!((distance - 0.0085).abs() < 0.00001);
}
