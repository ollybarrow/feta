#[path = "print_design_tools/process.rs"]
mod process;

use feta::{
    operations::{run, Fault},
    session::Session,
};
use serde_json::{json, Value};

fn calculate(op: &str, overrides: Value) -> Result<Value, Fault> {
    let mut session = Session::default();
    let name = format!("print_{op}");
    let descriptor = run(&mut session, "discover_tools", json!({"name":name})).unwrap();
    let mut args = descriptor["tool"]["inputSchema"]["examples"][0].clone();
    for (key, value) in overrides.as_object().unwrap() {
        args[key] = value.clone();
    }
    let result = run(&mut session, &name, args);
    assert_eq!(session.revision, 0);
    result
}

fn check(op: &str, overrides: Value) -> Value {
    calculate(op, overrides).unwrap_or_else(|e| panic!("{op} failed: {e:?}"))
}

fn near(actual: &Value, expected: f64) {
    assert!(
        (actual.as_f64().unwrap() - expected).abs() < 1e-8,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn measured_compensation_and_fit_account_for_bias() {
    let fit = check(
        "axis_calibration",
        json!({"nominalMm":[10,20,30],"measuredMm":[9.5,18.5,27.5],"targetMm":18.5}),
    );
    near(&fit["scale"], 0.9);
    near(&fit["offsetMm"], 0.5);
    near(&fit["cadMm"], 20.);
    near(&fit["rmsErrorMm"], 0.);
    assert_eq!(fit["extrapolated"], false);
    let clearance = check("fit_allowance", json!({}));
    near(&clearance["holeCadMm"], 8.42);
    near(&clearance["gapRangeMm"][1], 0.4);
    let shrink = check(
        "shrink_compensation",
        json!({"xMm":99,"xPercent":1,"yMm":102,"yPercent":-2}),
    );
    near(&shrink["cadMm"][0], 100.);
    near(&shrink["cadMm"][1], 100.);
    let steps = check("extruder_steps", json!({"stepsPerMm":400,"measuredMm":80}));
    near(&steps["stepsPerMm"], 500.);
    near(&steps["rotationDistanceScale"], 0.8);
    let flow = check(
        "flow_calibration",
        json!({"targetMm":1,"measuredMm":[0.9,1.0,1.1]}),
    );
    near(&flow["sampleStdDevMm"], 0.1);
    near(&flow["multiplier"], 1.);
}

#[test]
fn rotation_partial_rows_and_no_fit() {
    let grid = check(
        "bed_layout",
        json!({"bedWidthMm":100,"bedDepthMm":60,"widthMm":60,"depthMm":20,"gapMm":0,"marginMm":0,"copies":3}),
    );
    assert_eq!(grid["rotationDeg"], 90);
    assert_eq!(grid["capacity"], 5);
    assert_eq!(
        grid["centresMm"],
        json!([[30., 30.], [50., 30.], [70., 30.]])
    );
    let none = check("bed_layout", json!({"marginMm":120}));
    assert_eq!(none["unplaced"], 8);
    assert_eq!(none["centresMm"], json!([]));
    let tower = check("temperature_tower", json!({}));
    assert_eq!(tower["bands"][0]["firstLayer"], 5);
    assert_eq!(tower["bands"][5]["lastLayer"], 244);
    near(&tower["bands"][5]["temperatureC"], 200.);
    let cost = check("batch_cost", json!({"yieldPercent":50}));
    near(&cost["attemptsExpected"], 24.);
    near(
        &cost["totalCost"],
        24. * 0.038 * 25. + 30. * 1.2 + 3.6 * 0.25 + 5.,
    );
}

#[test]
fn printable_coupons_replay_with_one_solid_output() {
    for (op, len) in [
        ("hole_gauge", 6),
        ("thin_wall_coupon", 6),
        ("bridge_coupon", 0),
    ] {
        let result = check(op, json!({}));
        assert_eq!(result["samples"].as_array().unwrap().len(), len);
        let report = run(
            &mut Session::default(),
            "cad_history",
            json!({"design":result["design"]}),
        )
        .unwrap();
        assert_eq!(report["outputs"].as_array().unwrap().len(), 1);
        if len > 0 {
            let last = &result["samples"][len - 1];
            near(
                &last[if op == "hole_gauge" {
                    "diameterMm"
                } else {
                    "wallMm"
                }],
                if op == "hole_gauge" { 3.5 } else { 0.8 },
            );
        }
    }
}

#[test]
fn invalid_inputs_never_produce_fictitious_estimates() {
    for (op, args) in [
        ("flow_limit", json!({"layerMm":0.6})),
        ("spool_remaining", json!({"grossG":20})),
        ("axis_calibration", json!({"nominalMm":[2,2,2]})),
        ("axis_calibration", json!({"nominalMm":[2,4]})),
        ("flow_calibration", json!({"measuredMm":[1,[2]]})),
        ("flow_calibration", json!({"measuredMm":[-1,1]})),
        ("resin_cure", json!({"targetDepthMm":50000})),
        ("resin_cycle", json!({"baseLayers":501})),
        ("layer_schedule", json!({"heightMm":0.25})),
        ("fit_allowance", json!({"shaftBiasMm":-15})),
        ("bed_layout", json!({"copies":1025})),
        ("batch_cost", json!({"yieldPercent":0})),
        ("temperature_tower", json!({"stepC":-80})),
        ("hole_gauge", json!({"samples":33})),
    ] {
        assert!(calculate(op, args).is_err(), "{op}");
    }
}
