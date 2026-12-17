use super::{call, example, rejects};
use serde_json::json;

#[test]
fn diagnosis_reproduces_regressions_and_preserves_measurement_status() {
    let mut a = example("investigate_failure");
    a["physical"] = json!({"measurements":[{"parameter":"thickness","targetMm":4,"toleranceMm":0.1,"measuredMm":[2.0,2.1]}]});
    let report = call("investigate_failure", a.clone());
    assert_eq!(report["baseline"]["pass"], true);
    assert_eq!(report["findings"][0]["regression"], true);
    assert_eq!(report["physicalStatus"], "failed");
    let mut args = report["retest"]["args"].clone();
    assert!(args.get("scene").is_none() && args.get("physical").is_none());
    args["scene"] = a["scene"].clone();
    let review = call("review_like_engineer", args);
    assert_eq!(review["checks"], report["checks"]);
    assert_eq!(review["pass"], false);
    assert_eq!(
        call("review_like_engineer", example("review_like_engineer"))["physicalStatus"],
        "unmeasured"
    );
    let mut team = example("run_engineering_team");
    let scene = team.as_object_mut().unwrap().remove("scene").unwrap();
    let checked = call("review_like_engineer", json!({"scene":scene,"team":team}));
    assert_eq!(checked["team"]["pass"], true);
    team["backend"] = json!("worker");
    rejects("review_like_engineer", json!({"scene":scene,"team":team}));
}

#[test]
fn failed_bounds_never_return_a_scene_and_a_success_is_replayed() {
    let mut a = example("repair_until_valid");
    let r = call("repair_until_valid", a.clone());
    assert_eq!(r["requirements"], a["requirements"]);
    assert_eq!(r["evaluated"], 2);
    assert_eq!(r["trials"][0]["pass"], false);
    assert_eq!(r["best"]["overrides"]["height"], 0.004);
    assert_eq!(r["verification"]["pass"], true);
    a["ranges"]["height"] = json!([0.002, 0.003]);
    let failed = call("repair_until_valid", a.clone());
    assert_eq!(failed["status"], "search_exhausted");
    assert_eq!(failed["evaluated"], a["budget"]);
    assert!(failed.get("best").is_none());
    assert_eq!(failed["passed"], 0);
    for row in failed["trials"].as_array().unwrap() {
        assert!((0.002..=0.003).contains(&row["overrides"]["height"].as_f64().unwrap()));
        assert!(row.get("scene").is_none());
    }
    a.as_object_mut().unwrap().remove("requirements");
    rejects("repair_until_valid", a);
}

#[test]
fn repair_reanalyses_load_and_manufacturing_at_the_proposed_section() {
    let mut a = example("repair_until_valid");
    a["scene"]["parts"][0]["shape"]["size"] = json!([0.2, 0.002, 0.010]);
    a["loadCase"] = json!({"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min",
        "loads":[{"at":1,"forceN":-10}],"material":"aluminum_6061_t6","maxDeflectionMm":1});
    a["requirements"] = json!([{"metric":"safety_factor","min":3}]);
    a["manufacture"] = json!({"wallMm":1.0,"overhangDeg":45});
    a["visual"] = json!({"requiredParts":["bar"]});
    let r = call("repair_until_valid", a);
    assert_eq!(r["trials"][0]["evidence"]["loadCase"], false);
    assert_eq!(r["pass"], true);
    for check in ["manufacture", "loadCase", "visual"] {
        assert_eq!(r["verification"][check]["pass"], true, "{check}");
    }
    assert!(r["best"]["overrides"]["height"].as_f64().unwrap() > 0.006);
}

#[test]
fn a_new_contact_pair_is_a_regression_even_if_both_scenes_have_contact() {
    let scene = |id: &str| {
        json!({"version":1,"name":"fixture","parts":[
        {"name":"bar","shape":{"type":"box","size":[0.1,0.02,0.02]}},
        {"name":id,"shape":{"type":"box","size":[0.02,0.02,0.02],"center":[0.05,0.,0.]}}]})
    };
    let report = call(
        "investigate_failure",
        json!({"baseline":scene("old"),"scene":scene("new")}),
    );
    let issue = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|issue| issue["code"] == "contact")
        .unwrap();
    assert_eq!(issue["regression"], true);
    assert_eq!(issue["pair"], json!(["bar", "new"]));
    let mut a = example("compare_prototypes");
    a["objectives"] = json!([{"metric":"interference_pairs","direction":"min"}]);
    a["prototypes"][0]["scene"] = scene("new");
    a["requirements"] = json!([]);
    let r = call("compare_prototypes", a.clone());
    assert_eq!(r["ranking"], json!(["deep", "thin"]));
    assert_eq!(r["best"]["values"][0], 0.);
    a["objectives"][0]["direction"] = json!({"min":null});
    rejects("compare_prototypes", a);
}

#[test]
fn a_bad_candidate_can_be_repaired_but_a_malformed_check_is_an_error() {
    let mut a = example("repair_until_valid");
    a["plan"]["parameters"]["height"] = json!(0.);
    a["ranges"]["height"] = json!([0., 0.01]);
    let r = call("repair_until_valid", a);
    assert_eq!(r["pass"], true);
    assert!(r["trials"][0]["evidence"]["error"].is_string());
    let mut a = example("compare_prototypes");
    a["visual"] = json!({"mispelled":true});
    rejects("compare_prototypes", a);
}
