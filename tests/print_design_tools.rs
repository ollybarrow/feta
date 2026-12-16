use feta::{
    operations::{run, Fault},
    session::Session,
};
use serde_json::{json, Value};
use std::f64::consts::PI;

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
fn bead_area_volume_and_material_balance() {
    let area = 0.2 * 0.25 + PI * 0.01;
    let flow = check("flow_limit", json!({}));
    near(&flow["maxSpeedMmS"], 12. / area);
    let extrusion = check("extrusion_length", json!({}));
    near(&extrusion["massG"], area * 1.2 * 1.24);
    near(
        &extrusion["feedMm"],
        area * 1200. / (PI * 0.875_f64.powi(2)),
    );
    let spool = check("spool_remaining", json!({}));
    assert_eq!(spool["completeJobs"], 5);
    near(&spool["unusedG"], 40.);
    near(&spool["lengthM"], 440. / (PI * 0.875_f64.powi(2) * 1.24));
    let infill = check("infill_spacing", json!({}));
    near(&infill["pitchMm"], area / 0.04);
    let wall = check("wall_paths", json!({}));
    near(&wall["spacingMm"], (1.6 - 0.2 * (1. - PI / 4.)) / 4.);
    assert_eq!(wall["paths"], 4);
    let brim = check("brim", json!({"loops":1,"lineWidthMm":0.4}));
    near(&brim["pathMm"], 130. + 2. * PI * 0.3);
    let purge = check("purge", json!({}));
    near(&purge["massG"], 4.2 * 1.24 + 7.75 * 1.27);
}

#[test]
fn inclined_surfaces_layer_limits_and_toolpaths() {
    let layers = check(
        "layer_schedule",
        json!({"heightMm":1,"firstMm":0.25,"minMm":0.25,"maxMm":0.25}),
    );
    assert_eq!(layers["regularLayers"], 3);
    near(&layers["regularMm"], 0.25);
    let one = check("layer_schedule", json!({"heightMm":0.24}));
    assert_eq!(one["regularLayers"], 0);
    let step = check("stair_step", json!({"slopeDeg":60}));
    near(&step["normalErrorBoundMm"], 0.1);
    let angle = check("overhang", json!({"fromVerticalDeg":45,"lineWidthMm":0.4}));
    near(&angle["supportedPercent"], 50.);
    near(&angle["maxFromVerticalDeg"], 45.);
    let bridge = check("bridge_layout", json!({"maxPitchMm":0.4}));
    assert_eq!(bridge["strands"], 30);
    near(&bridge["pathMm"], 840.);
    let triangular = check(
        "acceleration_time",
        json!({"distanceMm":10,"accelerationMmS2":1000}),
    );
    near(&triangular["seconds"], 0.2);
    let trapezoid = check(
        "acceleration_time",
        json!({"distanceMm":100,"accelerationMmS2":1000}),
    );
    near(&trapezoid["seconds"], 0.7);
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
fn resin_exposure_and_motion() {
    let screen = check("resin_pixel", json!({}));
    near(&screen["pitchMicrons"][1], 35.);
    near(&screen["minFeatureMm"][0], 0.105);
    let cure = check("resin_cure", json!({"targetDepthMm":0.12,"exposureS":1}));
    near(&cure["depthMm"], 0.);
    near(&cure["targetExposureS"], 1.5 * std::f64::consts::E);
    let cycle = check("resin_cycle", json!({"layers":6,"retractMmS":5}));
    near(&cycle["totalS"], 150. + 2.5 + 6. + 36.);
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
