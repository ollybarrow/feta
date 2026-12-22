use super::{json, run, Session, Value, TOOL};

fn rail(name: &str) -> Value {
    json!({"op":"extrude_profile","args":{"name":name,"distance_mm":2,
        "profile":{"type":"rectangle","size_mm":[20,8]}}})
}

fn pipe(name: &str) -> Value {
    json!({"op":"sweep_tube","args":{"name":name,"outside_mm":10,"wall_mm":1,
        "path_mm":[[0,0,0],[0,0,40]]}})
}

fn patch() -> Value {
    json!({"op":"fit_surface","args":{"name":"skin","unit":"cm","tolerance":0.01,
        "grid":[[[0,0,0],[4,0,0]],[[0,3,0],[4,3,0]]]}})
}

fn seeded() -> Session {
    let mut s = Session::default();
    let scene = json!({"version":1,"name":"Nose","unit":"mm","parts":[
        {"name":"lamp","shape":{"type":"box","size":[5,4,3]}},
        {"name":"duct","color":"#225577","material":{"metallic":0.5},
            "shape":{"type":"box","size":[20,8,2]}}]});
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    s
}

fn transaction(recipe: Value) -> Value {
    json!({"ifRevision":1,"steps":[{"op":TOOL,"args":recipe}]})
}

#[test]
fn generate_from_empty_and_match_standalone_geometry_and_measurements() {
    let mut s = Session::default();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let ops =
        &schema["tool"]["inputSchema"]["properties"]["steps"]["items"]["properties"]["op"]["enum"];
    let steps = [
        rail("rim"),
        patch(),
        pipe("duct"),
        json!({"op":"revolve_profile","args":{"name":"socket",
            "profile_mm":[[0,2],[0,6],[4,6],[4,2]]}}),
    ];
    let reply = run(&mut s, TOOL, json!({"steps":steps})).unwrap();
    for (i, step) in steps.iter().enumerate() {
        let op = step["op"].as_str().unwrap();
        assert!(ops.as_array().unwrap().contains(&step["op"]));
        let args = &step["args"];
        let standalone = run(&mut s, op, args.clone()).unwrap();
        let report = &reply["steps"][i];
        let key = if op == "fit_surface" {
            "report"
        } else {
            "measurements"
        };
        assert_eq!(reply["scene"]["parts"][i], standalone["part"]);
        assert_eq!(report["measurements"], standalone[key]);
        assert_eq!(report["generated"], args["name"]);
        assert_eq!(report["added"], json!([args["name"]]));
        assert_eq!(report["removed"], json!([]));
        assert_eq!(report["bakedParts"], json!([]));
    }
    assert_eq!(s.revision, 0);
    assert!(s.scene().parts.is_empty());
}

#[test]
fn replacement_is_guarded_preserves_finish_and_undo_restores_the_seed() {
    let mut s = seeded();
    let before = s.scene();
    let mut step = pipe("duct");
    step["replace"] = json!(true);
    step["saveAs"] = json!("made");
    step["args"]["path_mm"][1][2] = json!("$length");
    let request = transaction(json!({
        "parameters":{"length":40},"overrides":{"length":60},"lockParts":["lamp"],
        "steps":[step,{"op":"scene_translate","use":"made","args":{"offset":[0,0,0.025]}}],
        "checks":[{"id":"envelope","tool":"check_scale","args":{
            "part":"duct","unit":"mm","expectedSize":[10,10,60],"tolerance":0.001}}]
    }));
    let done = run(&mut s, "transaction", request.clone()).unwrap();
    assert_eq!(done["committed"], true, "{done}");
    assert_eq!(done["changedParts"], json!(["duct"]));
    let report = &done["recipes"][0];
    assert_eq!(report["selections"]["made"], json!(["duct"]));
    assert_eq!(report["steps"][0]["added"], json!([]));
    assert_eq!(report["steps"][0]["removed"], json!([]));
    assert_eq!(s.scene().parts[0], before.parts[0]);
    let duct = s.inspect(Some("duct")).unwrap();
    assert_eq!(duct["source"]["color"], "#225577");
    assert_eq!(duct["source"]["material"]["metallic"], 0.5);
    assert_eq!(duct["source"]["material"]["keep_positions"], true);
    assert!((duct["mesh"]["min"][2].as_f64().unwrap() - 0.025).abs() < 1e-6);
    let stale = run(&mut s, "transaction", request).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), before);
}

#[test]
fn failed_fit_stops_a_transaction_after_an_earlier_generator() {
    let mut s = seeded();
    let before = s.scene();
    let mut failed = patch();
    failed["args"]["checkpoints"] = json!([[2, 1, 1]]);
    let recipe = json!({"steps":[rail("rail"),failed]});
    let fault = run(&mut s, "transaction", transaction(recipe)).unwrap_err();
    let report = fault.report.unwrap();
    assert_eq!(report["applied"], 0);
    assert_eq!(report["recipe"]["index"], 1);
    assert_eq!(report["recipe"]["op"], "fit_surface");
    assert_eq!(report["recipe"]["cause"]["packed"]["pass"], false);
    assert!(report["recipe"]["cause"]["reason"].is_string());
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn seed_locks_apply_at_every_step_including_transient_edits() {
    let mut s = seeded();
    let before = s.scene();
    let mut replace = pipe("lamp");
    replace["replace"] = json!(true);
    let move_by =
        |dx: f64| json!({"op":"scene_translate","args":{"parts":["lamp"],"offset":[dx,0,0]}});
    for steps in [
        json!([rail("rail"), replace]),
        json!([move_by(0.1), move_by(-0.1)]),
        json!([{"op":"scene_extract","args":{"name":"duct","parts":["duct"]}}]),
        json!([{"op":"scene_material","args":{"parts":["lamp"],"material":{"metallic":1}}}]),
    ] {
        let recipe = json!({"steps":steps,"lockParts":["lamp"]});
        assert!(run(&mut s, "transaction", transaction(recipe)).is_err());
    }
    for names in [json!([]), json!(["lamp", "lamp"]), json!(["rail"])] {
        let recipe = json!({"steps":[rail("rail")],"lockParts":names});
        assert!(run(&mut s, TOOL, recipe).is_err());
    }
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn reject_accidental_overwrite_and_invalid_generator_selections() {
    let mut s = seeded();
    let mut absent = rail("missing");
    absent["replace"] = json!(true);
    let mut capture = pipe("duct");
    capture["replace"] = json!(true);
    capture["capture"] = json!("added");
    capture["saveAs"] = json!("added");
    let mut guarded = patch();
    guarded["args"]["ifRevision"] = json!(1);
    let mut select = pipe("new");
    select["use"] = json!("made");
    let mut first = rail("rail");
    first["saveAs"] = json!("made");
    let edit = json!({"op":"scene_translate","args":{"offset":[1,0,0]},"replace":false});
    for step in [rail("duct"), absent, capture, guarded, select, edit] {
        let recipe = json!({"steps":[first,step]});
        assert!(run(&mut s, TOOL, recipe).is_err());
    }
    let result = run(&mut s, TOOL, json!({"steps":[first]})).unwrap();
    assert_eq!(result["selections"]["made"], json!(["rail"]));
}

#[test]
fn supplied_seed_locks_and_added_capture_are_local_to_the_proposal() {
    let mut s = seeded();
    let before = s.scene();
    let mut skin = patch();
    skin["capture"] = json!("added");
    skin["saveAs"] = json!("new");
    let mut request = json!({
        "scene":{"version":1,"name":"Fixture","unit":"in","parts":[
            {"name":"jig","shape":{"type":"box","size":[1,1,1]}}]},
        "lockParts":["jig"],"steps":[skin,{"op":"scene_material","use":"new",
            "args":{"color":"#336677","material":{"double_sided":true}}}],
        "checks":[{"id":"fixture","tool":"check_scale","args":{"part":"jig",
             "unit":"mm","expectedSize":[25.4,25.4,25.4],"tolerance":0.001}}]
    });
    let result = run(&mut s, TOOL, request.clone()).unwrap();
    assert_eq!(result["pass"], true);
    assert_eq!(result["selections"]["new"], json!(["skin"]));
    let parts = &result["scene"]["parts"];
    assert_eq!(parts[0]["name"], "jig");
    assert_eq!(parts[1]["color"], "#336677");
    assert_eq!(parts[1]["shape"]["grid"][1][1], json!([0.04, 0.03, 0.]));
    request["lockParts"] = json!(["lamp"]);
    assert!(run(&mut s, TOOL, request).is_err());
    assert_eq!(s.scene(), before);
}
