use super::{call, example, near, EDIT};
use feta::{operations::run, session::Session};
use serde_json::json;

#[test]
fn optimisation_respects_datums_locks_and_the_original_session() {
    let mut s = Session::default();
    let scene = example(EDIT)["scene"].take();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let out = run(
        &mut s,
        EDIT,
        json!({"process":"injection_moulding","ifRevision":1}),
    )
    .unwrap();
    assert_eq!(s.revision, 1);
    assert_eq!(out["before"]["pass"], false);
    assert_eq!(out["pass"], true);
    assert_eq!(out["scene"]["parts"][0]["shape"]["type"], "section_loft");
    let source = serde_json::to_value(s.scene()).unwrap();
    assert_eq!(source["parts"][0]["shape"]["type"], "box");
    let edited = run(&mut s, EDIT, json!({"minWallMm":3.})).unwrap();
    assert_eq!(edited["pass"], true);
    near(&edited["scene"]["parts"][0]["shape"]["center"][1], 0.0005);
    assert_eq!(serde_json::to_value(s.scene()).unwrap(), source);
    for block in [
        json!({"lockedParts":["plate"]}),
        json!({"maxChangeMm":0.3}),
        json!({"maxBlankMm":[100,2.2,100]}),
    ] {
        let out = call(EDIT, block);
        assert_eq!(out["pass"], false);
        assert_eq!(out["changes"], json!([]));
        assert_eq!(out["scene"], source);
        assert!(!out["blocked"].as_array().unwrap().is_empty());
    }
    let err = run(&mut s, EDIT, json!({"ifRevision":0})).unwrap_err();
    assert_eq!(err.code, "revision_conflict");
}

#[test]
fn optimisation_declines_a_gauge_that_enters_another_part() {
    let mut args = example(EDIT);
    args["scene"]["parts"].as_array_mut().unwrap().push(json!({
        "name":"cap","shape":{"type":"box","center":[0,0.0023,0],"size":[0.04,0.002,0.03]}
    }));
    args["lockedParts"] = json!(["cap"]);
    let result = run(&mut Session::default(), EDIT, args).unwrap();
    assert_eq!(result["pass"], false);
    assert_eq!(result["changes"], json!([]));
    assert_eq!(result["blocked"][0]["reason"], "overlapping_bounds");
}
