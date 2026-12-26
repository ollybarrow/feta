use super::{run, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::model::Mesh;
use serde_json::{json, Value};
use std::f64::consts::PI;

const TOOL: &str = "scene_fit_geared_rocker";

fn frame(plane: &str, [u, v, k]: [usize; 3], output: [i32; 2]) -> Value {
    let pin = |name: &str, [x, y]: [i32; 2], end: i32| {
        let mut origin = [0; 3];
        (origin[u], origin[v], origin[k]) = (x - 2, y + 3, end);
        json!({"name":name,"shape":{"type":"profile_extrusion","plane":plane,
            "origin":origin,"distance":-2*end,"tolerance":0.005,
            "profile":{"type":"circle","center":[2,-3],"radius":3}}})
    };
    // Turn the crank baseline 90° from the gear centreline and reverse one extrusion.
    json!({"version":1,"unit":"mm","name":"Pump","parts":[
        pin("Exit",output,-6),pin("Spindle",[45,0],6),pin("Entry",[0,0],-6)
    ]})
}

fn request() -> Value {
    json!({"parts":["Entry","Spindle","Exit"],
        "names":["Driver","Follower","Rocker","Rod","A","B"],
        "driverTeeth":20,"drivenTeeth":40,"backlashMm":0.2,
        "swingDeg":45,"rockerMm":40,"couplerMm":80,"widthMm":10,"thicknessMm":4,
        "studRadiusMm":2,"boreClearanceMm":0.2,"axialGapMm":0.5})
}

// Project the delivered vertices onto the sketch plane. Follow the tip of
// a driver tooth and the eccentric bore independently of the reported pivots.
fn inspect(meshes: &[Mesh], [u, v, _]: [usize; 3], theta: f64, throw: f64) {
    let nearest = |name: &str, x: f64, y: f64| {
        let mesh = meshes.iter().find(|m| m.name == name).unwrap();
        mesh.indices
            .iter()
            .map(|&i| {
                let p = mesh.positions[i as usize].map(|c| f64::from(c) * 1000.);
                (p[u] - x).hypot(p[v] - y)
            })
            .fold(f64::INFINITY, f64::min)
    };
    let (s, c) = (-2. * theta).sin_cos();
    assert!(nearest("Driver", 16.5 * c, 16.5 * s) < 0.01);
    let (s, c) = theta.sin_cos();
    let (x, y) = (45. - throw * s, throw * c);
    for (name, radius) in [("Follower", 2.21), ("Rod", 2.21), ("A", 2.)] {
        let r = nearest(name, x, y);
        assert!((r - radius).abs() < 0.02, "{name} at {theta} rad, {r} mm");
    }
}

#[test]
fn coupled_drive_and_offset_bore_survive_animated_export() {
    for (plane, axes) in [("xz", [0, 2, 1]), ("yz", [1, 2, 0])] {
        let mut s = Session::default();
        let mut args = request();
        args["scene"] = frame(plane, axes, [45, 80]);
        let proposal = run(&mut s, TOOL, args).unwrap();
        assert_eq!(s.revision, 0);
        let report = &proposal["gearedRocker"];
        assert_eq!(proposal["bakedParts"], json!([]));
        assert_eq!(proposal["scene"]["parts"].as_array().unwrap().len(), 9);
        for key in ["nativeGapMm", "packedGapMm"] {
            assert!(report["gears"][key].as_f64().unwrap() >= 0.05);
        }
        run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
        let plan = json!({"plan":report["motion"],"ifRevision":1,"includeModel":true});
        let out = run(&mut s, "simulate_motion", plan).unwrap();
        assert_eq!(out["report"]["pass"], true);
        let clip = STANDARD
            .decode(out["dataBase64"].as_str().unwrap())
            .unwrap();
        // One quarter of a tooth interval exposes a stationary or reversed
        // input, which looks identical when sampled on full pitches.
        for t in [0.0125, 0.5125, 1.25] {
            let pose = feta::animation::pose(&clip, t).unwrap();
            let loaded = feta::inspect::import::glb(&pose).unwrap();
            inspect(&loaded.meshes, axes, PI * t, 14.885576181);
        }
    }
}

#[test]
fn revise_swing_and_keep_input_gear_and_all_supports_locked() {
    let axes = [0, 1, 2];
    let mut s = Session::default();
    let mut args = request();
    args["scene"] = frame("xy", axes, [45, 80]);
    let proposal = run(&mut s, TOOL, args).unwrap();
    run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
    let before = s.scene();
    let mut change = request();
    change["replace"] = json!(true);
    change["swingDeg"] = json!(60);
    let recipe = json!({"lockParts":["Entry","Exit","Spindle","Driver","Follower"],
        "steps":[{"op":TOOL,"args":change}]});
    let mut job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":recipe}]});
    assert!(run(&mut s, "transaction", job.clone()).is_err());
    assert_eq!(s.scene(), before);
    job["steps"][0]["args"]["lockParts"]
        .as_array_mut()
        .unwrap()
        .pop();
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(
        result["changedParts"],
        json!(["A", "B", "Follower", "Rocker", "Rod"])
    );
    let updated = s.scene();
    for part in &before.parts {
        if ["Entry", "Exit", "Spindle", "Driver"].contains(&part.name.as_str()) {
            assert!(updated.parts.contains(part));
        }
    }
    let bytes = feta::glb::packed(&s.meshes()).unwrap();
    let loaded = feta::inspect::import::glb(&bytes).unwrap();
    inspect(&loaded.meshes, axes, 0., 19.510000605);
    assert_eq!(
        run(&mut s, "transaction", job).unwrap_err().code,
        "revision_conflict"
    );
    assert_eq!(s.scene(), updated);
    assert_eq!(s.revision, 2);
}

#[test]
fn reject_incomplete_cycles_root_breakout_and_interfering_arms() {
    let mut s = Session::default();
    let axes = [0, 1, 2];
    run(&mut s, "load", json!({"scene":frame("xy",axes,[45,80])})).unwrap();
    let before = s.scene();
    for (key, value) in [
        ("drivenTeeth", json!(39)),
        // A 27.81 mm throw puts the 2.21 mm bore beyond the 28.125 mm root.
        ("swingDeg", json!(90)),
        // Rocker reach 49 mm + follower radius 31.5 mm exceeds the 80 mm baseline.
        ("widthMm", json!(18)),
        // Same ground length. The rocker tip sweeps into the driver envelope.
        ("scene", frame("xy", axes, [-19, 48])),
    ] {
        let mut args = request();
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn rod_passes_above_the_longest_pin_and_reserves_its_return_path() {
    let mut s = Session::default();
    let mut scene = frame("xy", [0, 1, 2], [125, 0]);
    // The driver axle projects 4 mm farther than the two linkage pins.
    scene["parts"][2]["shape"]["distance"] = json!(16);
    let mut args = request();
    args["scene"] = scene.clone();
    let fitted = run(&mut s, TOOL, args.clone()).unwrap();
    run(&mut s, "load", json!({"scene":fitted["scene"]})).unwrap();
    let glb = feta::glb::packed(&s.meshes()).unwrap();
    let model = feta::inspect::import::glb(&glb).unwrap();
    let rod = model.meshes.iter().find(|m| m.name == "Rod").unwrap();
    let bottom = rod
        .indices
        .iter()
        .map(|&i| rod.positions[i as usize][2])
        .fold(f32::INFINITY, f32::min);
    assert!((bottom - 0.0105).abs() < 1e-7);

    // Clear at rest, but in the crank stud's path after three quarters of a turn.
    let stop = json!({"name":"Stop","shape":{"type":"box","center":[45,-15,8],"size":[2,2,2]}});
    scene["parts"].as_array_mut().unwrap().push(stop);
    args["scene"] = scene;
    assert!(run(&mut s, TOOL, args)
        .unwrap_err()
        .message
        .contains("Stop"));
    assert_eq!(s.revision, 1);
}
