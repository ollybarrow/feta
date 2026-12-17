#[path = "variant_tools/ranking.rs"]
mod ranking;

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
