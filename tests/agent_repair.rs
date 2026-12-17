use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn panel() -> Session {
    let mut session = Session::default();
    let source = include_str!("../examples/vision/panel.json");
    session.load(serde_json::from_str(source).unwrap()).unwrap();
    session
}

fn options() -> Value {
    json!({"visual":{"requiredParts":["status"], "minVisibleFraction":1,
        "view":"front","frameWidthM":0.128,"target":[0,0,0]},
        "move":{"part":"cover","axis":"x","minMm":0,"maxMm":11,"stepMm":1}})
}

#[test]
fn projected_edges_suggest_the_panel_repair_and_replay_is_revision_guarded() {
    let mut s = panel();
    let before = s.scene();
    let mut args = options();
    args["budget"] = json!(1);
    args["intents"] = json!([{"id":"width","why":"Keep the cover on its rails","parts":["cover"],
        "tool":"verify_requirements","args":{"requirements":[
            {"part":"cover","metric":"span_x_mm","min":11.9,"max":12.1}]}}]);
    let answer = run(&mut s, "repair_visual", args.clone()).unwrap();
    assert_eq!(answer["status"], "proposed", "{answer}");
    assert_eq!(answer["attempts"], 1);
    assert_eq!(answer["offsetMm"].as_f64(), Some(11.));
    let lamp = &answer["before"]["parts"][0];
    assert_eq!(lamp["visiblePixels"], 0);
    assert_eq!(lamp["blockers"][0], json!({"name":"cover","pixels":208}));
    assert_eq!(answer["after"]["parts"][0]["visiblePixels"], 208);
    assert_eq!(answer["after"]["failedChecks"], json!([]));
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), before);
    let tx = &answer["transaction"];
    assert_eq!(tx["op"], "transaction");
    let apply = &tx["args"];
    assert_eq!(apply["ifRevision"], 1);
    assert_eq!(apply["intents"], args["intents"]);
    assert_eq!(
        apply["checks"][0]["args"]["target"],
        answer["frame"]["target"]
    );
    let committed = run(&mut s, "transaction", apply.clone()).unwrap();
    assert_eq!(committed["committed"], true, "{committed}");
    assert_eq!(
        run(&mut s, "repair_visual", args).unwrap()["status"],
        "already_valid"
    );
    assert_eq!(
        run(&mut s, "transaction", apply.clone()).unwrap_err().code,
        "revision_conflict"
    );
    run(&mut s, "undo", json!({})).unwrap();
    assert_eq!(s.scene(), before);
}

#[test]
fn no_permission_no_solution_or_more_constraints_never_emit_a_transaction() {
    let mut s = panel();
    let mut args = options();
    args.as_object_mut().unwrap().remove("move");
    let diag = run(&mut s, "repair_visual", args).unwrap();
    assert_eq!(diag["status"], "needs_permission");
    assert!(diag.get("transaction").is_none());
    let mut unrelated = options();
    unrelated["move"]["part"] = json!("key.mode");
    assert_eq!(
        run(&mut s, "repair_visual", unrelated).unwrap()["status"],
        "unrelated_part"
    );

    let mut small = options();
    small["move"]["maxMm"] = json!(3);
    let mut clipped = options();
    clipped["move"]["minMm"] = json!(50);
    clipped["move"]["maxMm"] = json!(55);
    let mut invalid = options();
    invalid["checks"] = json!([{"id":"fit","tool":"check_scale",
        "args":{"part":"cover","unit":"mm","expectedSize":[8,16,2],"tolerance":0.01}}]);
    for mut case in [small, clipped, invalid] {
        case["budget"] = json!(2);
        let result = run(&mut s, "repair_visual", case).unwrap();
        assert_eq!(result["status"], "search_exhausted", "{result}");
        assert_eq!(result["pass"], false);
        assert_eq!(result["attempts"], 2);
        assert!(result.get("transaction").is_none());
    }
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), panel().scene());
}

#[test]
fn inline_session_never_binds_a_proposal_to_an_unrelated_revision() {
    let mut s = Session::default();
    let mut args = options();
    args["scene"] = json!(panel().scene());
    args["move"]["minMm"] = json!(-11);
    args["move"]["maxMm"] = json!(0);
    args["visual"]
        .as_object_mut()
        .unwrap()
        .remove("frameWidthM");
    let answer = run(&mut s, "repair_visual", args).unwrap();
    assert_eq!(answer["status"], "proposed", "{answer}");
    assert_eq!(answer["offsetMm"].as_f64(), Some(-11.));
    assert!(answer["frame"]["frameWidthM"].is_number());
    assert_eq!(answer["proposal"]["args"]["name"], "cover");
    assert!(answer.get("transaction").is_none());
    assert_eq!(s.revision, 0);
}

#[test]
fn reject_wrong_permissions_and_untrusted_checks() {
    let mut s = panel();
    for (key, value) in [
        ("budget", json!(33)),
        ("visual", json!({"requiredParts":[]})),
        (
            "visual",
            json!({"requiredParts":["status"],"scene":panel().scene()}),
        ),
        ("checks", json!([{"id":"run","tool":"edit","args":{}}])),
        (
            "checks",
            json!([{"id":"visibility","tool":"visual_review","args":{}}]),
        ),
        (
            "move",
            json!({"part":"cover","axis":"y","minMm":-2,"maxMm":3,"stepMm":0}),
        ),
        (
            "move",
            json!({"part":"cover","axis":"z","minMm":2,"maxMm":1,"stepMm":1}),
        ),
        (
            "move",
            json!({"part":"cover","axis":"x","minMm":0,"maxMm":0.1,"stepMm":1}),
        ),
        (
            "move",
            json!({"part":"ghost","axis":"x","minMm":0,"maxMm":11,"stepMm":1}),
        ),
    ] {
        let mut request = options();
        request[key] = value;
        assert!(run(&mut s, "repair_visual", request).is_err());
    }
}
