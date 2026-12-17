use super::{cli, file, inspect, lead};
use feta::{operations, session::Session};
use serde_json::json;
use std::fs;

#[test]
fn missing_and_duplicate_pins_and_bad_dimensions_fail_before_publication() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    for (path, value) in [
        ("/wires/0/to", json!("J2.X")),
        ("/wires/0/to", json!("J1.1")),
        ("/wires/0/from", json!("J1.2")),
        ("/connectors/0/pins", json!(["1", "1"])),
        ("/connectors/0/exit", json!([0, 0, 0])),
        ("/connectors/0/kind", json!("fake")),
        ("/wires/0/color", json!("#red")),
        ("/wires/1/diameter_mm", json!(0.15)),
        ("/wires/1/awg", json!(48)),
        ("/wires/1/name", json!("W1")),
        ("/connectors/1/name", json!("J1")),
        ("/version", json!(2)),
    ] {
        let mut bad = lead();
        *bad.pointer_mut(path).unwrap() = value;
        file(d, "bad.json", &bad);
        cli(d, &["bad.json", "-o", "bad"], false);
        assert!(!d.join("bad").exists());
    }
    fs::write(d.join("bad.json"), br#"{"name":"a","name":"b"}"#).unwrap();
    cli(d, &["check", "bad.json"], false);
}

#[test]
fn splice_joins_continuity_but_wire_crossings_do_not() {
    let mut plan = json!({"version":1,"name":"junction","connectors":[
        {"name":"S","kind":"splice","pins":3,"at_mm":[0,0,0],"exit":[1,0,0]},
        {"name":"J","kind":"anchor","pins":3,"pitch_mm":5.08,"at_mm":[50,0,0],"exit":[-1,0,0]}],
        "wires":[{"name":"A","from":"S.1","to":"J.3","net":"Sense"},
        {"name":"B","from":"S.2","to":"J.2"}]});
    let report = inspect(plan.clone()).unwrap();
    assert_eq!(report["nets"].as_array().unwrap().len(), 1);
    assert_eq!(report["wires"][1]["net"], "Sense");
    assert_eq!(report["connectors"][0]["pins"][2]["net"], "Sense");
    assert!(report["connectors"][1]["pins"][0]["net"].is_null());
    plan["wires"][1]["net"] = json!("Other");
    assert!(inspect(plan)
        .unwrap_err()
        .message
        .contains("conflicting nets"));
    let mut cross = lead();
    cross["wires"][0]["to"] = json!("J2.1");
    cross["wires"][1]["to"] = json!("J2.2");
    let report = inspect(cross).unwrap();
    assert_eq!(report["pass"], false);
    assert!(report["warnings"].to_string().contains("overlap"));
    assert_eq!(report["nets"].as_array().unwrap().len(), 2);
}

#[test]
fn pin_expectations_detect_conflicts_and_disconnected_nets() {
    let mut p = lead();
    p["connectors"][0]["pin_nets"] = json!({"1":"Return"});
    assert!(inspect(p).unwrap_err().message.contains("conflicting nets"));
    let mut p = lead();
    p["wires"][1]["net"] = json!("Signal");
    assert!(inspect(p).unwrap()["warnings"]
        .to_string()
        .contains("disconnected"));
    let mut p = lead();
    p["wires"].as_array_mut().unwrap().pop();
    p["connectors"][0]["pin_nets"] = json!({"2":"Return"});
    assert!(inspect(p).unwrap()["warnings"]
        .to_string()
        .contains("has no wire"));
}

#[test]
fn mounting_follows_host_without_mutating_session() {
    let mut session = Session::default();
    let part = json!({"name":"base","color":"#114578","shape":{"type":"box","center":[-0.04,0,0],"size":[0.01,0.02,0.03]}});
    operations::run(&mut session, "put", json!({"part":part})).unwrap();
    let mut p = lead();
    p["connectors"][0]["part"] = json!("base");
    p["connectors"][0]["at_mm"] = json!([5, 0, 0]);
    let err =
        operations::run(&mut session, "wiring", json!({"plan":p,"ifRevision":0})).unwrap_err();
    assert_eq!(err.code, "revision_conflict");
    let result = operations::run(&mut session, "wiring", json!({"plan":p,"ifRevision":1})).unwrap();
    assert!((result["total_route_mm"].as_f64().unwrap() - 140.).abs() < 0.001);
    assert_eq!(result["scene"]["parts"][0]["name"], "base");
    assert_eq!(session.revision, 1);
    assert_eq!(session.meshes().len(), 1);
    p["wires"][1]["name"] = json!("base");
    let err = operations::run(&mut session, "wiring", json!({"plan":p})).unwrap_err();
    assert!(err.message.contains("replace"));
}
