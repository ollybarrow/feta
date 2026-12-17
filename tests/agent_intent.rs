//! Keep the reason and the acceptance criteria paired across edits and handoffs.
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn rail(width: usize) -> Value {
    json!({"version":1,"name":"Guide","unit":"mm","parts":[
        {"name":"rail","shape":{"type":"box","size":[width,10,60]}}]})
}

fn envelope() -> Value {
    json!({"id":"envelope","why":"Match the stock fixture","parts":["rail"],
        "tool":"check_scale","args":{"part":"rail","unit":"mm",
        "expectedSize":[100,10,60],"tolerance":0.05}})
}

#[test]
fn compare_the_same_rules_on_two_scenes_without_replacing_the_session() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":rail(95)})).unwrap();
    let args = json!({"intents":[envelope()],"baseline":rail(100),"ifRevision":1});
    let now = run(&mut s, "review_intent", args).unwrap();
    assert_eq!(now["pass"], false);
    assert_eq!(now["reviewedRevision"], 1);
    assert_eq!(now["summary"]["regressed"], 1);
    assert_eq!(now["intents"][0]["status"], "regressed");
    assert_eq!(now["intents"][0]["why"], envelope()["why"]);
    assert_eq!(now["intents"][0]["baseline"]["result"]["pass"], true);
    assert_eq!(now["intents"][0]["result"]["pass"], false);
    let args = json!({"intents":[envelope()],"baseline":rail(95),"scene":rail(100)});
    let proposal = run(&mut s, "review_intent", args).unwrap();
    assert!(proposal["reviewedRevision"].is_null());
    assert_eq!(proposal["pass"], true);
    assert_eq!(proposal["intents"][0]["status"], "resolved");
    let live = run(&mut s, "review_intent", json!({"intents":[envelope()]})).unwrap();
    assert_eq!(live["intents"][0]["status"], "failed");
    assert_eq!(s.revision, 1);
}

#[test]
fn a_manual_item_or_missing_reference_cannot_pass_or_silently_guard_a_change() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":rail(100)})).unwrap();
    let manual = json!({"id":"finish","why":"Confirm the surface feels smooth","parts":["rail"]});
    let mut absent = envelope();
    absent["parts"] = json!(["rail", "cap"]);
    absent["id"] = json!("stock");
    let report = run(
        &mut s,
        "review_intent",
        json!({"intents":[manual,absent,envelope()]}),
    )
    .unwrap();
    assert_eq!(report["pass"], false);
    assert_eq!(report["summary"]["unverified"], 1);
    assert_eq!(report["summary"]["failed"], 1);
    assert_eq!(report["summary"]["passed"], 1);
    assert_eq!(report["intents"][0]["status"], "unverified");
    assert!(report["intents"][0]["pass"].is_null());
    assert_eq!(report["intents"][1]["missingParts"], json!(["cap"]));
    assert_eq!(report["intents"][1]["pass"], false);
    let steps = json!([{"op":"edit","args":{"name":"rail","changes":{"color":"#222222"}}}]);
    for item in [manual, absent] {
        let args = json!({"ifRevision":1,"steps":steps,"intents":[item]});
        if let Ok(result) = run(&mut s, "transaction", args) {
            assert_eq!(result["pass"], false);
        }
        assert_eq!(s.revision, 1);
    }
    let args = json!({"ifRevision":1,"steps":steps,"intents":[envelope()]});
    assert_eq!(run(&mut s, "transaction", args).unwrap()["pass"], true);
    assert_eq!(s.revision, 2);
}

#[test]
fn invalid_specs_never_execute() {
    let mut s = Session::default();
    for intents in [
        json!([]),
        json!([envelope(), envelope()]),
        json!([["id", "why"]]),
        json!([{"id":"x","why":" "}]),
        json!([{"id":"x","why":"Check","parts":["a","a"]}]),
        json!([{"id":"x","why":"Check","tool":null}]),
        json!([{"id":"x","why":"Check","tool":"verify_requirements"}]),
        json!([{"id":"x","why":"Check","args":{}}]),
        json!([{"id":"x","why":"Check","pass":true}]),
        json!([{"id":"x","why":"Check","tool":"load","args":{"scene":rail(100)}}]),
        json!([{"id":"x","why":"Check","tool":"review_intent","args":{"intents":[envelope()]}}]),
    ] {
        assert!(
            run(&mut s, "review_intent", json!({"intents":intents})).is_err(),
            "{intents}"
        );
    }
    assert_eq!(s.revision, 0);
}

fn chat(root: &Path, op: &str, args: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_feta"))
        .arg("serve")
        .env("FETA_MEMORY_DIR", root)
        .env("FETA_UPDATE_CHECK", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"op":op,"args":args})
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_saved_declaration_is_inert_until_explicit_review() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let save = |args| chat(root, "save_project", args);
    let initial = json!({"project":"fixture","brief":"Fit the guide","intents":[envelope()]});
    let mut bad = initial.clone();
    bad["intents"][0]["tool"] = json!("save_project");
    assert_eq!(save(bad)["ok"], false);
    assert_eq!(save(initial)["result"]["intentCount"], 1);
    assert_eq!(
        save(json!({"project":"fixture","ifProjectRevision":1,"tasks":["Handle"]}))["result"]
            ["intentCount"],
        1
    );
    let read = |rev| {
        chat(
            root,
            "resume_project",
            json!({"project":"fixture","projectRevision":rev}),
        )
    };
    let resumed = read(2);
    assert_eq!(resumed["result"]["revision"], 0);
    assert_eq!(resumed["result"]["intents"], json!([envelope()]));
    let req = json!({"scene":rail(100),"intents":resumed["result"]["intents"]});
    assert_eq!(chat(root, "review_intent", req)["result"]["pass"], true);
    assert_eq!(
        save(json!({"project":"fixture","ifProjectRevision":2,"intents":[]}))["ok"],
        true
    );
    assert_eq!(read(3)["result"]["intents"], json!([]));
    assert_eq!(read(1)["result"]["intents"], json!([envelope()]));
}

#[test]
fn no_measurement_never_implies_success() {
    let mut s = Session::default();
    let manual = json!({"id":"finish","why":"Confirm surface texture by touch"});
    let report = run(&mut s, "review_intent", json!({"intents":[manual]})).unwrap();
    assert_eq!(report["pass"], false);
    assert_eq!(report["summary"]["unverified"], 1);
    let mut rule = envelope();
    rule["parts"] = json!([]);
    rule["args"]["part"] = json!("unknown");
    let report = run(
        &mut s,
        "review_intent",
        json!({"scene":rail(100),"intents":[rule]}),
    )
    .unwrap();
    assert_eq!(report["pass"], false);
    assert_eq!(report["intents"][0]["status"], "unverified");
    assert!(report["intents"][0]["error"]["message"].is_string());
    let stale = json!({"ifRevision":1,"intents":[envelope()]});
    assert_eq!(
        run(&mut s, "review_intent", stale).unwrap_err().code,
        "revision_conflict"
    );
    assert_eq!(s.revision, 0);
}
