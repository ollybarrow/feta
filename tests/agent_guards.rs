//! An edit can render successfully and still fail a design requirement.
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn panel() -> Session {
    let mut s = Session::default();
    s.load(serde_json::from_str(include_str!("../examples/vision/panel.json")).unwrap())
        .unwrap();
    s
}

fn slide(x: usize) -> Value {
    json!({
        "ifRevision":1,
        "steps":[{"op":"edit","args":{"name":"cover","changes":{"unit":"mm","shape":{"center":[x,-28,9]}}}}],
        "intents":[{"id":"signal","why":"Read the warning from the front.","parts":["status","cover"],
            "tool":"visual_review","args":{"requiredParts":["status"],"frameWidthM":0.128,
                "target":[0,0,0],"minVisibleFraction":1}}],
        "checks":[
            {"id":"stock","tool":"check_scale","args":{"part":"cover","expectedSize":[12,16,2]}},
            {"id":"gap","tool":"detect_interference","args":{"parts":["cover","status"],"clearance":0.0005}},
            {"id":"width","tool":"verify_requirements","args":{"requirements":[{"metric":"span_x_mm","max":114}]}}
        ],
        "impact":{"artifacts":[{"name":"panel.glb"},{"name":"case.stl","parts":["faceplate"]}]}
    })
}

#[test]
fn failed_and_dry_transactions_cannot_replace_the_scene_or_clear_redo() {
    let mut s = panel();
    let original = s.scene();
    let mut bad = slide(31);
    bad["preview"] = json!(true);
    let rejected = run(&mut s, "transaction", bad.clone()).unwrap();
    assert_eq!(rejected["pass"], false);
    assert_eq!(rejected["committed"], false);
    assert_eq!(rejected["applied"], 0);
    let hidden = rejected["checks"][3]["result"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["part"] == "status" && row["severity"] == "error")
        .unwrap();
    assert_eq!(
        hidden["primaryBlocker"],
        json!({"name":"cover","pixels":208})
    );
    assert!(rejected["pngBase64"].is_string());
    assert_eq!(s.scene(), original);
    assert!(run(&mut s, "undo", json!({})).is_err());

    let mut args = slide(41);
    args["dryRun"] = json!(true);
    let dry = run(&mut s, "transaction", args.clone()).unwrap();
    assert_eq!(dry["pass"], true, "{dry}");
    assert_eq!(dry["committed"], false);
    assert_eq!(dry["applied"], 0);
    assert_eq!(dry["revision"], 1);
    assert_eq!(dry["changedParts"], json!(["cover"]));
    assert_eq!(dry["impact"]["staleArtifacts"], json!(["panel.glb"]));
    assert_eq!(dry["impact"]["affectedIntents"], json!(["signal"]));
    assert!(dry["checks"][3]["result"].get("pngBase64").is_none());
    assert_eq!(s.scene(), original);
    args["dryRun"] = json!(false);
    let committed = run(&mut s, "transaction", args.clone()).unwrap();
    assert_eq!(committed["checks"], dry["checks"]);
    assert_eq!(committed["committed"], true);
    assert_eq!(committed["revision"], 2);
    let after = s.scene();
    assert_ne!(after, original);
    assert_eq!(
        run(&mut s, "transaction", args.clone()).unwrap_err().code,
        "revision_conflict"
    );
    run(&mut s, "undo", json!({})).unwrap();
    assert_eq!(s.scene(), original);
    bad["ifRevision"] = json!(3);
    args["ifRevision"] = json!(3);
    args["dryRun"] = json!(true);
    run(&mut s, "transaction", bad).unwrap();
    run(&mut s, "transaction", args).unwrap();
    run(&mut s, "redo", json!({})).unwrap();
    assert_eq!(s.scene(), after);
    assert_eq!(s.revision, 4);
}

#[test]
fn guards_fail_closed_on_side_effects_nested_calls_unsupported_or_empty_conditions() {
    let mut s = panel();
    let original = s.scene();
    for (tool, args) in [
        ("export", json!({"format":"glb"})),
        ("transaction", json!({"steps":[]})),
        ("run_workflow", json!({"workflow":{}})),
        ("visual_review", json!({"scene":original})),
        ("visual_review", json!({"images":true})),
        ("visual_review", json!({"ifRevision":1})),
        ("check_scale", json!({})),
        ("manufacture", json!({"repair":true})),
        ("detect_interference", json!({"parts":["status"]})),
    ] {
        let mut tx = slide(41);
        tx["checks"] = json!([{"id":"test","tool":tool,"args":args}]);
        assert!(run(&mut s, "transaction", tx).is_err(), "{tool}");
    }
    for (key, v) in [
        ("checks", json!([])),
        (
            "checks",
            json!([{"id":"signal","tool":"manufacture","args":{}}]),
        ),
        (
            "checks",
            json!(vec![
                json!({"id":"test","tool":"manufacture","args":{}});
                17
            ]),
        ),
        (
            "intents",
            json!([{"id":"finish","why":"Client must review."}]),
        ),
        ("impact", json!({"parts":["faceplate"]})),
        ("impact", json!({"scene":original})),
        ("steps", json!([{"op":"remove","args":{"name":"status"}}])),
    ] {
        let mut tx = slide(41);
        tx[key] = v;
        assert!(run(&mut s, "transaction", tx).is_err(), "{key}");
    }
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
}

#[test]
fn rejected_measurements_are_reported_independently_without_publishing() {
    let mut s = panel();
    let mut tx = slide(41);
    tx["checks"][0]["args"]["expectedSize"] = json!([10, 16, 2]);
    tx["checks"][1]["args"]["parts"] = json!(["cover", "absent"]);
    tx["checks"][2]["args"]["requirements"][0]["max"] = json!(50);
    let r = run(&mut s, "transaction", tx).unwrap();
    assert_eq!(r["pass"], false);
    assert_eq!(r["checks"][0]["pass"], false);
    assert!(r["checks"][1]["error"]["code"].is_string());
    assert_eq!(r["checks"][2]["pass"], false);
    assert_eq!(r["checks"][3]["pass"], true);
    assert_eq!(s.revision, 1);
}

#[test]
fn plan_checks_use_the_same_verdict_as_the_standalone_call() {
    for (tool, scene, plan) in [
        (
            "simulate_motion",
            include_str!("../examples/motion/scene.json"),
            include_str!("../examples/motion/plan.json"),
        ),
        (
            "validate_tolerances",
            include_str!("../examples/tolerance/scene.json"),
            include_str!("../examples/tolerance/plan.json"),
        ),
    ] {
        let mut s = Session::default();
        let scene: Value = serde_json::from_str(scene).unwrap();
        let mut args = json!({"plan":serde_json::from_str::<Value>(plan).unwrap()});
        if tool == "simulate_motion" {
            // The fixture's 0.9 m stroke hits the stop. Use the known safe stroke.
            args["plan"]["parameters"]["stroke"] = json!(0.75);
        }
        let transaction = json!({"dryRun":true,"ifRevision":0,
            "steps":[{"op":"load","args":{"scene":scene}}],
            "checks":[{"id":"plan","tool":tool,"args":args}]});
        let candidate = run(&mut s, "transaction", transaction).unwrap();
        assert_eq!(s.revision, 0);
        assert!(s.meshes().is_empty());
        run(&mut s, "load", json!({"scene":scene})).unwrap();
        let result = run(&mut s, tool, args).unwrap();
        let expected = if tool == "simulate_motion" {
            &result["report"]["pass"]
        } else {
            &result["pass"]
        };
        assert!(expected.is_boolean());
        let row = &candidate["checks"][0];
        assert!(row.get("error").is_none(), "{row}");
        assert_eq!(row["pass"], *expected);
        assert_eq!(candidate["pass"], *expected);
        assert!(row["result"].get("dataBase64").is_none());
    }
}
