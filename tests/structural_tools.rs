//! Closed-form references for the three read-only structural agent tools.
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn bar() -> Session {
    let mut s = Session::default();
    run(&mut s, "put", json!({"part":{"name":"bar","shape":{"type":"box","center":[0.25,1,2],"size":[0.2,0.01,0.01]}}})).unwrap();
    s
}

fn load() -> Value {
    json!({"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min",
        "loads":[{"at":1,"forceN":-10}],"material":"aluminum_6061_t6","ifRevision":1})
}

fn approx(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap() - expected).abs() < 1e-8 * expected.abs().max(1.),
        "got {value}, expected {expected}"
    );
}

const L: f64 = 200.;
const EI: f64 = 69000. * 10000. / 12.;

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

#[test]
fn neutral_axis_shear_and_limits_drive_failure_advice() {
    let mut s = bar();
    let mut args = load();
    args["loads"][0]["at"] = json!(0.01);
    args["material"] =
        json!({"name":"Sample","youngsModulusMpa":2500,"strengthMpa":0.3,"densityKgM3":1200});
    let out = run(&mut s, "find_weak_points", args.clone()).unwrap();
    assert_eq!(out["pass"], false);
    assert_eq!(out["failures"], json!(["strength"]));
    assert_eq!(out["criticalSection"]["criticalFibres"], "neutral_axis");
    approx(&out["criticalSection"]["vonMisesMpa"], 0.15 * 3_f64.sqrt());
    assert!(out["advice"][0].as_str().unwrap().contains("shear"));
    args["maxDeflectionMm"] = json!(0.25);
    args["maxMassG"] = json!(5);
    args["loads"] = json!([{"at":1,"forceN":-100}]);
    let out = run(&mut s, "simulate_load", args).unwrap();
    assert_eq!(
        out["failures"],
        json!(["strength", "deflection", "mass", "outside_linear_range"])
    );
}

#[test]
fn suggestions_rank_only_eligible_materials_and_explain_empty_result() {
    let mut s = bar();
    let mut args = load();
    args.as_object_mut().unwrap().remove("material");
    args["maxDeflectionMm"] = json!(1.);
    let out = run(&mut s, "suggest_material", args.clone()).unwrap();
    assert_eq!(out["recommended"], "aluminum_6061_t6");
    assert_eq!(out["candidates"].as_array().unwrap().len(), 5);
    assert_eq!(out["candidates"][0]["pass"], true);
    assert_eq!(out["candidates"][2]["pass"], false);
    args["objective"] = json!("min_deflection");
    args["materials"] = json!(["pla", "steel_s235", "aluminum_6061_t6"]);
    let out = run(&mut s, "suggest_material", args.clone()).unwrap();
    assert_eq!(out["recommended"], "steel_s235");
    args["maxMassG"] = json!(10);
    let out = run(&mut s, "suggest_material", args).unwrap();
    assert_eq!(out["pass"], false);
    assert!(out["recommended"].is_null());
    assert!(out["candidates"][0]["failures"]
        .as_array()
        .unwrap()
        .contains(&json!("mass")));
    assert_eq!(s.revision, 1);
}

#[test]
fn invalid_loads_supports_materials_and_stale_requests_are_rejected() {
    let mut s = bar();
    for (key, bad) in [
        ("support", json!("free")),
        ("loadAxis", json!("x")),
        ("spanAxis", json!("z")),
        ("loads", json!([])),
        ("loads", json!([[1, -10]])),
        ("loads", json!([{"at":-1,"forceN":-2}])),
        ("loads", json!([{"at":0,"forceN":-2}])),
        ("loads", json!([{"at":1,"forceN":2},{"at":1,"forceN":-2}])),
        ("material", json!("no_such_metal")),
        (
            "material",
            json!({"name":"m","youngsModulusMpa":0,"strengthMpa":1,"densityKgM3":1}),
        ),
        ("maxDeflectionMm", json!(-1)),
        ("safetyFactor", json!(0.9)),
        ("part", json!("missing")),
        ("ifRevision", json!(0)),
    ] {
        let mut args = load();
        args[key] = bad;
        assert!(run(&mut s, "simulate_load", args).is_err(), "{key}");
    }
    assert_eq!(s.revision, 1);
}

#[test]
fn imported_mesh_must_actually_cover_all_six_faces() {
    let mut s = bar();
    let mesh = s.meshes()[0];
    let mut shape = json!({"type":"mesh","positions":mesh.positions,"normals":mesh.normals,"indices":mesh.indices});
    let mut args = load();
    args.as_object_mut().unwrap().remove("ifRevision");
    run(&mut s, "put", json!({"part":{"name":"bar","shape":shape}})).unwrap();
    let out = run(&mut s, "simulate_load", args.clone()).unwrap();
    assert_eq!(out["section"]["source"], "cuboid_mesh");
    // Same bounds, corners and triangle count. One triangle is duplicated and one missing.
    for i in 0..3 {
        shape["indices"][i] = shape["indices"][i + 3].clone();
    }
    run(&mut s, "put", json!({"part":{"name":"bar","shape":shape}})).unwrap();
    assert!(run(&mut s, "simulate_load", args).is_err());
}

#[test]
fn changing_the_load_axis_uses_the_corresponding_section_inertia() {
    let mut s = Session::default();
    let part = json!({"name":"bar","shape":{"type":"box","size":[0.2,0.01,0.02]}});
    run(&mut s, "put", json!({"part":part})).unwrap();
    let mut args = load();
    let y = run(&mut s, "simulate_load", args.clone()).unwrap();
    args["loadAxis"] = json!("z");
    let z = run(&mut s, "simulate_load", args).unwrap();
    approx(&y["section"]["inertiaMm4"], 20. * 10_f64.powi(3) / 12.);
    approx(&z["section"]["inertiaMm4"], 10. * 20_f64.powi(3) / 12.);
    approx(
        &z["maxDeflectionMm"],
        y["maxDeflectionMm"].as_f64().unwrap() / 4.,
    );
    approx(&z["criticalSection"]["bendingMpa"], 3.);
    approx(&y["criticalSection"]["bendingMpa"], 6.);
}
