//! Feedback is persistent only by request. Keep all process-level storage tests
//! in private directories to avoid reading or writing user solutions.
use feta::{
    operations::{run, Fault},
    session::Session,
};
use serde_json::{json, Value};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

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
fn replay_rechecks_bounds_profile_and_original_parameters() {
    let mut row = measurement();
    row["nominalMm"] = json!(20.1);
    let trial = check(
        "learn_from_feedback",
        json!({"context":CONTEXT,"measurements":[row]}),
    )
    .unwrap();
    assert_eq!(trial["persisted"], false);
    assert_eq!(trial["feedback"]["outcome"], "rejected");
    let args = json!({"context":CONTEXT,"feedback":trial["feedback"],"parameters":{"width_mm":20.1,"unused":42}});
    let corrected = check("apply_feedback", args.clone()).unwrap();
    assert_eq!(corrected["requiresRetest"], true);
    close(&corrected["parameters"]["width_mm"], 20.38);
    assert_eq!(corrected["parameters"]["unused"], 42);
    let mut stale = args.clone();
    stale["parameters"] = corrected["parameters"].clone();
    assert!(check("apply_feedback", stale).is_err());
    for limit in [0., 0.1] {
        let mut stricter = args.clone();
        stricter["maxCorrectionMm"] = json!(limit);
        let error = check("apply_feedback", stricter).unwrap_err();
        assert_eq!(error.code, "feedback_blocked");
        assert_eq!(
            error.report.unwrap()["blocked"][0]["reason"],
            "correction_limit"
        );
    }
    let mut modified = args.clone();
    modified["feedback"]["maxCorrectionMm"] = json!(0.1);
    modified["maxCorrectionMm"] = json!(1.0);
    assert_eq!(
        check("apply_feedback", modified).unwrap_err().code,
        "feedback_blocked"
    );
    for (field, value) in [
        ("context", json!("rail-v2/PETG/X/0.2")),
        ("parameters", json!({"other":20.1})),
        ("parameters", json!({"width_mm":"$formula"})),
        ("design", json!({})),
        ("id", json!("solution-1")),
    ] {
        let mut modified = args.clone();
        modified[field] = value;
        assert!(check("apply_feedback", modified).is_err());
    }
    for (field, value) in [
        ("version", json!(2)),
        ("outcome", json!("accepted")),
        ("overrides", json!({"x":44})),
    ] {
        let mut modified = args.clone();
        modified["feedback"][field] = value;
        assert!(check("apply_feedback", modified).is_err());
    }
}

#[test]
fn cad_edits_keep_formulas_and_recheck_dimension_constraints() {
    let trial = check(
        "learn_from_feedback",
        json!({"context":CONTEXT,"measurements":[measurement()]}),
    )
    .unwrap();
    let mut args = json!({"context":CONTEXT,"feedback":trial["feedback"],"design":{
        "version":1,"units":"mm","name":"Gauge","parameters":{"width_mm":20,"twice":{"$mul":["$width_mm",2]}},
        "features":[{"id":"base","op":"box","size_mm":["$width_mm",10,"$twice"],"center_mm":[0,0,0]}]
    }});
    let edited = check("apply_feedback", args.clone()).unwrap();
    close(&edited["design"]["parameters"]["width_mm"], 20.28);
    assert_eq!(
        edited["design"]["parameters"]["twice"],
        args["design"]["parameters"]["twice"]
    );
    let history = check("cad_history", json!({"design":edited["design"]})).unwrap();
    close(&history["parameters"]["twice"], 40.56);
    args["design"]["constraints"] =
        json!([{"label":"Width limit","left":"$width_mm","op":"<=","right":20.2}]);
    let error = check("apply_feedback", args).unwrap_err();
    assert_eq!(error.code, "dimension_constraint");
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

fn server(dir: &Path, messages: &[Value]) -> Vec<Value> {
    let mut process = Command::new(env!("CARGO_BIN_EXE_feta"))
        .arg("serve")
        .env("FETA_MEMORY_DIR", dir)
        .env("FETA_UPDATE_CHECK", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    for message in messages {
        writeln!(process.stdin.as_mut().unwrap(), "{message}").unwrap();
    }
    let result = process.wait_with_output().unwrap();
    assert!(result.status.success());
    let replies: Vec<Value> = String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), messages.len());
    replies
}

#[test]
fn opt_in_memory_survives_restart_and_is_scoped_to_the_store() {
    let tmp = tempfile::tempdir().unwrap();
    let first = tmp.path().join("first");
    let second = tmp.path().join("second");
    let trial = json!({"op":"learn_from_feedback","args":{"context":CONTEXT,"measurements":[measurement()],"notes":"tight gauge"}});
    let preview = server(&first, std::slice::from_ref(&trial));
    assert_eq!(preview[0]["result"]["persisted"], false);
    assert!(!first.exists());
    let mut trial = trial;
    trial["args"]["persist"] = json!(true);
    let out = server(
        &first,
        &[
            trial.clone(),
            json!({"op":"learn_from_feedback","args":{"context":CONTEXT,"outcome":"accepted","notes":"Latch test passed","persist":true}}),
            json!({"op":"remember_solution","args":{"title":"Generic","solution":"Check the rail"}}),
        ],
    );
    for (i, reply) in out.iter().enumerate() {
        assert_eq!(
            reply["result"]["id"],
            format!("solution-{}", i + 1),
            "{reply}"
        );
    }
    let search = json!({"op":"retrieve_feedback","args":{"context":CONTEXT,"outcome":"rejected","query":"TIGHT"}});
    let get = json!({"op":"retrieve_feedback","args":{"id":"solution-1"}});
    let replay = json!({"op":"apply_feedback","args":{"id":"solution-1","context":CONTEXT,"parameters":{"width_mm":20}}});
    let mut qualitative = replay.clone();
    qualitative["args"]["id"] = json!("solution-2");
    let read = server(
        &first,
        &[
            search.clone(),
            get.clone(),
            replay,
            qualitative,
            json!({"op":"retrieve_feedback","args":{"id":"solution-3"}}),
            json!({"op":"retrieve_feedback","args":{"id":"solution-1","limit":1}}),
            json!({"op":"retrieve_feedback","args":{}}),
        ],
    );
    assert_eq!(read[0]["result"]["total"], 1);
    assert_eq!(read[0]["result"]["matches"][0]["id"], "solution-1");
    assert_eq!(
        read[1]["result"]["feedback"],
        preview[0]["result"]["feedback"]
    );
    close(&read[2]["result"]["parameters"]["width_mm"], 20.28);
    for item in &read[3..6] {
        assert_eq!(item["ok"], false);
    }
    assert_eq!(read[6]["result"]["total"], 2);
    let isolated = server(&second, &[search, get.clone()]);
    assert_eq!(isolated[0]["result"]["total"], 0);
    assert_eq!(isolated[1]["ok"], false);
    assert!(!second.exists());
    for reply in server(Path::new("off"), &[trial, get]) {
        assert_eq!(reply["ok"], false);
    }
}
