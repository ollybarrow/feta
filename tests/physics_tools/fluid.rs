use super::{call, near};
use serde_json::json;
use std::f64::consts::PI;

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
