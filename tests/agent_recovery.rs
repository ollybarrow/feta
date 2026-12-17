use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn scene() -> Session {
    let mut s = Session::default();
    let panel = include_str!("../examples/vision/panel.json");
    s.load(serde_json::from_str(panel).unwrap()).unwrap();
    s
}

fn hint(s: &mut Session, op: &str, args: Value) -> Value {
    let mut report = run(s, op, args).unwrap_err().report.unwrap();
    let recovery = report["recovery"].take();
    assert!(recovery["nextCall"]["args"].is_object(), "{report}");
    recovery
}

fn run_call(s: &mut Session, call: &Value) -> Value {
    run(s, call["op"].as_str().unwrap(), call["args"].clone()).unwrap()
}

#[test]
fn typo_advice_proposes_a_guarded_simulation_and_does_not_commit() {
    let mut s = scene();
    let original = s.scene();
    let edit = json!({"ifRevision":1,"name":"cvoer",
        "changes":{"unit":"mm","shape":{"center":[41,-28,9]}}});
    let recovery = hint(&mut s, "edit", edit.clone());
    assert_eq!(recovery["suggestedPart"], "cover");
    assert_eq!(recovery["nextCall"]["args"]["parts"], json!(["cover"]));
    run_call(&mut s, &recovery["nextCall"]);
    let dry = &recovery["dryRun"];
    assert_eq!(dry["args"]["steps"][0]["args"]["changes"], edit["changes"]);
    assert_eq!(dry["args"]["dryRun"], true);
    let result = run_call(&mut s, dry);
    assert_eq!(result["committed"], false);
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
    s.remove("cover").unwrap();
    let conflict = hint(&mut s, "edit", edit);
    assert_eq!(conflict["kind"], "revision_conflict");
    assert!(conflict.get("dryRun").is_none());
    assert_eq!(run_call(&mut s, &conflict["nextCall"])["revision"], 2);
    let guarded = run(&mut s, "transaction", dry["args"].clone()).unwrap_err();
    assert_eq!(guarded.code, "revision_conflict");
}

#[test]
fn no_guessing_between_nearby_parts_or_replaying_untrusted_fields() {
    let mut s = scene();
    let args = json!({"ifRevision":1,"name":"cvoer","changes":{
        "color":"#112233","other":"sensitive data"}});
    let recovery = hint(&mut s, "edit", args);
    assert!(!recovery.to_string().contains("sensitive data"));
    assert!(recovery.get("dryRun").is_none());
    let ambiguous = hint(&mut s, "remove", json!({"name":"bar.0"}));
    assert!(ambiguous.get("suggestedPart").is_none());
    assert!(ambiguous.get("dryRun").is_none());
    assert_eq!(s.revision, 1);
}

#[test]
fn unknown_tools_fields_and_step_errors_offer_real_schemas() {
    let mut s = scene();
    let miss = hint(&mut s, "visual_reveiw", json!({}));
    assert_eq!(miss["suggestedOperation"], "visual_review");
    assert_eq!(
        run_call(&mut s, &miss["nextCall"])["tool"]["name"],
        "visual_review"
    );
    let typo = hint(&mut s, "edit", json!({"name":"cover","chagnes":{}}));
    assert_eq!(typo["suggestedArgument"], "changes");
    let missing = hint(&mut s, "edit", json!({"name":"cover"}));
    assert_eq!(missing["argument"], "changes");
    let wrong = hint(&mut s, "edit", json!({"name":"cover","changes":false}));
    assert_eq!(wrong["expectedType"], "object");
    let units = hint(&mut s, "check_scale", json!({"unit":"ft"}));
    assert_eq!(units["supportedUnits"], json!(["m", "mm", "cm", "in"]));
    let failure = run(
        &mut s,
        "transaction",
        json!({"steps":[
            {"op":"remove","args":{"name":"cover"}},
            {"op":"remove","args":{"name":"cover"}}
        ]}),
    )
    .unwrap_err();
    let report = failure.report.unwrap();
    assert_eq!(report["applied"], 0);
    assert_eq!(report["index"], 1);
    assert_eq!(report["recovery"]["stepIndex"], 1);
    assert_eq!(report["recovery"]["nextCall"]["args"]["name"], "remove");
    assert_eq!(s.revision, 1);
}

#[test]
fn simple_visual_retry_preserves_guards_and_never_drops_checks() {
    let mut s = scene();
    let recovery = hint(
        &mut s,
        "visual_review",
        json!({"size":10,"view":"frnot","images":false}),
    );
    let result = run_call(&mut s, &recovery["nextCall"]);
    assert_eq!(result["size"], 64);
    assert_eq!(result["view"], "front");
    assert!(result.get("pngBase64").is_none());
    let gated = hint(
        &mut s,
        "visual_review",
        json!({"size":10,"requiredParts":["status"]}),
    );
    assert_eq!(gated["nextCall"]["op"], "discover_tools");
}

#[test]
fn mcp_unknown_tool_retains_the_rpc_code_and_provides_recovery() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(["mcp", "--discover"])
        .env("FETA_UPDATE_CHECK", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin,"{}",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","clientInfo":{"name":"test","version":"1"},"capabilities":{}
        }})).unwrap();
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .unwrap();
        for tool in ["visual_reveiw", "remove"] {
            writeln!(
                stdin,
                "{}",
                json!({"jsonrpc":"2.0","method":"tools/call","id":tool,
                "params":{"name":"call_tool","arguments":{"name":tool,"arguments":{}}}})
            )
            .unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let replies = String::from_utf8(output.stdout).unwrap();
    let rows: Vec<Value> = replies
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let error = &rows[1]["error"];
    assert_eq!(error["code"], -32602);
    assert_eq!(
        error["data"]["recovery"]["suggestedOperation"],
        "visual_review"
    );
    let result = &rows[2]["result"];
    assert_eq!(result["isError"], true);
    let message: Value =
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(message, result["structuredContent"]);
    assert_eq!(message["error"]["report"]["recovery"]["argument"], "name");
}
