//! Feedback is persistent only by request. Keep all process-level storage tests
//! in private directories to avoid reading or writing user solutions.
#[path = "feedback_tools/memory.rs"]
mod memory;
#[path = "feedback_tools/replay.rs"]
mod replay;

use feta::{
    operations::{run, Fault},
    session::Session,
};
use serde_json::{json, Value};

const CONTEXT: &str = "rail-v1/PLA/X/0.2";

fn check(op: &str, args: Value) -> Result<Value, Fault> {
    let mut session = Session::default();
    let result = run(&mut session, op, args);
    assert_eq!(session.revision, 0);
    result
}

fn measurement() -> Value {
    json!({"parameter":"width_mm","targetMm":20,"toleranceMm":0.1,"measuredMm":[19.70,19.74],"uncertaintyMm":0.01})
}

fn assess(rows: Value) -> Value {
    check("validate_physical_prototype", json!({"measurements":rows})).unwrap()
}

fn close(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap() - expected).abs() < 1e-10,
        "{value} vs {expected}"
    );
}

#[test]
fn tolerance_boundary_uses_every_reading_and_its_uncertainty() {
    let mut row = measurement();
    row["measuredMm"] = json!([19.91, 20.09]);
    let pass = assess(json!([row]));
    assert_eq!(pass["pass"], true);
    close(&pass["checks"][0]["marginMm"], 0.);
    assert_eq!(pass["overrides"], json!({}));
    row["measuredMm"] = json!([19.91, 20.095]);
    let overlap = assess(json!([row]));
    assert_eq!(overlap["checks"][0]["status"], "inconclusive");
    assert_eq!(overlap["blocked"][0]["reason"], "uncertain_reading");
    row["measuredMm"] = json!([19.75, 20.25]);
    let mut second = measurement();
    second["parameter"] = json!("depth_mm");
    let fail = assess(json!([row, second]));
    assert_eq!(fail["pass"], false);
    close(&fail["checks"][0]["meanMm"], 20.);
    assert_eq!(fail["blocked"][0]["reason"], "scatter_exceeds_tolerance");
    assert_eq!(fail["overrides"], json!({}));
}

#[test]
fn axis_fit_uses_local_slope_and_rejects_extrapolation() {
    let mut row = measurement();
    row["measuredMm"] = json!([19.78, 19.78, 19.82]);
    row["calibration"] = json!({"nominalMm":[10,20,30],"measuredMm":[9.9,19.8,29.7]});
    let result = assess(json!([row]));
    close(&result["checks"][0]["scale"], 0.99);
    close(&result["checks"][0]["predictedWorstErrorMm"], 0.03);
    close(&result["overrides"]["width_mm"], 20. + 0.20 / 0.99);
    row["calibration"] = json!({"nominalMm":[10,20],"measuredMm":[9.9,19.8]});
    let outside = assess(json!([row]));
    assert_eq!(outside["blocked"][0]["reason"], "outside_calibration");
    row["calibration"] = json!({"nominalMm":[10,20,30],"measuredMm":[10,19,30]});
    assert_eq!(
        assess(json!([row]))["blocked"][0]["reason"],
        "scatter_exceeds_tolerance"
    );
}

#[test]
fn reject_bad_measurements_and_inconsistent_outcomes() {
    for (key, value) in [
        ("targetMm", json!(-1)),
        ("nominalMm", json!(null)),
        ("toleranceMm", json!(-1)),
        ("measuredMm", json!([])),
        ("measuredMm", json!([0])),
        ("measuredMm", json!(vec![20; 129])),
        ("uncertaintyMm", json!(-0.1)),
        ("parameter", json!(" ")),
        ("unexpected", json!(1)),
        ("calibration", json!({"nominalMm":[1,1],"measuredMm":[1,2]})),
        (
            "calibration",
            json!({"nominalMm":[1,2],"measuredMm":[1,2,3]}),
        ),
    ] {
        let mut row = measurement();
        row[key] = value;
        assert!(
            check("validate_physical_prototype", json!({"measurements":[row]})).is_err(),
            "{key}"
        );
    }
    for input in [
        json!([]),
        json!([measurement(), measurement()]),
        json!([null]),
        json!(vec![measurement(); 65]),
    ] {
        assert!(check("validate_physical_prototype", json!({"measurements":input})).is_err());
    }
    for args in [
        json!({"context":CONTEXT,"outcome":"accepted","measurements":[measurement()]}),
        json!({"context":CONTEXT,"notes":"qualitative only"}),
        json!({"context":CONTEXT,"outcome":"rejected"}),
        json!({"context":" ","outcome":"accepted","notes":"good"}),
        json!({"context":CONTEXT,"measurements":[measurement()],"maxCorrectionMm":11}),
    ] {
        assert!(check("learn_from_feedback", args).is_err());
    }
}
