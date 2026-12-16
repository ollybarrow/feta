use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::f64::consts::PI;

fn call(op: &str, args: Value) -> Value {
    run(&mut Session::default(), op, args).unwrap_or_else(|e| panic!("{op}: {e:?}"))
}

fn example(op: &str) -> Value {
    call("discover_tools", json!({"name":op}))["tool"]["inputSchema"]["examples"][0].clone()
}

fn near(actual: &Value, expected: f64) {
    let value = actual.as_f64().unwrap();
    assert!(
        (expected - value).abs() <= 1e-7 * expected.abs().max(1.),
        "expected {expected}, got {value}"
    );
}

#[test]
fn examples_are_read_only_and_guarded_by_revision() {
    let mut s = Session::default();
    for op in [
        "simulate_fea",
        "simulate_thermal",
        "simulate_fluid",
        "simulate_dynamics",
    ] {
        let mut args = example(op);
        args["ifRevision"] = json!(0);
        let result = run(&mut s, op, args.clone()).unwrap();
        assert_eq!(result["revision"], 0);
        assert_eq!(result["pass"], true, "{op}");
        assert!(result["assumptions"]
            .as_array()
            .is_some_and(|v| !v.is_empty()));
        args["ifRevision"] = json!(1);
        assert_eq!(run(&mut s, op, args).unwrap_err().code, "revision_conflict");
        assert_eq!(s.revision, 0);
    }
}

#[test]
fn truss_triangle_recovers_signed_forces_reactions_and_external_work() {
    let op = "simulate_fea";
    let mut request = example(op);
    request["allowableStressMpa"] = json!(12);
    let out = call(op, request);
    assert_eq!(out["pass"], false);
    assert_eq!(out["failures"], json!(["stress"]));
    near(&out["elements"][0]["axialForceN"], 100.);
    near(&out["elements"][1]["axialForceN"], -100. * 2_f64.sqrt());
    near(&out["elements"][2]["stressMpa"], -10. * 2_f64.sqrt());
    near(
        &out["nodes"][1]["displacementMm"][0],
        100. * 200. / (70000. * 10.),
    );
    near(&out["nodes"][0]["reactionN"][1], 100.);
    near(&out["nodes"][1]["reactionN"][1], 100.);
    let dy = out["nodes"][2]["displacementMm"][1].as_f64().unwrap();
    near(&out["strainEnergyNmm"], -0.5 * 200. * dy);
    near(&out["residualN"], 0.);
}

#[test]
fn truss_support_load_and_large_deformation() {
    let result = call(
        "simulate_fea",
        json!({
            "nodes":[{"xyMm":[0,0],"fixed":[true,true],"loadN":[1,2]},
                {"xyMm":[100,0],"fixed":[false,true],"loadN":[20,3]}],
            "elements":[{"a":0,"b":1,"areaMm2":1,"youngsModulusMpa":1000}]
        }),
    );
    near(&result["nodes"][0]["reactionN"][0], -21.);
    near(&result["nodes"][0]["reactionN"][1], -2.);
    near(&result["nodes"][1]["reactionN"][1], -3.);
    near(&result["maxDisplacementMm"], 2.);
    assert_eq!(result["failures"], json!(["small_displacement_assumption"]));
}

#[test]
fn thermal_balance_includes_multiple_baths_and_boundary_heat_sources() {
    let mut equal = example("simulate_thermal");
    equal["maxTemperatureC"] = json!(56);
    assert_eq!(call("simulate_thermal", equal)["pass"], true);
    let out = call(
        "simulate_thermal",
        json!({
            "nodes":[{"fixedC":20,"powerW":3},{"powerW":12},{"fixedC":40}],
            "links":[{"a":0,"b":1,"resistanceKPerW":5},{"a":1,"b":2,"resistanceKPerW":5}],
            "maxTemperatureC":59
        }),
    );
    near(&out["nodes"][1]["temperatureC"], 60.);
    near(&out["nodes"][0]["boundarySupplyW"], -11.);
    near(&out["nodes"][2]["boundarySupplyW"], -4.);
    near(&out["links"][0]["heatFlowW"], -8.);
    near(&out["links"][1]["heatFlowW"], 4.);
    near(&out["residualW"], 0.);
    assert_eq!(out["pass"], false);
}

#[test]
fn fluid_parallel_paths_obey_poiseuille_and_signed_mass_conservation() {
    let out = call(
        "simulate_fluid",
        json!({
            "densityKgM3":1000,"viscosityPaS":0.001,
            "nodes":[{"pressurePa":500},{"sourceMlS":1.7}],
            "pipes":[{"a":1,"b":0,"diameterMm":4,"lengthMm":500},{"a":0,"b":1,"diameterMm":2,"lengthMm":500}]
        }),
    );
    let drop = 128. * 0.001 * 0.5 * 1e-7 / (PI * 0.002_f64.powi(4));
    near(&out["pipes"][0]["flowMlS"], 1.6);
    near(&out["pipes"][1]["flowMlS"], -0.1);
    near(&out["nodes"][1]["pressurePa"], 500. + drop);
    near(&out["nodes"][0]["boundarySupplyMlS"], -1.7);
    near(&out["dissipationW"], 1.7e-6 * drop);
    near(&out["residualMlS"], 0.);
    assert_eq!(out["pipes"][1]["regime"], "laminar");
}

#[test]
fn fluid_turbulent_head_loss_matches_haaland_with_minor_losses() {
    let mut args = json!({
        "densityKgM3":1000,"viscosityPaS":0.001,
        "nodes":[{"pressurePa":0},{"sourceMlS":25.*PI}],
        "pipes":[{"a":1,"b":0,"diameterMm":10,"lengthMm":1000,"lossFactor":2,"roughnessMm":0.01}],
        "maxVelocityMS":0.5
    });
    let out = call("simulate_fluid", args.clone());
    let inverse = -1.8 * ((0.001_f64 / 3.7).powf(1.11) + 6.9 / 10000.).log10();
    let drop = 500. * (100. / inverse.powi(2) + 2.);
    near(&out["pipes"][0]["reynolds"], 10000.);
    near(&out["pipes"][0]["velocityMS"], 1.);
    near(&out["pipes"][0]["pressureDropPa"], drop);
    assert_eq!(out["pipes"][0]["regime"], "turbulent");
    assert_eq!(out["failures"], json!(["velocity"]));
    args["nodes"][1]["sourceMlS"] = json!(7.5 * PI);
    let out = call("simulate_fluid", args);
    assert_eq!(out["failures"], json!(["transition"]));
}

#[test]
fn dynamics_detects_excursion_between_output_samples() {
    // One revolution of a linear torsional oscillator, starting at rest angle.
    let out = call(
        "simulate_dynamics",
        json!({
            "massKg":1,"comRadiusMm":100,"inertiaKgM2":1,
            "gravityMS2":0,"springNmRad":4,"initialSpeedRadS":2,
            "durationS":PI,"samples":2,"maxAbsAngleDeg":55
        }),
    );
    assert_eq!(out["samples"].as_array().unwrap().len(), 2);
    assert!(out["samples"][1]["angleDeg"].as_f64().unwrap().abs() < 1e-5);
    near(&out["samples"][1]["speedRadS"], 2.);
    near(&out["maxEnergyResidualJ"], 0.);
    assert!(out["peakAbsAngleDeg"].as_f64().unwrap() > 57.);
    assert_eq!(out["failures"], json!(["angle"]));
}

#[test]
fn dynamics_motor_work_viscous_loss_and_pendulum_restoring_force() {
    let out = call(
        "simulate_dynamics",
        json!({
            "massKg":1,"comRadiusMm":200,"inertiaKgM2":0.5,
            "gravityMS2":0,"dampingNmsRad":1,"driveTorqueNm":2,
            "durationS":1,"samples":3
        }),
    );
    let last = &out["samples"][2];
    near(&last["speedRadS"], 2. * (1. - (-2_f64).exp()));
    near(&last["driveWorkJ"], 2. * (1. + (-2_f64).exp()));
    near(
        &last["dissipatedJ"],
        last["driveWorkJ"].as_f64().unwrap() - last["mechanicalEnergyJ"].as_f64().unwrap(),
    );
    let pendulum = call("simulate_dynamics", example("simulate_dynamics"));
    near(&pendulum["samples"][0]["accelerationRadS2"], -9.80665 * 2.);
    near(&pendulum["samples"][0]["centerMm"][0], 100.);
}

#[test]
fn singular_models_invalid_data_and_excessive_work_are_rejected() {
    let mut s = Session::default();
    for (op, path, value) in [
        ("simulate_fea", "/nodes/1/fixed", json!([false, false])),
        ("simulate_fea", "/nodes/0/xyMm", json!([100, 100])),
        ("simulate_fea", "/nodes/0/xyMm", json!([1e100, 0])),
        ("simulate_fea", "/elements/0/b", json!(8)),
        ("simulate_fea", "/elements/1/areaMm2", json!(0)),
        ("simulate_fea", "/elements", json!(vec![json!({}); 513])),
        ("simulate_thermal", "/nodes/0", json!({"fixedC":null})),
        ("simulate_thermal", "/nodes/2", json!({"power":3})),
        ("simulate_thermal", "/nodes/2/powerW", json!(-200)),
        ("simulate_thermal", "/nodes/0", json!([5, 2])),
        ("simulate_thermal", "/links/0/resistanceKPerW", json!(-2)),
        (
            "simulate_fluid",
            "/pipes/0",
            json!({"a":0,"b":1,"diameterMm":2,"lengthMm":1,"roughnessMm":2}),
        ),
        (
            "simulate_fluid",
            "/nodes",
            json!([{"pressurePa":1},{},{},{},{}]),
        ),
        ("simulate_fluid", "/viscosityPaS", json!(0)),
        ("simulate_dynamics", "/inertiaKgM2", json!(0.01)),
        ("simulate_dynamics", "/durationS", json!(-1)),
        ("simulate_dynamics", "/samples", json!(1026)),
        ("simulate_dynamics", "/dampingNmsRad", json!(1e8)),
    ] {
        let mut request = example(op);
        *request.pointer_mut(path).unwrap() = value;
        assert!(
            run(&mut s, op, request).is_err(),
            "{op} allowed invalid {path}"
        );
    }
}
