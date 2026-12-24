use super::{json, run, Session, Value, TOOL};

fn scene() -> Value {
    json!({"version":1,"name":"Display","unit":"mm","parts":[
        {"name":"post","shape":{"type":"box","size":[4,4,6],"center":[20,10,-3]}},
        {"name":"bezel","shape":{"type":"box","size":[56,38,10],"center":[0,0,5]}}
    ]})
}

fn seed() -> Session {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":scene()})).unwrap();
    s
}

fn recipe() -> Value {
    // The opening has a 1 mm allowance on each side. Its two measured walls
    // constrain both the screen width and the offset from the panel centre.
    json!({
        "parameters":{"width":18,"offset":0,"span":{"$add":["$width",2]}},
        "overrides":{"width":20},"lockParts":["post"],
        "steps":[{"op":"extrude_profile","replace":true,"args":{
            "name":"bezel","distance_mm":10,"profile":{"type":"rectangle","size_mm":[56,38]},
            "holes":[{"type":"rectangle","size_mm":["$span",14],"center_mm":["$offset",0]}]
        }}],
        "fit":{"parameters":[{"parameter":"offset","min":-2,"max":2},
                             {"parameter":"width","min":16,"max":26}],
            "targets":[{"name":"bezel","unit":"mm","tolerance":0.05,
                "points":[[-11.5,-2,5],[-11.5,0,5],[13,3,5]]}],
            "verify":[{"name":"bezel","unit":"cm","tolerance":0.005,
                "points":[[-1.15,0.3,0.7],[1.3,-0.3,0.3]]}]}
    })
}

fn transaction(plan: Value) -> Value {
    json!({"ifRevision":1,"steps":[{"op":TOOL,"args":plan}]})
}

#[test]
fn discover_recover_and_replay_coupled_dimensions() {
    let mut s = seed();
    let before = s.scene();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let fields = &schema["tool"]["inputSchema"]["properties"]["fit"]["properties"];
    let bounds = &fields["parameters"];
    assert_eq!(bounds["minItems"], 2);
    assert_eq!(bounds["maxItems"], 4);
    for key in ["parameter", "min", "max"] {
        assert!(bounds["items"]["properties"].get(key).is_some());
    }

    let model = run(&mut s, TOOL, recipe()).unwrap();
    let fit = &model["fit"];
    assert_eq!(model["pass"], true, "{fit}");
    assert!((1..=20).contains(&fit["evaluations"].as_u64().unwrap()));
    assert_eq!(fit["initial"]["width"].as_f64(), Some(20.));
    assert_eq!(fit["initial"]["offset"].as_f64(), Some(0.));
    let initial = (1.5_f64).sqrt(); // RMS of 0.5, 0.5 and 2 mm.
    assert!((fit["initialRmsMm"].as_f64().unwrap() - initial).abs() < 0.001);
    assert!(fit["rmsMm"].as_f64().unwrap() < 0.05);
    for (name, goal) in [("width", 22.5), ("offset", 0.75)] {
        assert_eq!(fit["values"][name], model["parameters"][name]);
        assert!((fit["values"][name].as_f64().unwrap() - goal).abs() < 0.05);
    }
    assert!((model["parameters"]["span"].as_f64().unwrap() - 24.5).abs() < 0.05);
    for group in ["targets", "verify"] {
        for kind in ["native", "packed"] {
            assert_eq!(fit[group]["parts"][0][kind]["pass"], true);
        }
    }
    let mut replay = recipe();
    replay.as_object_mut().unwrap().remove("fit");
    replay["overrides"] = fit["values"].clone();
    assert_eq!(run(&mut s, TOOL, replay).unwrap()["scene"], model["scene"]);
    assert_eq!(s.scene(), before);

    let job = transaction(recipe());
    let applied = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(applied["committed"], true);
    assert_eq!(applied["changedParts"], json!(["bezel"]));
    assert_eq!(applied["recipes"][0]["fit"], *fit);
    assert_eq!(s.scene().parts[0], before.parts[0]);
    let stale = run(&mut s, "transaction", job).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    assert_eq!(s.revision, 2);
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), before);
}

#[test]
fn holdout_and_guards_veto_but_do_not_steer_the_fit() {
    let mut s = seed();
    let before = s.scene();
    let best = run(&mut s, TOOL, recipe()).unwrap()["fit"].clone();
    let mut miss = recipe();
    miss["fit"]["verify"][0]["points"][1][0] = json!(1.1);
    let mut guard = recipe();
    guard["checks"] = json!([{"id":"panel","tool":"check_scale","args":{
        "part":"bezel","unit":"mm","expectedSize":[54,38,10],"tolerance":0.1}}]);
    for plan in [miss, guard] {
        let proposal = run(&mut s, TOOL, plan.clone()).unwrap();
        assert_eq!(proposal["pass"], false);
        assert!(proposal.get("scene").is_none());
        for key in ["values", "targets", "evaluations", "rmsMm"] {
            assert_eq!(proposal["fit"][key], best[key]);
        }
        let rejected = run(&mut s, "transaction", transaction(plan)).unwrap();
        assert_eq!(rejected["committed"], false);
        assert_eq!(rejected["applied"], 0);
        assert_eq!(s.revision, 1);
        assert_eq!(s.scene(), before);
    }
}

#[test]
fn unreachable_target_respects_box_constraints_and_evaluation_budget() {
    let mut s = seed();
    let mut plan = recipe();
    plan["fit"]["parameters"][1]["max"] = json!(21);
    plan["fit"]["maxEvaluations"] = json!(6);
    let out = run(&mut s, TOOL, plan).unwrap();
    let fit = &out["fit"];
    assert_eq!(out["pass"], false);
    assert_eq!(fit["targets"]["pass"], false);
    assert!((1..=6).contains(&fit["evaluations"].as_u64().unwrap()));
    assert!((16.0..=21.0).contains(&fit["values"]["width"].as_f64().unwrap()));
    assert!((-2.0..=2.0).contains(&fit["values"]["offset"].as_f64().unwrap()));
    assert_eq!(s.revision, 1);
}

#[test]
fn every_trial_must_preserve_locked_seed_geometry() {
    let mut s = seed();
    let before = s.scene();
    let mut plan = recipe();
    plan["scene"] = scene();
    plan["scene"]["parts"][0]["shape"]["center"][1] = json!({"$add":[10,"$offset"]});
    let fault = run(&mut s, "transaction", transaction(plan)).unwrap_err();
    assert!(fault.message.contains("locked part"), "{fault:?}");
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn reject_ambiguous_or_invalid_joint_fit_specs() {
    let mut s = seed();
    let before = s.scene();
    let first = recipe()["fit"]["parameters"][0].clone();
    for (key, value) in [
        ("parameters", json!([])),
        ("parameters", json!([first])),
        ("parameters", json!([first, first])),
        ("parameters", json!(vec![first; 5])),
        ("maxEvaluations", json!(33)),
        ("parameter", json!("width")),
        ("min", json!(16)),
    ] {
        let mut plan = recipe();
        plan["fit"][key] = value;
        assert!(run(&mut s, TOOL, plan).is_err(), "{key}");
    }
    for (key, value) in [
        ("parameter", json!("span")),
        ("parameter", json!("unknown")),
        ("min", json!(21)), // Excludes the width override.
        ("max", json!(15)),
        ("unexpected", json!(true)),
    ] {
        let mut plan = recipe();
        plan["fit"]["parameters"][1][key] = value;
        assert!(run(&mut s, TOOL, plan).is_err(), "{key}");
    }
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn recover_both_spans_and_offsets_with_one_shared_budget() {
    let mut plan = recipe();
    plan["parameters"]["height"] = json!(14);
    plan["parameters"]["y"] = json!(0);
    let hole = &mut plan["steps"][0]["args"]["holes"][0];
    hole["size_mm"][1] = json!("$height");
    hole["center_mm"][1] = json!("$y");
    plan["fit"]["parameters"].as_array_mut().unwrap().extend([
        json!({"parameter":"height","min":10,"max":20}),
        json!({"parameter":"y","min":-2,"max":2}),
    ]);
    let points = plan["fit"]["targets"][0]["points"].as_array_mut().unwrap();
    points.extend([json!([0, -6.5, 5]), json!([0, 8.5, 5])]);
    let out = run(&mut seed(), TOOL, plan).unwrap();
    let fit = &out["fit"];
    assert_eq!(out["pass"], true, "{fit}");
    assert!(fit["evaluations"].as_u64().unwrap() <= 20);
    assert!((fit["values"]["height"].as_f64().unwrap() - 15.).abs() < 0.05);
    assert!((fit["values"]["y"].as_f64().unwrap() - 1.).abs() < 0.05);
}
