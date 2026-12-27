use super::{edit, part, run, vector, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;

const TOOL: &str = "scene_fit_clearance";

fn intake() -> Session {
    // Two tabs clip opposite ends of a through-hole. The middle tab already
    // clears it. The keeper intentionally touches the frame.
    let scene = json!({"version":1,"unit":"mm","name":"Intake","parts":[
        {"name":"frame","shape":{"type":"profile_extrusion","plane":"xy","distance":4,"tolerance":0.02,
            "profile":{"type":"rectangle","size":[56,32]},
            "holes":[{"type":"rectangle","size":[24,20]}]}},
        {"name":"left","color":"#2651DA","shape":{"type":"box","size":[4,8,8],"center":[-10.5,0,2]}},
        {"name":"middle","shape":{"type":"box","size":[4,8,8],"center":[0,0,2]}},
        {"name":"right","shape":{"type":"box","size":[4,8,8],"center":[10.5,0,2]}},
        {"name":"keeper","shape":{"type":"box","size":[4,12,4],"center":[30,0,2]}}
    ]});
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    s
}

fn check_gap(s: &mut Session, a: &str, b: &str) {
    let glb = STANDARD.encode(feta::glb::packed(&s.meshes()).unwrap());
    for args in [json!({"a":a,"b":b}), json!({"a":a,"b":b,"glbBase64":glb})] {
        let result = run(s, "measure_between", args).unwrap();
        let mm = result["distance"].as_f64().unwrap() * 1000.;
        assert!((1.0..=1.05).contains(&mm), "{a} to {b}: {mm} mm");
    }
}

#[test]
fn fit_both_sides_of_an_opening_without_disturbing_existing_mates() {
    let mut s = intake();
    let query = json!({"query":"fit clearance","limit":1});
    let found = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(found["ranked"][0], TOOL);
    let spec = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let required = spec["tool"]["inputSchema"]["required"].as_array().unwrap();
    for key in ["parts", "clearanceMm", "maxMoveMm"] {
        assert!(required.contains(&json!(key)));
    }

    let original = s.scene();
    let args = json!({"parts":["middle","left","right"],"clearanceMm":1,"maxMoveMm":2});
    let proposal = run(&mut s, TOOL, args.clone()).unwrap();
    let mut recipe = json!({"lockParts":["left"],"steps":[{"op":TOOL,"args":args}]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    recipe["lockParts"] = json!(["frame", "keeper"]);
    let mut job =
        json!({"ifRevision":1,"dryRun":true,"steps":[{"op":"model_recipe","args":recipe}]});
    let preview = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(preview["committed"], false);
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), original);
    job["dryRun"] = json!(false);
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["changedParts"], json!(["left", "right"]));
    assert_eq!(result["recipes"], preview["recipes"]);
    let step = &result["recipes"][0]["steps"][0];
    assert_eq!(step["bakedParts"], json!([]));
    assert_eq!(step["clearance"], proposal["clearance"]);
    assert_eq!(proposal["scene"], json!(s.scene()));
    let moves = step["clearance"]["parts"].as_array().unwrap();
    assert_eq!(moves.len(), 3);
    for (i, name, sign) in [(1, "left", 1.), (3, "right", -1.)] {
        let row = moves.iter().find(|m| m["part"] == name).unwrap();
        let dx = row["offsetMm"][0].as_f64().unwrap();
        assert!((1.5..=1.55).contains(&(sign * dx)));
        vector(&row["offsetMm"], [dx, 0., 0.]);
        let mut restored = part(&proposal, name).clone();
        restored["shape"]["center"][0] = json!(original.parts[i].shape)["center"][0].clone();
        assert_eq!(restored, json!(original.parts[i]));
        check_gap(&mut s, name, "frame");
    }
    for i in [0, 2, 4] {
        assert_eq!(s.scene().parts[i], original.parts[i]);
    }
    assert_eq!(
        run(&mut s, "transaction", job).unwrap_err().code,
        "revision_conflict"
    );
    assert_eq!(s.revision, 2);
}

#[test]
fn sloping_open_surface_needs_more_than_one_mm_of_vertical_separation() {
    // At x = 1 the lower face of the pad crosses z = x/2 by 0.25 mm.
    // Raising it 0.25 + sqrt(1 + 0.5^2) mm gives 1 mm normal clearance.
    let args = json!({"parts":["pad"],"clearanceMm":1,"maxMoveMm":2,
    "scene":{"version":1,"unit":"mm","name":"Ramp","parts":[
        {"name":"pad","shape":{"type":"box","size":[2,2,2],"center":[0,0,1.25]}},
        {"name":"ramp","shape":{"type":"mesh","indices":[0,1,2,0,2,3],
            "positions":[[-10,-10,-5],[10,-10,5],[10,10,5],[-10,10,-5]]}}
    ]}});
    let proposal = edit(TOOL, args);
    let offset = &proposal["clearance"]["parts"][0]["offsetMm"];
    let dz = offset[2].as_f64().unwrap();
    assert!((0.0..=0.05).contains(&(dz - (0.25 + 1.25_f64.sqrt()))));
    vector(offset, [0., 0., dz]);
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
    check_gap(&mut s, "pad", "ramp");
}

#[test]
fn positive_surface_distance_does_not_excuse_solid_containment() {
    let scene = json!({"version":1,"unit":"mm","name":"Nested","parts":[
        {"name":"inner","shape":{"type":"box","size":[2,2,2]}},
        {"name":"outer","shape":{"type":"box","size":[20,20,20]}}
    ]});
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    for name in ["inner", "outer"] {
        let args = json!({"parts":[name],"clearanceMm":1,"maxMoveMm":3});
        assert!(run(&mut s, TOOL, args).is_err());
    }
    assert_eq!(s.revision, 1);
}

#[test]
fn reject_bad_requests_and_insufficient_travel_without_partial_changes() {
    let mut s = intake();
    let before = s.scene();
    for args in [
        json!({"parts":["left","right"],"clearanceMm":1,"maxMoveMm":1.4}),
        json!({"parts":["left","left"],"clearanceMm":1,"maxMoveMm":2}),
        json!({"parts":["left"],"clearanceMm":0,"maxMoveMm":2}),
        json!({"parts":["left"],"clearanceMm":1,"maxMoveMm":0}),
        json!({"parts":["left"],"clearanceMm":1,"maxMoveMm":2,"ifRevision":0}),
        json!({"clearanceMm":1,"maxMoveMm":2}),
    ] {
        assert!(run(&mut s, TOOL, args.clone()).is_err(), "{args}");
        assert_eq!(s.revision, 1);
        assert_eq!(s.scene(), before);
    }
}

#[test]
fn a_new_obstacle_blocks_the_second_repair_and_rolls_back_the_whole_job() {
    let mut s = intake();
    let original = s.scene();
    // The left tab could move. Moving the right tab off the frame would
    // close its initially clear 1.5 mm gap to the divider.
    let divider = json!({"name":"divider","unit":"mm",
        "shape":{"type":"box","size":[2,8,8],"center":[6,0,2]}});
    let recipe = json!({"lockParts":["divider","frame"],"steps":[
        {"op":TOOL,"args":{"parts":["left","right"],"clearanceMm":1,"maxMoveMm":2}}
    ]});
    let job = json!({"ifRevision":1,"steps":[
        {"op":"put","args":{"part":divider}},
        {"op":"model_recipe","args":recipe}
    ]});
    let err = run(&mut s, "transaction", job).unwrap_err();
    assert_eq!(err.report.unwrap()["index"], 1);
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
}

#[test]
fn a_native_pass_can_still_need_a_correction_after_packing() {
    // Packing rounds this 4.96 mm rail up to 5 mm on its local grid.
    let scene = json!({"version":1,"unit":"mm","name":"Gauge","parts":[
        {"name":"rail","shape":{"type":"box","size":[200,4.96,20],"center":[0,2.48,0]}},
        {"name":"pad","shape":{"type":"box","size":[6,2,4],"center":[0,6.97,0]}}
    ]});
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let args = json!({"a":"rail","b":"pad"});
    let native = run(&mut s, "measure_between", args).unwrap();
    assert!(native["distance"].as_f64().unwrap() > 0.001);
    let glb = STANDARD.encode(feta::glb::packed(&s.meshes()).unwrap());
    let packed = json!({"a":"rail","b":"pad","glbBase64":glb});
    let measured = run(&mut s, "measure_between", packed).unwrap();
    assert!(measured["distance"].as_f64().unwrap() < 0.001);
    let fit = json!({"parts":["pad"],"clearanceMm":1,"maxMoveMm":0.1});
    let proposal = run(&mut s, TOOL, fit.clone()).unwrap();
    let delta = &proposal["clearance"]["parts"][0]["offsetMm"];
    assert!((0.03..0.04).contains(&delta[1].as_f64().unwrap()));
    run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
    check_gap(&mut s, "rail", "pad");
    let again = run(&mut s, TOOL, fit).unwrap();
    vector(&again["clearance"]["parts"][0]["offsetMm"], [0.; 3]);
}

#[test]
fn exact_search_step_allows_for_rounding_after_rebuild() {
    let scene = json!({"name":"Seat","version":1,"unit":"mm","parts":[
        {"name":"base","shape":{"type":"box","size":[4,20,20],"center":[15,0,0]}},
        {"name":"pad","shape":{"type":"box","size":[4,10,10],"center":[19,0,0]}}
    ]});
    let args = json!({"scene":scene,"parts":["pad"],"clearanceMm":1,"maxMoveMm":2});
    let result = edit(TOOL, args);
    let row = &result["clearance"]["parts"][0];
    let dx = row["offsetMm"][0].as_f64().unwrap();
    assert!((1.0..1.01).contains(&dx));
}
