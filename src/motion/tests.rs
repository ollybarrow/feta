use super::*;
use crate::inspect::part_bounds;
fn scene() -> Snapshot {
    serde_json::from_value(json!({"scene":{"name":"assembly","version":1,"parts":[
        {"name":"stop","shape":{"type":"box","center":[1,0,0],"size":[0.2,0.2,0.2]}},
        {"name":"slide","shape":{"type":"box","center":[0,0,0],"size":[0.2,0.2,0.2]}},
        {"name":"pin","shape":{"type":"box","center":[0,1,0],"size":[0.1,0.1,0.1]}}
    ]}}))
    .unwrap()
}
fn slide() -> Value {
    json!({"name":"feed","duration":1,"fps":20,"parameters":{"stroke":1},
        "repairs":[{"stroke":0.01},{"stroke":0.6}],
        "joints":[{"id":"feed","kind":"slider","axis":[2,0,0],"parts":["slide"],
            "limits":[0,1],"keys":[[0,0],[0.5,"$stroke"],[1,0]]}],
        "checks":[{"kind":"clearance","a":["slide"],"b":["stop"],"min":0.1,"probe":0.5},
            {"kind":"travel","joint":"feed","min":0.4},{"kind":"loop","max":0.000001}]})
}

#[test]
fn collision_then_undertravel_then_repair_and_replay() {
    for standard in [false, true] {
        let run = |p: &Value, r| animate(&scene(), p, &Bindings::new(), r, standard).unwrap();
        let failed = run(&slide(), false);
        assert!(failed.model.is_none());
        let ok = run(&slide(), true);
        assert_eq!(ok.report["repaired"], true);
        let a = &ok.report["attempts"];
        assert_eq!(a[0], failed.report["attempts"][0]);
        let contact = &a[0]["checks"][0]["nearest"];
        assert_eq!(contact["distance"], 0.0);
        assert_eq!(contact["a"], "slide");
        assert_eq!(contact["b"], "stop");
        assert_eq!(a[1]["checks"][1]["pass"], false);
        let gap = a[2]["checks"][0]["nearest"]["distance"].as_f64().unwrap();
        assert!((gap - 0.2).abs() < 1e-5);
        assert_eq!(ok.model, run(&ok.plan, false).model);
    }
}
#[test]
fn tests_are_immutable_during_retry() {
    let mut p = slide();
    p["checks"][1]["min"] = json!("$stroke");
    assert!(animate(&scene(), &p, &Bindings::new(), true, false)
        .err()
        .unwrap()
        .contains("repair 1"));
}
#[test]
fn wrong_rigs_rejected() {
    let mut p = slide();
    let rejected = |plan: &Value| animate(&scene(), plan, &Bindings::new(), false, false).is_err();
    for bad in [
        json!({"parent":"feed"}),
        json!({"parent":"absent"}),
        json!({"axis":[0,0,0]}),
        json!({"keys":[[0,1],[0,2]]}),
        json!({"parts":["absent"]}),
        json!({"unexpected":0}),
    ] {
        let mut bad_plan = p.clone();
        bad_plan["joints"][0]
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        assert!(rejected(&bad_plan));
    }
    let duplicate = p["joints"][0].clone();
    p["joints"].as_array_mut().unwrap().push(duplicate);
    p["joints"][1]["id"] = json!("twin");
    assert!(rejected(&p));
}
#[test]
fn link_follows_both_ends_on_tilted_parent() {
    let p = json!({"name":"spring","duration":1,"fps":10,"joints":[
      {"id":"spring","kind":"link","pivot":[0,0,0],"end":[0,1,0],"parent":"parent","to":"end","parts":["slide"]},
      {"id":"end","kind":"slider","parts":["pin"],"axis":[0,1,0],"drive":{"joint":"parent","ratio":0.01}},
      {"id":"parent","kind":"hinge","axis":[1,0,0],"pivot":[0,0,0],"parts":["stop"],"keys":[[0,0],[1,90]]}],
      "checks":[{"kind":"attachment","a":"slide","b":"pin","anchor":[0,1,0],"max":1e-6},
        {"kind":"attachment","a":"slide","b":"stop","anchor":[0,0,0],"max":1e-6},
        {"kind":"displacement","part":"pin","point":[0,1,0],"axis":[0,1,0],"min":0.9},
        {"kind":"travel","joint":"spring","min":0.9}]});
    let out = animate(&scene(), &p, &Bindings::new(), false, false).unwrap();
    let bytes = animation::pose(&out.model.unwrap(), 1.).unwrap();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), bytes).unwrap();
    let bounds = part_bounds(file.path()).unwrap();
    let slide = bounds.iter().find(|b| b.name == "slide").unwrap();
    assert!((slide.max[1] - 0.19).abs() < 1e-5);
    assert!((slide.max[2] - 0.1).abs() < 1e-5);
}
#[test]
fn limit_breach_between_regular_frames_and_spin_alias() {
    let mut p = slide();
    p["checks"] = json!([]);
    let j = &mut p["joints"][0];
    j["keys"] = json!([[0, 0], [0.023, 1.2], [0.025, 0]]);
    let result = animate(&scene(), &p, &Bindings::new(), false, false).unwrap();
    assert_eq!(
        result.report["attempts"][0]["joints"][0]["firstFailure"]["time"],
        0.023
    );
    assert!(result.model.is_none());
    p["joints"][0]["kind"] = json!("hinge");
    p["joints"][0]["pivot"] = json!([0, 0, 0]);
    p["joints"][0]["keys"] = json!([[0, 0], [0.05, 360]]);
    assert!(animate(&scene(), &p, &Bindings::new(), false, false).is_err());
}

#[test]
fn constraints_set_native_rest_geometry_and_replay_under_the_same_repair_policy() {
    let mut plan = slide();
    plan["constraints"] = json!([
        {"type":"align","target":"pin","reference":"stop","axis":"x"}
    ]);
    let out = animate(&scene(), &plan, &Bindings::new(), true, false).unwrap();
    assert!(out.model.is_some());
    assert_eq!(out.plan["constraints"], plan["constraints"]);
    let crate::model::Shape::Box { center, .. } = out.snapshot.scene.parts[2].shape else {
        panic!()
    };
    assert!((center[0] - 1.).abs() < 1e-6);
    let replay = animate(&scene(), &out.plan, &Bindings::new(), false, false).unwrap();
    assert_eq!(out.model, replay.model);
    assert!(animate_glb(&[], &[], &plan, &Bindings::new(), false).is_err());
    plan["constraints"][0]["offset"] = json!("$stroke");
    assert!(animate(&scene(), &plan, &Bindings::new(), true, false)
        .err()
        .unwrap()
        .contains("repair 1"));
}

#[test]
fn review_keeps_baked_drive_witnesses_and_reports_each_selection() {
    let plan = json!({"name":"drive","duration":1,"fps":1,
    "joints":[
        {"id":"payload","kind":"slider","parts":["slide"],"axis":[1,0,0],
            "drive":{"joint":"drive","ratio":1,"offset":0.1}},
        {"id":"drive","kind":"slider","parts":["pin"],"axis":[1,0,0],"keys":[[0,-2],[1,0]]}],
    "checks":[
        {"kind":"clearance","a":["slide"],"b":["stop"],"min":0.75,"probe":3},
        {"kind":"clearance","a":["pin"],"b":["stop"],"min":0.1,"probe":0.2}
    ]});
    let coarse = review::native(&scene(), &plan, 1).unwrap();
    let fine = review::native(&scene(), &plan, 4).unwrap();
    assert_eq!(fine["clearancePass"], false);
    assert_eq!(fine["tracks"][0]["pass"], false);
    assert_eq!(fine["tracks"][1]["pass"], true);
    assert_eq!(fine["tracks"][1]["closestIndex"], Value::Null);
    for i in 0..2 {
        let sample = &coarse["tracks"][0]["samples"][i];
        assert!(!sample.is_null());
        assert_eq!(sample, &fine["tracks"][0]["samples"][i * 4]);
    }
    let d = fine["tracks"][0]["samples"][2]["distance"]
        .as_f64()
        .unwrap();
    assert!((d - 1.7).abs() < 1e-5);
}

#[test]
fn review_rejects_excess_or_indistinguishable_substeps() {
    let mut plan = json!({"name":"dense","duration":120,"fps":120,
        "joints":[{"id":"slide","kind":"slider","parts":["slide"],"axis":[1,0,0],"keys":[[0,0],[120,1]]}],
        "checks":[{"kind":"clearance","a":["slide"],"b":["stop"],"min":0.01}]});
    assert!(review::native(&scene(), &plan, 2)
        .unwrap_err()
        .contains("budget"));
    plan["fps"] = json!(1);
    plan["joints"][0]["keys"][1] = json!([119.99999, 1]);
    assert!(review::native(&scene(), &plan, 4)
        .unwrap_err()
        .contains("precision"));
}
