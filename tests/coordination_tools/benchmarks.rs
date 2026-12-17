use feta::{operations::run, session::Session};
use serde_json::json;

#[test]
fn seed_controls_tasks_and_scoring_uses_numeric_evidence() {
    let mut s = Session::default();
    let tasks = run(&mut s, "benchmark_agent", json!({"backend":"challenges"})).unwrap();
    assert!(!tasks.to_string().contains("expected"));
    assert_eq!(tasks["cases"].as_array().unwrap().len(), 8);
    let control = run(&mut s, "benchmark_agent", json!({})).unwrap();
    assert_eq!(control["challenges"]["cases"], tasks["cases"]);
    assert_eq!(control["scorePercent"], 100.);
    assert_eq!(control["record"]["answers"]["wire"]["awg"], 19);
    assert_eq!(control["record"]["answers"]["rail"]["floorMm"], 15.);
    assert_eq!(control["record"]["answers"]["beam"]["depthMm"], 8);
    let mut answers = control["record"]["answers"].clone();
    answers["rail"]["floorMm"] = json!("15");
    answers["tube"]["areaMm2"] = json!(1);
    answers["beam"]["deflectionMm"] = json!(0.803);
    answers["wire"]["awg"] = json!(19.0001);
    answers["commands"] = json!([{"op":"undo"}]);
    let report = run(
        &mut s,
        "benchmark_agent",
        json!({"backend":"submitted","answers":answers,"model":"agent-v1"}),
    )
    .unwrap();
    assert_eq!(report["passed"], 5, "{report}");
    assert_eq!(report["scorePercent"], 62.5);
    assert!(report["record"]["answers"].get("commands").is_none());
    let varied = run(&mut s, "benchmark_agent", json!({"seed":u32::MAX})).unwrap();
    assert_ne!(varied["challenges"]["cases"], tasks["cases"]);
    assert_eq!(varied["scorePercent"], 100.);
    assert_eq!(s.revision, 0);
}

#[test]
fn first_seed_matches_an_independent_solution_to_every_prompt() {
    // Fix the v1 problem set and check a submission derived without asking for
    // reference answers. Use the stated formulae, including units and rounding.
    let diameter = 0.127 * 92_f64.powf((36. - 19.) / 39.);
    let wire_drop = 4. * 0.017241 * 2. * 639. / (std::f64::consts::PI * diameter.powi(2) / 4.);
    let deflection = 4. * 9. * 199_f64.powi(3) / (69000. * 10. * 8_f64.powi(3));
    let report = run(
        &mut Session::default(),
        "benchmark_agent",
        json!({"backend":"submitted","seed":1,"model":"hand-check","answers":{
            "rail":{"lengthMm":(6 - 1) * 32 + 2 * 15,"floorMm":17 - 2},
            "tube":{"areaMm2":46 * 42 - 40 * 36,"perimeterMm":2 * (46 + 42 + 40 + 36)},
            "wire":{"awg":19,"dropMv":wire_drop},
            "gears":{"driverTeeth":26,"drivenTeeth":104},
            "bed":{"capacity":9,"rotationDeg":0},
            "fit":{"boreMm":10.48,"maxGapMm":0.47},
            "clearance":{"gapMm":3_f64.hypot(3.)},
            "beam":{"depthMm":8,"deflectionMm":deflection}
        }}),
    )
    .unwrap();
    assert_eq!(report["passed"], 8, "{}", report["cases"]);
}

#[test]
fn paired_comparisons_recompute_gains_and_losses() {
    let mut s = Session::default();
    let reference = run(&mut s, "benchmark_agent", json!({})).unwrap()["record"].take();
    let mut weaker = reference.clone();
    weaker["model"] = json!("trial");
    weaker["answers"]["gears"] = json!({"scorePercent":100,"pass":true});
    let mut better = reference.clone();
    better["model"] = json!("trial");
    let out = run(
        &mut s,
        "compare_benchmarks",
        json!({"records":[weaker,better,weaker]}),
    )
    .unwrap();
    assert_eq!(out["trend"][1]["gained"], json!(["gears"]));
    assert_eq!(out["trend"][1]["changePoints"], 12.5);
    assert_eq!(out["trend"][2]["lost"], json!(["gears"]));
    assert_eq!(out["trend"][2]["changePoints"], -12.5);
    assert_eq!(out["models"][0]["casePasses"]["gears"], 1);
    for (key, value) in [
        ("suite", json!("v2")),
        ("seed", json!(2)),
        ("answers", json!([])),
        ("scorePercent", json!(300)),
    ] {
        let mut bad = reference.clone();
        bad[key] = value;
        assert!(run(
            &mut s,
            "compare_benchmarks",
            json!({"records":[reference,bad]})
        )
        .is_err());
    }
    for bad in [
        json!({"backend":"submitted","model":"abc"}),
        json!({"seed":-1}),
        json!({"model":"label"}),
        json!({"backend":"worker","model":"bad alias"}),
        json!({"backend":"worker","model":"abc","answers":{}}),
        json!({"backend":"submitted","model":"feta-reference","answers":{}}),
    ] {
        assert!(run(&mut s, "benchmark_agent", bad).is_err());
    }
}
