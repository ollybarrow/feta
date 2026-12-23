use super::{json, run, Session, Value, TOOL};

fn seed() -> Session {
    let mut s = Session::default();
    let scene = json!({"version":1,"name":"Case","unit":"mm","parts":[
        {"name":"lamp","shape":{"type":"box","size":[5,5,5],"center":[-50,0,0]}},
        {"name":"cap","color":"#225577","shape":{"type":"box","size":[60,40,2]}}]});
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    s
}

fn recipe() -> Value {
    json!({
        "parameters":{"depth":6,"cut":{"$mul":["$depth",1]}},
        "overrides":{"depth":8},"lockParts":["lamp"],
        "steps":[{"op":"extrude_profile","replace":true,"args":{
            "name":"cap","distance_mm":"$cut","profile":{"type":"rectangle","size_mm":[60,40]}}}],
        "fit":{"parameter":"depth","min":3,"max":19,
            "targets":[{"name":"cap","unit":"mm","points":[[0,0,13.75]],"tolerance":0.05}],
            "verify":[{"name":"cap","unit":"cm","points":[[1,-1,1.375]],"tolerance":0.005}]}
    })
}

fn transaction(args: Value) -> Value {
    json!({"ifRevision":1,"steps":[{"op":TOOL,"args":args}]})
}

#[test]
fn fit_is_discoverable_and_replays_as_an_ordinary_override() {
    let mut s = seed();
    let before = s.scene();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let fields = &schema["tool"]["inputSchema"]["properties"]["fit"]["properties"];
    for key in [
        "parameter",
        "min",
        "max",
        "targets",
        "verify",
        "maxEvaluations",
    ] {
        assert!(fields.get(key).is_some(), "{key}");
    }

    let proposal = run(&mut s, TOOL, recipe()).unwrap();
    assert_eq!(proposal["pass"], true, "{proposal}");
    let fit = &proposal["fit"];
    assert_eq!(fit["parameter"], "depth");
    assert_eq!(fit["initial"].as_f64(), Some(8.));
    assert!((fit["initialRmsMm"].as_f64().unwrap() - 5.75).abs() < 0.001);
    assert!(fit["rmsMm"].as_f64().unwrap() < 0.05);
    assert_eq!(fit["value"], proposal["parameters"]["cut"]);
    assert!((fit["value"].as_f64().unwrap() - 13.75).abs() < 0.05);
    assert!((1..=20).contains(&fit["evaluations"].as_u64().unwrap()));
    for name in ["targets", "verify"] {
        for surface in ["native", "packed"] {
            assert_eq!(fit[name]["parts"][0][surface]["pass"], true);
        }
    }
    let mut replay = recipe();
    replay.as_object_mut().unwrap().remove("fit");
    replay["overrides"]["depth"] = fit["value"].clone();
    assert_eq!(
        run(&mut s, TOOL, replay).unwrap()["scene"],
        proposal["scene"]
    );
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);

    let args = transaction(recipe());
    let applied = run(&mut s, "transaction", args.clone()).unwrap();
    assert_eq!(applied["committed"], true);
    assert_eq!(applied["recipes"][0]["fit"], *fit);
    assert_eq!(applied["changedParts"], json!(["cap"]));
    assert_eq!(s.scene().parts[0], before.parts[0]);
    let cap = s.inspect(Some("cap")).unwrap();
    assert_eq!(cap["source"]["color"], "#225577");
    assert!((cap["mesh"]["max"][2].as_f64().unwrap() * 1000. - 13.75).abs() < 0.05);
    let stale = run(&mut s, "transaction", args).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    assert_eq!(s.revision, 2);
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), before);
}

#[test]
fn pooled_error_weights_each_observation_once_and_rebuilds_both_parts() {
    let mut s = seed();
    let mut plan = recipe();
    let mut second = plan["steps"][0].clone();
    second["replace"] = json!(false);
    second["args"]["name"] = json!("other");
    second["args"]["origin_mm"] = json!([80, 0, 0]);
    plan["steps"].as_array_mut().unwrap().push(second);
    plan["fit"].as_object_mut().unwrap().remove("verify");
    // The least squares fit to three 9 mm points and one 15 mm point is 10.5 mm.
    plan["fit"]["targets"] = json!([
        {"name":"cap","unit":"mm","points":[[-3,0,9],[0,0,9],[3,0,9]],"tolerance":5},
        {"name":"other","unit":"cm","points":[[8,0,1.5]],"tolerance":0.5}
    ]);
    let proposal = run(&mut s, TOOL, plan).unwrap();
    assert_eq!(proposal["pass"], true, "{proposal}");
    assert!((proposal["fit"]["value"].as_f64().unwrap() - 10.5).abs() < 0.05);
    assert_eq!(proposal["fit"]["targets"]["pointCount"], 4);
}

#[test]
fn both_endpoints_are_candidates_even_with_a_small_budget() {
    for depth in [3., 19.] {
        let mut plan = recipe();
        plan["fit"]["maxEvaluations"] = json!(6);
        plan["fit"]["targets"][0]["points"][0][2] = json!(depth);
        plan["fit"].as_object_mut().unwrap().remove("verify");
        let response = run(&mut seed(), TOOL, plan).unwrap();
        assert_eq!(response["pass"], true);
        assert_eq!(response["fit"]["value"].as_f64(), Some(depth));
        assert!(response["fit"]["evaluations"].as_u64().unwrap() <= 6);
    }
}

#[test]
fn holdouts_and_final_guards_veto_without_steering_or_mutating() {
    let mut s = seed();
    let before = s.scene();
    let best = run(&mut s, TOOL, recipe()).unwrap()["fit"]["value"].clone();
    let mut miss = recipe();
    miss["fit"]["verify"][0]["points"][0][2] = json!(1.6);
    let mut guard = recipe();
    guard["checks"] = json!([{"id":"width","tool":"check_scale","args":{
        "part":"cap","unit":"mm","expectedSize":[61,40,13.75],"tolerance":0.1}}]);
    let mut unreachable = recipe();
    unreachable["fit"]["max"] = json!(11);
    for (index, plan) in [miss, guard, unreachable].into_iter().enumerate() {
        let result = run(&mut s, TOOL, plan.clone()).unwrap();
        assert_eq!(result["pass"], false);
        assert!(result.get("scene").is_none());
        assert_eq!(result["fit"]["targets"]["pass"], index != 2);
        if index < 2 {
            assert_eq!(result["fit"]["value"], best);
            assert_eq!(result["fit"]["verify"]["pass"], index == 1);
        }
        let done = run(&mut s, "transaction", transaction(plan)).unwrap();
        assert_eq!(done["committed"], false);
        assert_eq!(done["applied"], 0);
        assert_eq!(s.scene(), before);
        assert_eq!(s.revision, 1);
    }
}

#[test]
fn reject_invalid_fit_requests_without_skipping_broken_candidates() {
    let mut s = seed();
    let before = s.scene();
    for (key, bad) in [
        ("min", json!(0)), // Zero extrusion is invalid at this endpoint.
        ("min", json!(9)),
        ("max", json!(3)),
        ("parameter", json!("cut")),
        ("parameter", json!("missing")),
        ("maxEvaluations", json!(5)),
        ("maxEvaluations", json!(33)),
        ("targets", json!([])),
        ("verify", json!([])),
        ("unexpected", json!(true)),
    ] {
        let mut plan = recipe();
        plan["fit"][key] = bad;
        assert!(run(&mut s, TOOL, plan).is_err(), "{key}");
    }
    let mut plan = recipe();
    plan["lockParts"] = json!(["cap"]);
    assert!(run(&mut s, "transaction", transaction(plan)).is_err());
    let mut mixed = transaction(recipe());
    mixed["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({"op":"remove","args":{"name":"lamp"}}));
    assert!(run(&mut s, "transaction", mixed).is_err());
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn fitting_cannot_resize_a_locked_part_in_a_parameterized_seed() {
    let mut s = seed();
    let mut plan = recipe();
    plan["scene"] = json!({"version":1,"name":"Protected","unit":"mm","parts":[
        {"name":"lamp","shape":{"type":"box","size":["$depth",5,5],"center":[-50,0,0]}},
        {"name":"cap","shape":{"type":"box","size":[60,40,2]}}]});
    let before = s.scene();
    let fault = run(&mut s, "transaction", transaction(plan)).unwrap_err();
    assert!(fault.message.contains("locked part"));
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}
