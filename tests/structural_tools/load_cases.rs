use super::{approx, bar, load, EI, L};
use feta::operations::run;
use serde_json::json;

#[test]
fn cantilever_matches_closed_form_and_mirrors_on_reversed_support() {
    let mut s = bar();
    let mut args = load();
    for (support, at, force, root) in [("fixed_min", 1., -10., 0), ("fixed_max", 0., 10., 1)] {
        args["support"] = json!(support);
        args["loads"] = json!([{"at":at,"forceN":force}]);
        let out = run(&mut s, "simulate_load", args.clone()).unwrap();
        assert_eq!(out["pass"], true);
        assert_eq!(out["revision"], 1);
        assert_eq!(out["massG"], 54.);
        let peak = &out["criticalSection"];
        approx(&peak["at"], 1. - at);
        approx(&peak["sectionCenterM"][0], 0.25 + 0.1 * (1. - 2. * at));
        approx(&peak["vonMisesMpa"], 12.);
        approx(&out["safetyFactor"], 23.);
        approx(&out["signedPeakMm"], force * L.powi(3) / (3. * EI));
        approx(&out["maxSlopeRad"], force.abs() * L.powi(2) / (2. * EI));
        approx(&out["peakDeflectionAt"], at);
        approx(&out["reactions"][root]["forceN"], -force);
        approx(&out["reactions"][root]["momentNMm"], 2000.);
    }
    assert_eq!(s.revision, 1);
}

#[test]
fn central_load_on_two_supports_recovers_interior_deflection_even_when_ends_are_clamped() {
    let mut s = bar();
    for (support, divisor, moment) in [("simply_supported", 48., 0.), ("fixed_both", 192., 250.)] {
        let mut args = load();
        args["loads"][0]["at"] = json!(0.5);
        args["support"] = json!(support);
        let out = run(&mut s, "simulate_load", args).unwrap();
        approx(&out["peakDeflectionAt"], 0.5);
        approx(&out["maxDeflectionMm"], 10. * L.powi(3) / (divisor * EI));
        approx(&out["reactions"][0]["forceN"], 5.);
        approx(&out["reactions"][1]["forceN"], 5.);
        approx(&out["reactions"][0]["momentNMm"], moment);
        approx(&out["reactions"][1]["momentNMm"], -moment);
    }
}

#[test]
fn asymmetric_and_opposing_loads_have_distinct_stress_and_deflection_peaks() {
    let mut s = bar();
    let mut args = load();
    args["support"] = json!("simply_supported");
    args["loads"] = json!([{"at":0.25,"forceN":-10}]);
    let out = run(&mut s, "find_weak_points", args.clone()).unwrap();
    let t = (0.9375_f64 / 3.).sqrt();
    approx(&out["peakDeflectionAt"], 1. - t);
    approx(
        &out["signedPeakMm"],
        -10. * L.powi(3) * 0.25 * t * (0.9375 - t * t) / (6. * EI),
    );
    approx(&out["weakPoints"][0]["at"], 0.25);
    approx(&out["weakPoints"][0]["bendingMpa"], 2.25);
    args["loads"] = json!([{"at":0.75,"forceN":10},{"at":0.25,"forceN":-10}]);
    let out = run(&mut s, "find_weak_points", args).unwrap();
    approx(&out["reactions"][0]["forceN"], 5.);
    approx(&out["reactions"][1]["forceN"], -5.);
    assert_eq!(out["weakPoints"].as_array().unwrap().len(), 4);
    approx(&out["criticalSection"]["bendingMpa"], 1.5);
}
