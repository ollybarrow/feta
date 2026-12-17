use super::{check, close, measurement, CONTEXT};
use serde_json::json;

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
