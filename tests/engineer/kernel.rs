use super::{fixture, read, run, PLAN, SLIDE};
use serde_json::json;
use std::fs;

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn repairs_clearance_without_relaxing_motion_or_changing_the_source() {
    let dir = fixture();
    let root = dir.path();
    run(root, "engineer", false, true);
    let out = root.join("out");
    let report = read(&out.join("report.json"));
    assert_eq!(report["pass"], true);
    let attempts = report["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 2);
    for (attempt, x, gap, pass) in [
        (&attempts[0], 45., 0.001, false),
        (&attempts[1], 47., 0.003, true),
    ] {
        assert_eq!(attempt["parameters"]["stop_x"].as_f64(), Some(x));
        assert_eq!(attempt["checks"][0]["pass"], true);
        assert_eq!(attempt["pass"], pass);
        assert_eq!(attempt["failures"].as_array().unwrap().is_empty(), pass);
        let motion = &attempt["motion"]["checks"];
        assert_eq!(motion[0]["pass"], pass);
        assert_eq!(motion[0]["min"], 0.002);
        assert!((motion[0]["nearest"]["distance"].as_f64().unwrap() - gap).abs() < 1e-5);
        assert_eq!(motion[1]["span"], 0.056);
        assert_eq!(motion[2]["pass"], true);
    }
    assert_eq!(fs::read_to_string(root.join("design.json")).unwrap(), SLIDE);
    assert_eq!(fs::read_to_string(root.join("goals.json")).unwrap(), PLAN);
    assert_eq!(read(&out.join("plan.json")), read(&root.join("goals.json")));
    let mut result = read(&out.join("design.json"));
    assert_eq!(result["parameters"]["stop_x"].as_f64(), Some(47.));
    result["parameters"]["stop_x"] = json!(45);
    assert_eq!(result, read(&root.join("design.json")));
    assert_eq!(read(&out.join("history.json"))["parameters"]["stop_x"], 47.);
    for name in [
        "scene.json",
        "preview.png",
        "model.step",
        "model.glb",
        "motion.glb",
    ] {
        assert!(out.join(name).metadata().unwrap().len() > 0, "{name}");
    }
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn exhausted_attempt_budget_publishes_only_diagnostics() {
    let dir = fixture();
    let root = dir.path();
    let path = root.join("goals.json");
    let mut plan = read(&path);
    plan["max_attempts"] = json!(1);
    fs::write(path, plan.to_string()).unwrap();
    run(root, "cad engineer", false, false);
    let out = root.join("out");
    let report = read(&out.join("report.json"));
    assert_eq!(report["pass"], false);
    assert_eq!(report["attempts"].as_array().unwrap().len(), 1);
    assert_eq!(report["attempts"][0]["motion"]["checks"][0]["pass"], false);
    assert_eq!(fs::read_dir(out).unwrap().count(), 1);
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn manufacturing_can_drive_a_repair_without_motion_or_dimensional_checks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let design = json!({
        "version":1,"units":"mm","name":"Shim","parameters":{"thickness":1},
        "features":[{"id":"shim","op":"box","size_mm":[12,"$thickness",10]}]
    });
    let goals = json!({
        "max_attempts":2,"variables":{"thickness":{"min":1,"max":2,"step":1}},
        "manufacture":{"wall_mm":1.5,"overhang_deg":45}
    });
    fs::write(root.join("design.json"), design.to_string()).unwrap();
    fs::write(root.join("goals.json"), goals.to_string()).unwrap();
    run(root, "engineer", false, true);
    let report = read(&root.join("out/report.json"));
    assert_eq!(report["pass"], true);
    let attempts = &report["attempts"];
    assert_eq!(attempts[0]["manufacture"]["pass"], false);
    assert_eq!(attempts[1]["manufacture"]["pass"], true);
    assert_eq!(
        read(&root.join("out/design.json"))["parameters"]["thickness"].as_f64(),
        Some(2.)
    );
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn invalid_probe_is_skipped_and_verified_mass_drives_the_next_change() {
    let dir = fixture();
    let root = dir.path();
    let source = json!({
        "name":"Lightening trial","version":1,"units":"mm",
        "parameters":{"x":2,"height":{"$sub":[3,"$x"]}},
        "features":[{"id":"body","op":"box","size_mm":[10,"$height",10]}]
    });
    let plan = json!({
        "variables":{"x":{"min":1,"max":3,"step":1}},
        "checks":[{"part":"body","metric":"mass_g","density_g_cm3":2.7,"label":"Minimum mass","min":0.5}]
    });
    fs::write(root.join("design.json"), source.to_string()).unwrap();
    fs::write(root.join("goals.json"), plan.to_string()).unwrap();
    run(root, "engineer", false, true);
    let report = read(&root.join("out/report.json"));
    let attempts = &report["attempts"];
    assert_eq!(attempts[1]["failures"][0]["kind"], "invalid_candidate");
    assert_eq!(attempts[2]["parameters"]["x"], 1.);
    assert!((attempts[2]["checks"][0]["actual"].as_f64().unwrap() - 0.54).abs() < 1e-8);
    assert_eq!(report["pass"], true);
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn disjoint_output_cannot_pass_by_moving_just_its_first_component() {
    let dir = fixture();
    let root = dir.path();
    let source = json!({"version":1,"name":"Multi-solid","units":"mm",
        "parameters":{"pitch":10},
        "features":[{"op":"box","id":"seed","size_mm":[5,5,5]},
            {"op":"linear_pattern","id":"carriage","count":2,"target":"seed","step_mm":["$pitch",0,0]}]});
    let mut plan = read(&root.join("goals.json"));
    plan["max_attempts"] = json!(1);
    plan["checks"] = json!([]);
    plan["motion"]["checks"] = json!([{"kind":"travel","joint":"feed","min":0.01}]);
    plan["variables"] = json!({"pitch":{"min":8,"max":12,"step":1}});
    fs::write(root.join("design.json"), source.to_string()).unwrap();
    fs::write(root.join("goals.json"), plan.to_string()).unwrap();
    run(root, "engineer", false, false);
    let report = read(&root.join("out/report.json"));
    assert!(report["attempts"][0]["failures"][0]["reason"]
        .as_str()
        .unwrap()
        .contains("one solid"));
    assert!(!root.join("out/motion.glb").exists());
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn motion_can_drive_a_constrained_sketch_dimension() {
    let dir = fixture();
    let root = dir.path();
    // Pin the stop instead. Only the symmetric carriage sketch may change.
    let path = root.join("goals.json");
    let mut plan = read(&path);
    plan["variables"] = json!({"carriage_length":{"min":26,"max":30,"step":4}});
    plan["checks"] = json!([]);
    fs::write(path, plan.to_string()).unwrap();
    run(root, "cad engineer", false, true);

    let report = read(&root.join("out/report.json"));
    assert_eq!(report["attempt_count"], 2);
    assert_eq!(report["accepted_parameters"]["carriage_length"], 26.);
    let clearance = &report["attempts"][1]["motion"]["checks"][0];
    assert!((clearance["nearest"]["distance"].as_f64().unwrap() - 0.003).abs() < 1e-6);
    let history = read(&root.join("out/history.json"));
    assert_eq!(history["parameters"]["stop_x"].as_f64(), Some(45.));
    let outline = &history["features"][5]["solver"];
    assert_eq!(outline["status"], "fully_constrained");
    for (point, expected) in [("A", -13.), ("M", 0.), ("C", 13.)] {
        assert!((outline["points_mm"][point][0].as_f64().unwrap() - expected).abs() < 1e-7);
    }
}
