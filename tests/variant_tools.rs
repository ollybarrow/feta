use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn block(name: &str, x: f64, length: f64, thickness: f64) -> Value {
    json!({"name":name,"shape":{"type":"box","center":[x,0,0],"size":[length,thickness,0.010]}})
}

fn scene(parts: Vec<Value>) -> Value {
    json!({"version":1,"name":"Fixture","parts":parts})
}

fn sample() -> Session {
    let mut session = Session::default();
    session
        .load(serde_json::from_value(scene(vec![block("shim", 0., 0.020, 0.002)])).unwrap())
        .unwrap();
    session
}

fn plan() -> Value {
    json!({"parameters":{"length":0.020,"height":0.002,"half":{"$div":["$height",2]}},
    "dimensions":[
        {"part":"shim","path":"/shape/size/0","value":"$length"},
        {"part":"shim","path":"/shape/size/1","value":"$height"},
        {"part":"shim","path":"/shape/center/1","value":"$half"}
    ]})
}

fn near(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap() - expected).abs() < 1e-5 * expected.abs().max(1.),
        "{value} != {expected}"
    );
}

#[test]
fn measurements_use_millimetres_and_actual_closed_geometry() {
    let mut s = sample();
    s.put(serde_json::from_value(block("stop", 0.018, 0.010, 0.010)).unwrap())
        .unwrap();
    let req = json!({"densityGcm3":2.5,"costPerKg":30,"ifRevision":2,"requirements":[
        {"metric":"parts","min":2},
        {"metric":"span_x_mm","min":33,"max":33},
        {"metric":"span_z_mm","part":"shim","min":10,"max":10},
        {"metric":"area_mm2","part":"shim","max":520},
        {"metric":"volume_mm3","part":"shim","max":400},
        {"metric":"mass_g","part":"shim","min":1,"max":1},
        {"metric":"cost","max":0.105},
        {"metric":"clearance_mm","part":"shim","other":"stop","min":2.99},
        {"metric":"interference_pairs","max":0}
    ]});
    let result = run(&mut s, "verify_requirements", req.clone()).unwrap();
    assert_eq!(result["pass"], true, "{result}");
    assert_eq!(result["revision"], 2);
    for (check, expected) in result["checks"]
        .as_array()
        .unwrap()
        .iter()
        .zip([2., 33., 10., 520., 400., 1., 0.105, 3., 0.])
    {
        near(&check["actual"], expected);
    }
    let mut stale = req;
    stale["ifRevision"] = json!(1);
    assert_eq!(
        run(&mut s, "verify_requirements", stale).unwrap_err().code,
        "revision_conflict"
    );
}

#[test]
fn review_reports_containment_and_print_failures_independently() {
    let mut s = sample();
    let mut enclosed = block("insert", 0., 0.003, 0.0005);
    enclosed["shape"]["size"][2] = json!(0.003);
    s.put(serde_json::from_value(enclosed).unwrap()).unwrap();
    let report = run(
        &mut s,
        "review_design",
        json!({"requirements":[
            {"metric":"clearance_mm","part":"insert","other":"shim","min":0.1},
            {"metric":"triangles","max":23}
        ]}),
    )
    .unwrap();
    assert_eq!(report["pass"], false);
    assert_eq!(report["checks"][0]["actual"], 0.);
    assert_eq!(report["checks"][1]["reason"], "above_max");
    assert_eq!(report["interference"]["hits"][0]["kind"], "containment");
    assert_eq!(report["manufacture"]["pass"], false);
    assert!(report["recommendations"].as_array().unwrap().len() >= 3);
}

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
fn missing_geometry_and_open_sheets_cannot_meet_mass_goals() {
    let mut s = Session::default();
    let part = json!({"name":"sheet","shape":{"type":"mesh","positions":[[0,0,0],[1,0,0],[0,0,1]],"indices":[0,1,2]}});
    s.put(serde_json::from_value(part).unwrap()).unwrap();
    let out = run(
        &mut s,
        "verify_requirements",
        json!({"densityGcm3":1,"requirements":[
            {"metric":"mass_g","max":1},{"metric":"triangles","part":"unknown","max":10}
        ]}),
    )
    .unwrap();
    assert_eq!(out["pass"], false);
    for check in out["checks"].as_array().unwrap() {
        assert_eq!(check["actual"], Value::Null);
        assert_eq!(check["pass"], false);
        assert!(check["reason"].is_string());
    }
}

#[test]
fn rejects_bad_selectors_unbounded_search_and_derived_inputs() {
    let mut s = sample();
    for bad in [
        json!({"metric":"cost","max":2}),
        json!({"metric":"volume_mm3","min":10,"max":5}),
        json!({"metric":"mass_g","min":10}),
        json!({"metric":"span_y_mm","direction":"max"}),
        json!({"metric":"parts","part":"shim","min":1}),
        json!({"metric":"clearance_mm","part":"shim","other":"shim","min":1}),
        json!({"metric":"triangles","other":"shim","min":1}),
        json!({"metric":"triangles","part":null,"min":1}),
    ] {
        assert!(
            run(&mut s, "verify_requirements", json!({"requirements":[bad]})).is_err(),
            "{bad}"
        );
    }
    for variables in [
        json!({"half":[1,2]}),
        json!({"length":[0.1,0.1]}),
        json!({"height":[]}),
        json!({"height":[1]}),
        json!({"height":[1,2,3,4,5,6,7,8,9],"length":[1,2,3,4,5,6,7,8]}),
    ] {
        assert!(
            run(
                &mut s,
                "optimise_design",
                json!({"plan":plan(),"variables":variables,
                    "objectives":[{"metric":"mass_g","direction":"min"}],"densityGcm3":1
                })
            )
            .is_err(),
            "{variables}"
        );
    }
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
