use super::{block, near, plan, sample, scene};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

#[test]
fn grid_rebuilds_each_variant_and_filters_before_ranking() {
    let mut s = sample();
    let source = s.scene();
    let args = json!({
        "plan":plan(),"variables":{"length":[0.010,0.020],"height":[0.0005,0.0015,0.0025]},
        "manufacture":{"wallMm":1,"overhangDeg":45},
        "requirements":[{"metric":"span_x_mm","min":15}],
        "densityGcm3":2.5,
        "objectives":[{"metric":"mass_g","direction":"min"},{"metric":"span_y_mm","direction":"max"}],
        "includeScene":true,
    });
    let result = run(&mut s, "optimise_design", args.clone()).unwrap();
    assert_eq!(result["evaluated"], 6);
    assert_eq!(result["passed"], 2, "{result}");
    assert_eq!(result["pareto"].as_array().unwrap().len(), 2);
    assert_eq!(
        result["best"]["overrides"],
        json!({"height":0.0015,"length":0.020})
    );
    near(&result["best"]["values"][0], 0.75);
    near(&result["scene"]["parts"][0]["shape"]["center"][1], 0.00075);
    assert_eq!(s.scene(), source);
    assert_eq!(s.revision, 1);
    let mut reversed = args;
    reversed["objectives"].as_array_mut().unwrap().reverse();
    reversed["includeScene"] = json!(false);
    let other = run(&mut s, "optimise_design", reversed).unwrap();
    assert_eq!(other["best"]["overrides"]["height"], 0.0025);
    assert!(other.get("scene").is_none());
}

#[test]
fn comparison_orders_ties_and_excludes_failed_candidates() {
    let mut s = sample();
    let args = json!({
        "plan":plan(),
        "variants":[
            {"name":"invalid","overrides":{"height":-1}},
            {"name":"tall","overrides":{"height":0.003}},
            {"name":"current","overrides":{}},
            {"name":"narrow","scene":scene(vec![block("shim",0.,0.010,0.002)])},
            {"name":"same","overrides":{"height":0.002}}
        ],
        "requirements":[{"metric":"span_y_mm","max":2.5}],
        "objectives":[{"metric":"span_y_mm","direction":"max"},{"metric":"span_x_mm","direction":"min"}],
        "includeScene":true
    });
    let result = run(&mut s, "compare_variants", args.clone()).unwrap();
    assert_eq!(result["passed"], 3);
    assert_eq!(result["best"]["name"], "narrow");
    assert_eq!(result["ranking"][1]["name"], "current");
    assert_eq!(result["pareto"], json!(["narrow"]));
    assert!(result["ranking"][3]["error"].is_string());
    assert_eq!(result["ranking"][4]["failedRequirements"][0]["index"], 0);
    let mut impossible = args;
    impossible["requirements"][0]["max"] = json!(0);
    let result = run(&mut s, "compare_variants", impossible).unwrap();
    assert_eq!(result["pass"], false);
    assert_eq!(result["best"], Value::Null);
    assert!(result.get("scene").is_none());
}

#[test]
fn beam_load_is_a_fixed_acceptance_gate_before_mass_ranking() {
    let mut s = Session::default();
    s.put(serde_json::from_value(block("bar", 0., 0.2, 0.010)).unwrap())
        .unwrap();
    let load = json!({"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min",
        "loads":[{"at":1,"forceN":-10}],"material":"aluminum_6061_t6","maxDeflectionMm":1});
    let result=run(&mut s,"optimise_design",json!({
        "plan":{"parameters":{"depth":0.010},"dimensions":[{"part":"bar","path":"/shape/size/1","value":"$depth"}]},
        "variables":{"depth":[0.006,0.008,0.010]},
        "loadCase":load,
        "requirements":[{"metric":"safety_factor","min":3},{"metric":"peak_stress_mpa","max":40}],
        "objectives":[{"metric":"beam_mass_g","direction":"min"},{"metric":"max_deflection_mm","direction":"min"}]
    })).unwrap();
    assert_eq!(result["passed"], 2, "{result}");
    assert_eq!(result["best"]["overrides"]["depth"], 0.008);
    near(&result["best"]["values"][0], 43.2);
    near(&result["best"]["measurements"][1], 18.75);
    assert_eq!(
        result["ranking"][2]["loadCase"]["failures"],
        json!(["deflection"])
    );
    let report = run(&mut s, "verify_requirements", json!({"loadCase":load})).unwrap();
    near(&report["loadCase"]["massG"], 54.);
    assert_eq!(report["pass"], true);
    assert!(run(
        &mut s,
        "verify_requirements",
        json!({"loadCase":load,"densityGcm3":1.0})
    )
    .is_err());
}
