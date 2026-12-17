//! Exercise the same agent surface for incremental edits and precision exchange.
#[path = "cad_tools/exchange.rs"]
mod exchange;

use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::fs;

fn disc() -> Value {
    json!({"id":"disc","profile":{"type":"circle","radius_mm":"$radius"}})
}

fn blank() -> Value {
    let mut s = Session::default();
    let mut sketch = run(
        &mut s,
        "create_sketch",
        json!({"feature":disc(),"parameters":{"radius":5,"height":{"$mul":[2,"$radius"]}}}),
    )
    .unwrap();
    let mut body = run(&mut s, "extrude", json!({"design":sketch["design"].take(),"feature":{"id":"pad","sketch":"disc","distance_mm":"$height"}})).unwrap();
    assert_eq!(body["feature"]["resolved"]["distance_mm"], 10.0);
    assert_eq!(body["outputs"], json!(["pad"]));
    body["design"].take()
}

#[test]
fn edit_batches_and_rollback_preserve_formulas_and_prior_revisions() {
    let mut s = Session::default();
    let source = blank();
    let shelled = run(&mut s,"shell",json!({"design":source,"feature":{"id":"cup","target":"pad","thickness_mm":1,"opening":"+z"}})).unwrap();
    let pattern = run(&mut s,"pattern",json!({"design":shelled["design"],"feature":{"id":"row","op":"linear_pattern","target":"cup","count":3,"step_mm":[20,0,0]}})).unwrap();
    let update = run(&mut s,"edit_feature",json!({"design":pattern["design"],"overrides":{"radius":7},
        "edits":[{"op":"parameter","name":"wall","value":2},{"op":"replace","id":"cup","feature":{"id":"cup","op":"hollow","target":"pad","thickness_mm":"$wall"}}],
        "suppress":["cup"]})).unwrap();
    let history = run(&mut s, "cad_history", json!({"design":update["design"]})).unwrap();
    assert_eq!(history["parameters"]["height"], 14.0);
    assert_eq!(history["features"][2]["resolved"]["thickness_mm"], 2.0);
    assert_eq!(history["features"][2]["status"], "suppressed");
    let rollback = run(
        &mut s,
        "rollback",
        json!({"design":pattern["design"],"through":"pad"}),
    )
    .unwrap();
    assert_eq!(rollback["outputs"], json!(["pad"]));
    assert_eq!(rollback["design"]["features"], source["features"]);
    assert_eq!(rollback["design"]["parameters"], source["parameters"]);
    assert_eq!(pattern["design"]["features"].as_array().unwrap().len(), 4);
    assert_eq!(s.revision, 0);
}

#[test]
fn sweep_loft_and_revolve_use_the_same_explicit_sketch_history() {
    let mut s = Session::default();
    let first = run(&mut s,"create_sketch",json!({"feature":{"id":"foot","profile":{"type":"circle","radius_mm":3,"center_mm":[5,0]}}})).unwrap();
    let top = run(&mut s,"create_sketch",json!({"design":first["design"],"feature":{"op":"sketch","id":"end","origin_mm":[0,0,20],"profile":{"type":"circle","radius_mm":4}}})).unwrap();
    let transition = run(
        &mut s,
        "loft",
        json!({"design":top["design"],"feature":{"id":"transition","sketches":["foot","end"]}}),
    )
    .unwrap();
    let pipe = run(&mut s,"sweep",json!({"design":transition["design"],"feature":{"id":"pipe","sketch":"end","path_mm":[[0,0,20],[0,0,40]]}})).unwrap();
    let turn = run(&mut s,"revolve",json!({"design":pipe["design"],"feature":{"id":"ring","sketch":"foot","axis":"v"},"outputs":["transition","pipe","ring"]})).unwrap();
    assert_eq!(transition["feature"]["depends_on"], json!(["foot", "end"]));
    assert_eq!(pipe["feature"]["depends_on"], json!(["end"]));
    assert_eq!(turn["feature"]["resolved"]["angle_deg"], 360.0);
    assert_eq!(turn["outputs"], json!(["transition", "pipe", "ring"]));
}

#[test]
fn solve_sketch_preserves_author_intent_and_explains_failures() {
    let mut s = Session::default();
    let mut design: Value =
        serde_json::from_str(include_str!("../examples/cad/solved-slide.json")).unwrap();
    let solved = run(
        &mut s,
        "solve_sketch",
        json!({"design":design,"id":"outline","overrides":{"carriage_length":36}}),
    )
    .unwrap();
    let solver = &solved["sketches"][0]["solver"];
    assert_eq!(solver["status"], "fully_constrained");
    assert!((solver["points_mm"]["A"][0].as_f64().unwrap() + 18.).abs() < 1e-7);
    design["features"][5]["constraints"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":"delta_u","points":["A","B"],"value_mm":4,"label":"impossible"}));
    let err = run(&mut s, "solve_sketch", json!({"design":design})).unwrap_err();
    assert_eq!(err.code, "sketch_conflict");
    assert_eq!(err.report.unwrap()["status"], "conflict");
}

#[test]
fn invalid_arguments_are_rejected_without_creating_or_replacing_output() {
    let mut s = Session::default();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("keep.step");
    fs::write(&path, "preserve").unwrap();
    let design = blank();
    for (name, args) in [
        (
            "extrude",
            json!({"feature":{"id":"a","sketch":"disc","distance_mm":2}}),
        ),
        (
            "extrude",
            json!({"design":design,"feature":{"id":"a","op":"box","size_mm":[1,1,1]}}),
        ),
        (
            "pattern",
            json!({"design":design,"feature":{"id":"a","op":"box","size_mm":[1,1,1]}}),
        ),
        ("solve_sketch", json!({"design":design,"id":"absent"})),
        (
            "edit_feature",
            json!({"design":design,"suppress":["pad"],"enable":["pad"]}),
        ),
        (
            "edit_feature",
            json!({"design":design,"edits":[{"op":"remove","id":"disc"}]}),
        ),
        ("rollback", json!({"design":design,"through":"missing"})),
        ("cad_build", json!({"design":design,"path":path})),
        (
            "cad_build",
            json!({"design":design,"plan":{"operations":[]}}),
        ),
        ("cad_build", json!({"format":"../step"})),
        ("cad_import", json!({"format":"iges","path":path})),
        ("cad_import", json!({"format":"step","dataBase64":"??"})),
        (
            "cad_rebuild",
            json!({"design":design,"artifact":"../keep.step"}),
        ),
        ("cad_rebuild", json!({"design":design,"dir":root.path()})),
        (
            "run_engineering_loop",
            json!({"design":design,"plan":{},"dir":root.path().join("trial"),"artifact":"model.step"}),
        ),
    ] {
        let err = run(&mut s, name, args).unwrap_err();
        assert_eq!(err.code, "invalid_request", "{name}: {err:?}");
        assert!(!err.message.contains("Open CASCADE"), "{err:?}");
    }
    let stale = run(&mut s, "cad_build", json!({"design":design,"ifRevision":1})).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    assert_eq!(fs::read_to_string(path).unwrap(), "preserve");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    assert_eq!(s.revision, 0);
}

#[test]
fn failed_offline_search_keeps_diagnostics_inline() {
    let mut s = Session::default();
    let mut design = blank();
    design["constraints"] = json!([{"label":"Too large","op":"<","left":"$radius","right":1}]);
    let err = run(
        &mut s,
        "run_engineering_loop",
        json!({"design":design,"plan":{
            "variables":{"radius":{"min":4,"max":6,"step":1}},
            "checks":[{"label":"Volume","part":"pad","metric":"volume_mm3","min":20}]
        }}),
    )
    .unwrap_err();
    assert_eq!(err.code, "engineering_failed");
    let report = err.report.unwrap();
    assert_eq!(report["attempt_count"], 3);
    assert_eq!(
        report["attempts"][0]["failures"][0]["kind"],
        "dimension_constraint"
    );
    assert!(report.get("dir").is_none());
}
