use super::*;

pub(super) fn rejected(dir: &Path, status: &str) {
    run(
        dir,
        "route-joints cell.json request.json --review -o out",
        false,
    );
    let report = read(dir, "out/report.json");
    assert_eq!(report["status"], status);
    assert_eq!(report["pass"], false);
    assert_eq!(
        read(dir, "out/seed.json")["checks"],
        read(dir, "request.json")["plan"]["checks"]
    );
    assert!(dir.join("out/review.html").is_file());
    assert!(!dir.join("out/model.glb").exists());
    assert!(!dir.join("out/motion.json").exists());
}

#[test]
fn an_immovable_second_axis_leaves_no_path() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = slides();
    spec["controls"] = json!(["feed"]);
    spec["iterations"] = json!(12);
    write(dir, "request.json", &spec);
    rejected(dir, "exhausted");
}

#[test]
fn a_blocked_mandatory_pose_cannot_be_bypassed() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = slides();
    spec["plan"]["joints"][0]["keys"] = json!([[0, 0], [0.375, 0.375], [1, 1]]);
    write(dir, "request.json", &spec);
    rejected(dir, "blocked");
}

#[test]
fn a_failed_travel_check_withholds_the_clip_even_in_a_clear_lane() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = slides();
    spec["plan"]["joints"][1]["keys"] = json!([[0, 0.12]]);
    spec["plan"]["checks"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"travel","joint":"feed","min":1.1}));
    write(dir, "request.json", &spec);
    rejected(dir, "checks_failed");
}

#[test]
fn invalid_controls_checks_and_budgets_leave_no_partial_output() {
    let tmp = fixture();
    let dir = tmp.path();
    for (pointer, value) in [
        ("/controls", json!([])),
        ("/controls", json!(["feed", "feed"])),
        ("/controls", json!(["lift"])), // feed is moving and uncontrolled
        ("/controls", json!(["feed", "ghost"])),
        ("/plan/checks", json!([])),
        ("/plan/checks/0/b", json!(["Tool"])),
        ("/plan/joints/1/limits", Value::Null),
        ("/plan/joints/1/limits", json!([0, 0])),
        ("/iterations", json!(0)),
        ("/iterations", json!(4097)),
        ("/substeps", json!(0)),
        ("/substeps", json!(17)),
    ] {
        let mut spec = slides();
        spec["iterations"] = json!(8);
        spec["substeps"] = json!(2);
        *spec.pointer_mut(pointer).unwrap() = value;
        write(dir, "request.json", &spec);
        run(dir, "route-joints cell.json request.json -o out", false);
        assert!(!dir.join("out").exists(), "{spec}");
    }
}

#[test]
fn distinct_route_stops_must_survive_glb_time_rounding() {
    let tmp = fixture();
    let dir = tmp.path();
    // The two middle times share a single f32 tick. Losing the corner would
    // send the cube down the diagonal through the post at 0.375 s.
    let mut scene = read(dir, "cell.json");
    scene["parts"][1]["shape"]["center"] = json!([375, 375, 0]);
    write(dir, "cell.json", &scene);
    let mut spec = slides();
    spec["plan"]["duration"] = json!(2);
    spec["plan"]["joints"][0]["keys"] = json!([[0, 0], [1, 1], [1.0000000000005, 1], [2, 1]]);
    spec["plan"]["joints"][1]["limits"] = json!([0, 1]);
    spec["plan"]["joints"][1]["keys"] = json!([[0, 0], [1, 0], [1.0000000000005, 1], [2, 1]]);
    write(dir, "request.json", &spec);
    run(dir, "route-joints cell.json request.json -o out", false);
    assert!(!dir.join("out").exists());
}
