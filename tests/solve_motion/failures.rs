use super::*;

#[test]
fn limits_on_control_or_driven_joint_stop_the_clip_at_first_miss() {
    for (joint, limits) in [(2, json!([-0.05, 0.01])), (0, json!([-5, 10]))] {
        let tmp = fixture();
        let dir = tmp.path();
        let mut spec = request();
        spec["plan"]["joints"][joint]["limits"] = limits;
        write(dir, "request.json", &spec);
        run(
            dir,
            "solve-motion arm.json request.json --review -o out",
            false,
        );
        let report = read(dir, "out/report.json");
        assert_eq!(report["pass"], false);
        let samples = report["samples"].as_array().unwrap();
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[1]["time"], 0.25);
        assert!(samples[1]["error"].as_f64().unwrap() > 0.0001);
        assert!(
            samples[1]["values"]["swing"].as_f64().unwrap()
                <= if joint == 0 { 5.000001 } else { 80.000001 }
        );
        assert!(
            samples[1]["values"]["extend"].as_f64().unwrap()
                <= if joint == 2 { 0.010001 } else { 0.250001 }
        );
        assert_eq!(fs::read_dir(dir.join("out")).unwrap().count(), 1);
    }
}

#[test]
fn hitting_all_targets_does_not_override_failed_plan_checks() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = request();
    spec["plan"]["checks"][0]["min"] = json!(90);
    write(dir, "request.json", &spec);
    run(dir, "solve-motion arm.json request.json -o out", false);
    assert_eq!(read(dir, "out/report.json")["pass"], true);
    let checks = read(dir, "out/checks.json");
    assert_eq!(checks["pass"], false);
    assert_eq!(checks["attempts"][0]["checks"][0]["kind"], "travel");
    assert!(!dir.join("out/model.glb").exists());
}

#[test]
fn invalid_controls_and_waypoints_never_create_a_delivery() {
    let tmp = fixture();
    let dir = tmp.path();
    for (path, value) in [
        ("/controls", json!([])),
        ("/controls", json!(["swing", "swing"])),
        ("/controls", json!(["level"])),
        ("/controls", json!(["unknown"])),
        ("/part", json!("Tool *")),
        ("/part", json!("Stand")),
        ("/tolerance", json!(0)),
        ("/ease", json!("spline")),
        ("/targets/0/0", json!(0.1)),
        ("/targets/2/0", json!(0.9)),
        ("/targets/1/0", json!(0)),
        ("/targets/1/0", json!(1.0001)),
        ("/targets/1", json!([0.5, 1, 2])),
        ("/plan/joints/2/limits", Value::Null),
    ] {
        let mut spec = request();
        spec["ease"] = json!("linear");
        *spec.pointer_mut(path).unwrap() = value;
        write(dir, "request.json", &spec);
        run(dir, "solve-motion arm.json request.json -o bad", false);
        assert!(!dir.join("bad").exists(), "{spec}");
    }
}
