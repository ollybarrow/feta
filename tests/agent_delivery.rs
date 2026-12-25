use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn scene() -> Value {
    json!({"name":"plate","shape":{"type":"box","size":[0.2,0.02,0.1]}})
}
fn plate() -> Session {
    let mut s = Session::default();
    run(&mut s, "put", json!({"part":scene()})).unwrap();
    s
}

#[test]
fn delivery_tools_share_the_same_revision() {
    let mut s = plate();
    let output = run(
        &mut s,
        "draw",
        json!({"format":"svg","view":"top","ifRevision":1}),
    )
    .unwrap();
    let svg = STANDARD
        .decode(output["dataBase64"].as_str().unwrap())
        .unwrap();
    assert!(std::str::from_utf8(&svg).unwrap().contains("<svg"));
    let frame = run(
        &mut s,
        "render",
        json!({"view":"top","size":[105,76],"samples":1,"background":"transparent"}),
    )
    .unwrap();
    let bytes = STANDARD
        .decode(frame["pngBase64"].as_str().unwrap())
        .unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    assert_eq!(&bytes[16..20], &105u32.to_be_bytes());
    assert_eq!(bytes[25], 6);
    let hits = run(
        &mut s,
        "project",
        json!({"plan":{"part":"plate","right":[1,0,0],"up":[0,1,0],"points":[[0,0],[1,1]]}}),
    )
    .unwrap();
    assert_eq!(hits["hits"], 1);
    assert_eq!(hits["misses"], 1);
    let simplified = run(&mut s, "simplify", json!({"chordMm":0.2})).unwrap();
    assert_eq!(simplified["scene"]["parts"][0]["name"], "plate");
    let packed = run(&mut s, "optimize", json!({"meshopt":true})).unwrap();
    assert!(STANDARD
        .decode(packed["dataBase64"].as_str().unwrap())
        .unwrap()
        .starts_with(b"glTF"));
    let report=run(&mut s,"audit",json!({"glbBase64":packed["dataBase64"],"plan":{"frame":"m, Y up","checks":[
        {"label":"Plate count","parts":"plate","metric":"count","target":1,"tolerance":0,"basis":"user specification"}
    ]}})).unwrap();
    assert_eq!(report["pass"], true);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("mesh");
    let args = json!({"triangles":500,"bytes":20000,"bakeSize":0,"dir":dest});
    let out = run(&mut s, "lod", args.clone()).unwrap();
    assert_eq!(out["levels"].as_array().unwrap().len(), 1);
    assert!(dest.join("lod0.glb").is_file());
    assert!(run(&mut s, "lod", args).is_err());
    assert_eq!(s.revision, 1);
}

#[test]
fn simulate_motion_defaults_to_a_report_and_offers_a_replayable_clip() {
    let mut s = plate();
    let mut args = json!({"plan":{"name":"slide","duration":1,"fps":3,"joints":[
        {"kind":"slider","id":"feed","axis":[1,0,0],"parts":["plate"],"keys":[[0,0],[1,0.04]]}
    ],"checks":[{"kind":"travel","joint":"feed","min":0.04}]}});
    let report = run(&mut s, "simulate_motion", args.clone()).unwrap();
    assert!(report.get("dataBase64").is_none());
    assert_eq!(report["report"]["attempts"][0]["checks"][0]["pass"], true);
    args["includeModel"] = json!(true);
    let clip = run(&mut s, "simulate_motion", args).unwrap();
    assert_eq!(clip["report"], report["report"]);
    let pose = run(
        &mut s,
        "pose",
        json!({"time":1,"glbBase64":clip["dataBase64"]}),
    )
    .unwrap();
    assert_eq!(pose["mimeType"], "model/gltf-binary");
    assert_eq!(s.revision, 1);
}

fn exchange(messages: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(["mcp", "--compact"])
        .env("FETA_UPDATE_CHECK", "0")
        .env("FETA_LOCAL_WORKFLOWS", "wiring,team")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut sink = child.stdin.take().unwrap();
    for m in messages {
        writeln!(sink, "{m}").unwrap();
    }
    drop(sink);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    std::str::from_utf8(&out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn real_compact_mcp_preserves_resource_and_error_boundaries() {
    let call = |id, name: &str, args| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}});
    let out = exchange(&[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"fixture","version":"1"},"capabilities":{}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        call(2, "discover_tools", json!({"group":"spatial"})),
        call(
            3,
            "transaction",
            json!({"steps":[{"op":"put","args":{"part":scene()}}],"preview":true}),
        ),
        call(4, "query_faces", json!({"part":"plate","ifRevision":1})),
        call(5, "section_view", json!({"view":"front","sectionMm":0})),
        call(6, "draw", json!({"format":"pdf"})),
        call(
            7,
            "local_workflow",
            json!({"command":"wiring","arguments":["catalog"]}),
        ),
        call(
            8,
            "local_workflow",
            json!({"command":"team","arguments":["draft","-o","ignored","--","echo"]}),
        ),
        call(
            9,
            "local_workflow",
            json!({"command":"studio","arguments":[]}),
        ),
        call(10, "undo", json!({"ifRevision":1})),
    ]);
    assert_eq!(out.len(), 10);
    let reply = |index: usize| &out[index]["result"];
    let spatial = reply(1)["structuredContent"]["groups"]["spatial"]
        .as_array()
        .unwrap();
    assert_eq!(spatial.len(), 10);
    assert!(spatial.contains(&json!("panel_cut_sheet")));
    assert!(spatial.contains(&json!("drill_template")));
    assert_eq!(reply(2)["content"][1]["type"], "image");
    assert_eq!(reply(2)["structuredContent"]["revision"], 1);
    assert!(reply(2)["structuredContent"].get("pngBase64").is_none());
    assert_eq!(reply(3)["isError"], false);
    for index in [4, 5] {
        assert_eq!(reply(index)["content"][0]["type"], "resource");
        assert!(reply(index)["structuredContent"]
            .get("dataBase64")
            .is_none());
    }
    assert_eq!(reply(6)["isError"], false);
    assert_eq!(reply(7)["isError"], true);
    assert_eq!(
        reply(8)["structuredContent"]["error"]["code"],
        "workflow_disabled"
    );
    assert_eq!(reply(9)["structuredContent"]["parts"], 0);
    assert_eq!(reply(9)["structuredContent"]["revision"], 2);
}
