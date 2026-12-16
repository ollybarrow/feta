//! Exercise the same agent surface for incremental edits and precision exchange.
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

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

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn mcp_step_resource_round_trips_into_an_explicit_scene() {
    let mut proc = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(["mcp", "--compact"])
        .env("FETA_UPDATE_CHECK", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = proc.stdin.take().unwrap();
    for req in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"cad_build","arguments":{"design":blank()}}}),
    ] {
        writeln!(input, "{req}").unwrap();
    }
    drop(input);
    let out = proc.wait_with_output().unwrap();
    assert!(out.status.success());
    let reply: Value = serde_json::from_str(
        std::str::from_utf8(&out.stdout)
            .unwrap()
            .lines()
            .nth(1)
            .unwrap(),
    )
    .unwrap();
    let info = &reply["result"]["structuredContent"];
    assert_eq!(info["filename"], "model.step", "{info}");
    assert!(info.get("dataBase64").is_none());
    let blob = &reply["result"]["content"][0]["resource"]["blob"];
    let mut s = Session::default();
    let imported = run(
        &mut s,
        "cad_import",
        json!({"format":"step","dataBase64":blob}),
    )
    .unwrap();
    assert_eq!(imported["scene"]["parts"][0]["name"], "pad");
    assert_eq!(s.revision, 0);
    run(
        &mut s,
        "load",
        json!({"scene":imported["scene"],"ifRevision":0}),
    )
    .unwrap();
    assert_eq!(s.revision, 1);
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn engineering_verifies_the_same_candidate_returned_to_the_agent() {
    let mut s = Session::default();
    let design: Value =
        serde_json::from_str(include_str!("../examples/cad/solved-slide.json")).unwrap();
    let plan: Value =
        serde_json::from_str(include_str!("../examples/cad/slide-repair.json")).unwrap();
    let result = run(
        &mut s,
        "run_engineering_loop",
        json!({"design":design,"plan":plan,"artifact":"motion.glb"}),
    )
    .unwrap();
    assert_eq!(result["report"]["attempt_count"], 2);
    assert_eq!(result["design"]["parameters"]["stop_x"], 47.);
    assert_eq!(result["scene"]["parts"].as_array().unwrap().len(), 5);
    let bytes = STANDARD
        .decode(result["dataBase64"].as_str().unwrap())
        .unwrap();
    assert_eq!(&bytes[..4], b"glTF");
    assert!(result.get("dir").is_none());
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("replay");
    let replay = run(
        &mut s,
        "run_engineering_loop",
        json!({"design":result["design"],"plan":plan,"dir":dir}),
    )
    .unwrap();
    assert_eq!(replay["attempt_count"], 1);
    assert!(dir.join("motion.glb").is_file());
    assert!(replay.get("scene").is_none());
    assert_eq!(s.revision, 0);
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn rebuild_edits_are_returned_with_their_verified_scene() {
    let mut s = Session::default();
    let design = blank();
    let result = run(
        &mut s,
        "cad_rebuild",
        json!({"design":design,"overrides":{"radius":8},"artifact":"preview.png"}),
    )
    .unwrap();
    assert_eq!(result["design"]["parameters"]["radius"], 8.);
    assert_eq!(result["scene"]["parts"][0]["name"], "pad");
    let bytes = STANDARD
        .decode(result["dataBase64"].as_str().unwrap())
        .unwrap();
    assert_eq!(&bytes[..4], b"\x89PNG");
    assert!(result.get("dir").is_none());
    assert!(result.get("files").is_none());
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("result");
    let disk = run(&mut s, "cad_rebuild", json!({"design":design,"dir":dir})).unwrap();
    assert!(dir.join("model.step").is_file());
    assert!(disk.get("scene").is_none());
    assert_eq!(disk["parts"][0]["name"], "pad");
    assert_eq!(s.revision, 0);
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn native_scene_builds_use_checked_plans_and_new_files_only() {
    let mut s = Session::default();
    run(
        &mut s,
        "put",
        json!({"part":{"name":"case","shape":{"type":"box","size":[0.04,0.03,0.02]}}}),
    )
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("body.igs");
    let args = json!({"path":path,"ifRevision":1,"plan":{"operations":[
        {"op":"fillet","target":"case","axis":"y","radius_mm":2}
    ]}});
    let result = run(&mut s, "cad_build", args.clone()).unwrap();
    assert_eq!(result["format"], "iges");
    assert_eq!(result["operations"], 1);
    assert_eq!(result["revision"], 1);
    assert!(result.get("dataBase64").is_none());
    assert_eq!(result["bytes"], fs::metadata(&path).unwrap().len());
    assert_eq!(result["parts"][0]["solids"], 1);
    assert!(result["parts"][0]["faces"].as_u64().unwrap() > 6);
    assert!(run(&mut s, "cad_build", args).is_err());
}
