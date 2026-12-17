use super::flatten;
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::process::Command;

#[test]
fn search_ranks_across_groups_before_pagination() {
    let mut s = Session::default();
    let mut discover = |args| run(&mut s, "discover_tools", args).unwrap();
    let all = discover(json!({"query":"clearance"}));
    let order = all["ranked"].as_array().unwrap();
    assert!(all["groups"].as_object().unwrap().len() > 1);
    assert_eq!(all["total"], order.len());
    let summary = discover(json!({"query":"clearance","summary":true}));
    assert_eq!(summary["counts"], all["counts"]);
    assert_eq!(summary["total"], all["total"]);
    assert!(summary.get("ranked").is_none() && summary.get("groups").is_none());

    for (offset, name) in order.iter().enumerate() {
        assert!(name.is_string());
        let page = discover(json!({"query":"clearance","limit":1,"offset":offset}));
        assert_eq!(page["counts"], all["counts"]);
        assert_eq!(page["total"], all["total"]);
        assert_eq!(page["ranked"], json!([name]));
        assert_eq!(flatten(&page), vec![name.clone()]);
        let next = (offset + 1 < order.len()).then_some((offset + 1) as u64);
        assert_eq!(page["nextOffset"].as_u64(), next);
    }
    let filtered = discover(json!({"query":"clearance","group":"spatial"}));
    assert_eq!(filtered["ranked"], all["groups"]["spatial"]);
    assert_eq!(filtered["total"], all["counts"]["spatial"]);
    assert_eq!(filtered["counts"].as_object().unwrap().len(), 1);
}

#[test]
fn literal_search_requires_every_substring() {
    let mut s = Session::default();
    let mut literal = |query| {
        run(
            &mut s,
            "discover_tools",
            json!({"mode":"literal","query":query}),
        )
        .unwrap()
    };
    let page = literal("INSPECT geom");
    assert!(page.get("ranked").is_none());
    assert!(flatten(&page).contains(&json!("inspect_geometry")));
    assert!(flatten(&literal("inspect nonexistentword")).is_empty());
    assert_eq!(literal("SOLVE_sketch")["groups"]["cad"][0], "solve_sketch");
}

#[test]
fn discovery_routes_tasks_and_keeps_nearby_intents_distinct() {
    let mut session = Session::default();
    for (query, expected) in [
        ("plan a workflow", "plan_design"),
        ("run the workflow", "run_workflow"),
        ("save project", "save_project"),
        ("resume my project", "resume_project"),
        ("list projects", "list_projects"),
        ("check for wrong units", "check_scale"),
        ("disassemble", "plan_disassembly"),
        ("Take this speaker apart!", "plan_disassembly"),
        ("show me an exploded view", "exploded_view"),
        ("Check for collisions", "detect_interference"),
        ("Is this watertight?", "inspect_geometry"),
        ("3D print this", "print"),
        ("fit four copies on the printer bed", "print_bed_layout"),
        ("check sliced G-code", "inspect_print"),
        ("distance between parts", "measure_between"),
        ("make a door hinge", "make_hinge"),
        ("route the cable harness", "wiring"),
        ("voltage drop along the wire", "electrical_wire_drop"),
        ("remove the background", "preview"),
        ("visual reasoning", "visual_review"),
        ("visual repair", "repair_visual"),
        ("design intent", "review_intent"),
        ("guarded edit", "transaction"),
        ("context compression", "scene_context"),
        ("mounting holes behind the display", "select_parts"),
        ("dependency tracking", "change_impact"),
        ("pick pixel", "visual_review"),
        ("render a transparent 4K PNG", "render"),
        ("import STEP", "cad_import"),
        ("export precision STEP", "cad_build"),
        ("export faceted STEP", "export"),
        ("reduce the GLB file size", "optimize"),
        ("make this part half the size", "scene_scale"),
        ("solve-sketch", "solve_sketch"),
        ("measureBetween", "measure_between"),
        ("disasembly", "plan_disassembly"),
        ("detect_interfernce", "detect_interference"),
        ("transparant png", "preview"),
    ] {
        let result = run(
            &mut session,
            "discover_tools",
            json!({"query":query,"limit":1}),
        )
        .unwrap();
        assert_eq!(result["ranked"], json!([expected]), "{query}: {result}");
    }
    let multi = run(
        &mut session,
        "discover_tools",
        json!({"query":"check interference and show an exploded view","limit":3}),
    )
    .unwrap();
    let names = multi["ranked"].as_array().unwrap();
    assert!(names.contains(&json!("detect_interference")));
    assert!(names.contains(&json!("exploded_view")));
}

#[test]
fn discovery_never_dispatches_or_corrects_an_action() {
    let mut s = Session::default();
    let call = |s: &mut Session, args| run(s, "discover_tools", args);
    let catalogue = call(&mut s, json!({})).unwrap();
    for name in flatten(&catalogue) {
        let result = call(&mut s, json!({"query":name,"limit":1})).unwrap();
        assert_eq!(result["ranked"][0], name);
    }
    for query in [
        "the a and it",
        "?!",
        "weather forecast for tomorrow",
        "qzxvpkld",
    ] {
        let empty = call(&mut s, json!({"query":query})).unwrap();
        assert_eq!(empty["ranked"], json!([]));
        assert_eq!(empty["total"], 0);
        assert_eq!(empty["groups"], json!({}));
    }
    let long = "a".repeat(4097);
    for args in [
        json!({"query":long}),
        json!({"query":true}),
        json!({"name":"detect_interfernce"}),
        json!({"name":"inspect","mode":"smart"}),
    ] {
        assert!(call(&mut s, args).is_err());
    }
    assert_eq!(
        run(&mut s, "detect_interfernce", json!({}))
            .unwrap_err()
            .code,
        "unknown_operation"
    );
    assert_eq!(s.revision, 0);
}

#[test]
fn cli_rankings_share_the_session_search_contract() {
    let result = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(["tools", "take", "this", "speaker", "apart", "--details"])
        .env("FETA_UPDATE_CHECK", "0")
        .output()
        .unwrap();
    assert!(result.status.success());
    let page: Value = serde_json::from_slice(&result.stdout).unwrap();
    let response = run(
        &mut Session::default(),
        "discover_tools",
        json!({"query":"take this speaker apart","limit":5,"details":true}),
    )
    .unwrap();
    assert_eq!(page, response);
    assert_eq!(page["ranked"][0], "plan_disassembly");
}
