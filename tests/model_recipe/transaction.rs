use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn seed() -> Value {
    json!({"version":1,"name":"Guide","parts":[
        {"name":"slide","shape":{"type":"box","size":[0.02,0.03,0.04]}}]})
}

fn slide() -> Value {
    json!({"op":"scene_translate","args":{"parts":["slide"],"offset":[0.125,0,0]}})
}

fn recipe() -> Value {
    json!({"op":"model_recipe","args":{"steps":[slide()]}})
}

fn checks(width: usize) -> Value {
    json!([{"id":"width","tool":"check_scale","args":{
        "part":"slide","unit":"mm","expectedSize":[width,30,40],"tolerance":0.001}}])
}

#[test]
fn recipes_follow_staged_geometry_and_commit_one_undoable_revision() {
    let mut s = Session::default();
    let before = s.scene();
    let mut first = recipe();
    first["args"]["checks"] = checks(20);
    let mut request = json!({"ifRevision":0,"dryRun":true,"checks":checks(50),"steps":[
        {"op":"load","args":{"scene":seed()}},first,
        {"op":"edit","args":{"name":"slide","changes":{"shape":{"size":[0.05,0.03,0.04]}}}},
        recipe()]});
    let preview = run(&mut s, "transaction", request.clone()).unwrap();
    assert_eq!(preview["pass"], true, "{preview}");
    assert_eq!(preview["committed"], false);
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 0);
    let reports = preview["recipes"].as_array().unwrap();
    assert_eq!(reports.len(), 2);
    for (report, index) in reports.iter().zip([1, 3]) {
        assert_eq!(report["index"], index);
        assert_eq!(report["steps"][0]["op"], "scene_translate");
        assert!(report.get("scene").is_none());
    }
    assert_eq!(reports[0]["checks"][0]["pass"], true);

    request["dryRun"] = json!(false);
    let done = run(&mut s, "transaction", request.clone()).unwrap();
    assert_eq!(done["committed"], true);
    assert_eq!(done["recipes"], preview["recipes"]);
    assert_eq!(s.revision, 1);
    let shifted = s.scene();
    let shape = &s.inspect(Some("slide")).unwrap()["source"]["shape"];
    assert_eq!(shape["center"], json!([0.25, 0., 0.]));
    assert_eq!(shape["size"], json!([0.05, 0.03, 0.04]));
    let stale = run(&mut s, "transaction", request).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    assert_eq!(s.scene(), shifted);
    run(&mut s, "undo", json!({"ifRevision":1})).unwrap();
    assert_eq!(s.scene(), before);
    assert!(run(&mut s, "undo", json!({})).is_err());
    run(&mut s, "redo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), shifted);
    assert_eq!(s.revision, 3);
}

#[test]
fn failed_recipe_and_transaction_checks_preserve_history() {
    let mut s = Session::default();
    let mut step = recipe();
    step["args"]["scene"] = seed();
    let success = json!({"steps":[step]});
    run(&mut s, "transaction", success).unwrap();
    let committed = s.scene();
    run(&mut s, "undo", json!({})).unwrap();
    let before = s.scene();

    for (inner, outer) in [(21, 20), (20, 21)] {
        step["args"]["checks"] = checks(inner);
        let request = json!({"steps":[step],"checks":checks(outer),"ifRevision":2});
        let result = run(&mut s, "transaction", request).unwrap();
        assert_eq!(result["pass"], false);
        assert_eq!(result["committed"], false);
        assert_eq!(result["applied"], 0);
        assert_eq!(result["recipes"][0]["pass"], inner == 20);
        assert_eq!(s.scene(), before);
        assert_eq!(s.revision, 2);
    }
    run(&mut s, "redo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), committed);
}

#[test]
fn mid_recipe_fault_identifies_both_steps_and_discards_all_edits() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":seed()})).unwrap();
    let before = s.scene();
    let mut bad = slide();
    bad["args"]["parts"] = json!(["missing"]);
    let mut guarded = slide();
    guarded["args"]["ifRevision"] = json!(1);
    for invalid in [
        bad,
        guarded,
        recipe(),
        json!({"op":"transaction","args":{"steps":[recipe()]}}),
    ] {
        let request = json!({"steps":[recipe(),{"op":"model_recipe","args":{
            "steps":[slide(),slide(),invalid]}}]});
        let err = run(&mut s, "transaction", request).unwrap_err();
        let report = err.report.unwrap();
        assert_eq!(report["index"], 1, "{report}");
        assert_eq!(report["recipe"]["index"], 2, "{report}");
        assert_eq!(s.revision, 1);
        assert_eq!(s.scene(), before);
    }
}

#[test]
fn expanded_steps_share_the_transaction_budget() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":seed()})).unwrap();
    let before = s.scene();
    let steps = vec![slide(); 32];
    let full = json!({"op":"model_recipe","args":{"steps":steps}});
    let extra = json!({"steps":[full,full,recipe()]});
    assert!(run(&mut s, "transaction", extra).is_err());
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), before);
    let valid = run(&mut s, "transaction", json!({"steps":[full,full]})).unwrap();
    assert_eq!(valid["committed"], true);
    assert_eq!(s.revision, 2);
    let shape = &s.inspect(Some("slide")).unwrap()["source"]["shape"];
    assert_eq!(shape["center"][0], 8.);
}

#[test]
fn recipe_guards_share_the_transaction_budget() {
    let mut s = Session::default();
    let mut step = recipe();
    step["args"]["scene"] = seed();
    step["args"]["checks"] = checks(20);
    let mut args = json!({"steps":vec![step;16],"checks":checks(20)});
    let error = run(&mut s, "transaction", args.clone()).unwrap_err();
    assert!(error.message.contains("16 checks"));
    assert_eq!(s.revision, 0);
    args.as_object_mut().unwrap().remove("checks");
    let result = run(&mut s, "transaction", args).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["recipes"].as_array().unwrap().len(), 16);
}
