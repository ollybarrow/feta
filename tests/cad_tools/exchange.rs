use super::blank;
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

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
        serde_json::from_str(include_str!("../../examples/cad/solved-slide.json")).unwrap();
    let plan: Value =
        serde_json::from_str(include_str!("../../examples/cad/slide-repair.json")).unwrap();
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
