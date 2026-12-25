use super::{run, Session};
use serde_json::json;

#[test]
fn tight_clearance_refines_only_the_intervals_that_need_it() {
    let mut session = Session::default();
    let op = "scene_fit_linkage";
    let schema = run(&mut session, "discover_tools", json!({"name":op})).unwrap();
    let mut request = schema["tool"]["inputSchema"]["examples"][0].clone();
    let basic = run(&mut session, op, request.clone()).unwrap();
    assert_eq!(basic["linkage"]["bores"].as_array().unwrap().len(), 6);

    // Unequal ground and coupler lengths. Reducing the clearance requires
    // extra keys where the connecting rod turns fast near a reversal.
    request["scene"]["parts"][1]["shape"]["origin"][0] = json!(100);
    request["couplerMm"] = json!(90);
    request["rockerMm"] = json!(40);
    request["swingDeg"] = json!(100);
    request["boreClearanceMm"] = json!(0.01);
    let proposal = run(&mut session, op, request.clone()).unwrap();
    let report = &proposal["linkage"];
    assert!((244..481).contains(&report["sampleCount"].as_u64().unwrap()));
    let bound = report["maxClosureMm"].as_f64().unwrap();
    assert!(bound <= 0.005);
    for bore in report["bores"].as_array().unwrap() {
        for key in ["nativeGapMm", "packedGapMm"] {
            assert!((0.01..=0.06).contains(&bore[key].as_f64().unwrap()));
        }
    }
    // Sample between keys, independently of the solver's angular bound.
    let mut plan = report["motion"].clone();
    plan["duration"] = json!(8);
    for joint in plan["joints"].as_array_mut().unwrap() {
        for key in joint["keys"].as_array_mut().unwrap() {
            key[0] = json!(4. * key[0].as_f64().unwrap());
        }
    }
    run(&mut session, "load", json!({"scene":proposal["scene"]})).unwrap();
    let result = run(
        &mut session,
        "simulate_motion",
        json!({"plan":plan,"includeModel":false}),
    )
    .unwrap();
    assert_eq!(result["report"]["pass"], true);
    let attempt = &result["report"]["attempts"][0];
    let miss = attempt["checks"][0]["distance"].as_f64().unwrap() * 1000.;
    assert!(miss > 0. && miss <= bound);
    assert!((attempt["joints"][1]["span"].as_f64().unwrap() - 100.).abs() < 1e-6);

    // These wider bars would collide even though the two circle
    // intersections still exist at every input angle.
    request["widthMm"] = json!(32);
    assert!(run(&mut session, op, request).is_err());
}
