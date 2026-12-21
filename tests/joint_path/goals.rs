//! Check the delivered geometry independently of the solver's pose report.
use super::*;

fn gantry() -> Value {
    let mut request = slides();
    request["plan"]["joints"][0]["keys"] = json!([[0, 0]]);
    // A point 6 mm ahead of centre, even when the scene uses millimetres.
    request["goals"] = json!({
        "part":"Tool", "point":[0.006,0,0], "tolerance":1e-6,
        "targets":[[0,0.006,0,0],[0.6875,0.756,0,0],[1,1.006,0.1,0]]
    });
    request
}

#[test]
fn sparse_world_goals_allow_a_detour_before_a_required_subframe_pose() {
    for source in ["cell.json", "cell.glb"] {
        let tmp = fixture();
        let dir = tmp.path();
        if source == "cell.glb" {
            run(dir, "build cell.json -o cell.glb", true);
        }
        write(dir, "request.json", &gantry());
        let plan = solved(dir, source, "routed");
        let report = read(dir, "out/report.json");
        let samples = report["goals"]["samples"].as_array().unwrap();
        assert_eq!(samples.len(), 3);
        assert_eq!(report["legs"][0]["direct"], false);
        assert_eq!(report["legs"][1]["direct"], true);
        let direct = keys(&read(dir, "out/seed.json"), "feed");
        assert_eq!(direct.len(), 3);
        for (i, [time, x, y]) in [[0., 0., 0.], [0.6875, 0.75, 0.], [1., 1., 0.1]]
            .into_iter()
            .enumerate()
        {
            assert_eq!(samples[i]["time"], time);
            assert!(samples[i]["error"].as_f64().unwrap() <= 1e-6);
            assert_eq!(direct[i][0], time);
            assert!((direct[i][1] - x).abs() <= 1e-6);
            let [a, b, c] = center(dir, time, "Tool");
            assert!((a - x).abs() < 2e-5 && (b - y).abs() < 2e-5 && c.abs() < 2e-5);
        }
        // Verify clearance at the post, away from the 1 fps playback grid.
        let t = crossing(&keys(&plan, "feed"), 0.375);
        assert!(t > 0. && t < 0.6875);
        let [x, y, _] = center(dir, t, "Tool");
        assert!((x - 0.375).abs() < 2e-5 && y >= 0.03 - 2e-5);
    }
}

fn wrist() -> tempfile::TempDir {
    let tmp = fixture();
    let dir = tmp.path();
    let mut scene = read(dir, "cell.json");
    scene["parts"][0]["shape"]["center"] = json!([80, 0, 0]);
    write(dir, "cell.json", &scene);
    let mut spec = slides();
    spec["controls"] = json!(["motor"]);
    spec["plan"]["joints"] = json!([
        {"id":"motor","kind":"hinge","axis":[0,0,1],"pivot":[0.375,0,0],
         "parts":["Post"],"keys":[[0,0]],"limits":[0,90]},
        {"id":"wrist","kind":"hinge","axis":[0,0,1],"pivot":[0,0,0],
         "parts":["Tool"],"drive":{"joint":"motor","ratio":2},"limits":[0,180]}
    ]);
    // The point stays on the axis. Only the orientation requires a turn.
    spec["goals"] = json!({
        "part":"Tool","point":[0,0,0],"targets":[[0,0,0,0],[1,0,0,0]],
        "orientations":[[0,0,0,1],[0,0,1,0]],"angleTolerance":0.0001
    });
    write(dir, "request.json", &spec);
    tmp
}

#[test]
fn a_driven_half_turn_splits_for_playback_without_extra_goals() {
    let tmp = wrist();
    let dir = tmp.path();
    let plan = solved(dir, "cell.json", "direct");
    let report = read(dir, "out/report.json");
    assert_eq!(report["goals"]["samples"].as_array().unwrap().len(), 2);
    assert!(report["goals"]["maxAngleError"].as_f64().unwrap() <= 0.0001);
    let motor = keys(&plan, "motor");
    assert!(motor.len() >= 3);
    assert!((motor.last().unwrap()[1] - 90.).abs() <= 0.00005);
    for [t, x, y] in [[0., 0.08, 0.], [0.5, 0., 0.08], [1., -0.08, 0.]] {
        let [a, b, _] = center(dir, t, "Tool");
        assert!((a - x).abs() < 2e-5 && (b - y).abs() < 2e-5);
    }
}

#[test]
fn a_follower_limit_can_make_only_the_orientation_unreachable() {
    let tmp = wrist();
    let dir = tmp.path();
    let mut spec = read(dir, "request.json");
    spec["plan"]["joints"][1]["limits"] = json!([0, 179]);
    write(dir, "request.json", &spec);
    failures::rejected(dir, "unreachable");
}

#[test]
fn blocked_and_unreachable_positions_have_distinct_diagnostics() {
    for (at, status) in [(0.381, "blocked"), (1.25, "unreachable")] {
        let tmp = fixture();
        let dir = tmp.path();
        let mut spec = gantry();
        spec["goals"]["targets"][1][1] = json!(at);
        write(dir, "request.json", &spec);
        failures::rejected(dir, status);
    }
}

#[test]
fn a_colliding_guess_does_not_impose_an_extra_stop() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = gantry();
    spec["plan"]["joints"][0]["keys"] = json!([[0, 0], [0.375, 0.375]]);
    write(dir, "request.json", &spec);
    solved(dir, "cell.json", "routed");
    let stops = read(dir, "out/report.json")["stops"].clone();
    assert_eq!(stops.as_array().unwrap().len(), 3);
    assert_eq!(stops[1]["time"], 0.6875);
}

#[test]
fn invalid_goals_do_not_fall_back_to_the_original_joint_keys() {
    let tmp = fixture();
    let dir = tmp.path();
    let many: Vec<_> = (0..=256).map(|i| [i as f64 / 256., 0., 0., 0.]).collect();
    for (key, v) in [
        ("angleTolerance", json!(0.01)),
        ("orientations", Value::Null),
        ("tolerance", json!(0)),
        ("part", json!("Unknown")),
        ("unexpected", json!(true)),
        ("targets", json!(many)),
        (
            "targets",
            json!([
                [0, 0, 0, 0],
                [0.5, 0, 0, 0],
                [0.5000000000005, 0, 0, 0],
                [1, 0, 0, 0]
            ]),
        ),
        ("targets", json!([[0, 0, 0, 0], [0.5, 0, 0, 0]])),
        ("", Value::Null),
    ] {
        let mut spec = gantry();
        if key.is_empty() {
            spec["goals"] = v;
        } else {
            spec["goals"][key] = v;
        }
        write(dir, "request.json", &spec);
        run(dir, "route-joints cell.json request.json -o out", false);
        assert!(!dir.join("out").exists(), "{key}");
    }
}

#[test]
fn another_slide_can_take_the_stroke_when_the_first_carriage_cannot_pass() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut scene = read(dir, "cell.json");
    scene["parts"][1]["shape"]["center"] = json!([50, 100, 0]);
    scene["parts"].as_array_mut().unwrap().push(json!({
        "name":"Base","shape":{"type":"box","center":[0,100,0],"size":[20,20,20]}
    }));
    write(dir, "cell.json", &scene);
    let mut request = slides();
    let p = &mut request["plan"];
    for j in p["joints"].as_array_mut().unwrap() {
        j["keys"] = json!([[0, 0]]);
        j["axis"] = json!([1, 0, 0]);
        j["limits"] = json!([0, 0.24]);
    }
    p["joints"][0]["parts"] = json!(["Base"]);
    p["checks"][0]["a"] = json!(["Base", "Tool"]);
    request["goals"] = json!({"part":"Tool","point":[0,0,0],"targets":[[0,0,0,0],[1,0.2,0,0]]});
    write(dir, "request.json", &request);
    solved(dir, "cell.json", "direct");
    assert!(center(dir, 1., "Base")[0] < 0.02);
    assert!((center(dir, 1., "Tool")[0] - 0.2).abs() < 1e-5);
}
