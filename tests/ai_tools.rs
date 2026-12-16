use feta::{
    operations::{run, Fault},
    session::Session,
};
use serde_json::{json, Value};

fn cube(name: &str) -> Value {
    json!({"name":name,"shape":{"type":"box","size":[0.1,0.1,0.1]}})
}

fn call(s: &mut Session, op: &str, fields: Value) -> Value {
    run(s, op, fields).unwrap_or_else(|e| panic!("{op} failed: {e:?}"))
}

#[test]
fn discovery_matches_dispatch_and_shares_schemas() {
    let mut s = Session::default();
    let result = call(&mut s, "discover_tools", json!({}));
    let mut names = std::collections::BTreeSet::new();
    for group in result["groups"].as_object().unwrap().values() {
        for tool in group.as_array().unwrap() {
            let name = tool.as_str().unwrap();
            assert!(names.insert(name), "{name}");
            let row = call(&mut s, "discover_tools", json!({"name":name}));
            assert_eq!(row["tool"]["name"], name);
            let schema = &row["tool"]["inputSchema"];
            let props = schema["properties"].as_object().unwrap();
            for key in schema["required"].as_array().into_iter().flatten() {
                assert!(
                    props.contains_key(key.as_str().unwrap()),
                    "missing {key} in {name}"
                );
            }
            assert_eq!(schema["additionalProperties"], false, "{name}");
            let e = run(&mut s, name, json!({"unexpected":true})).unwrap_err();
            assert_eq!(e.code, "invalid_request", "{name}");
            if props.contains_key("ifRevision") {
                let mut stub = json!({"ifRevision":99});
                for key in schema["required"].as_array().into_iter().flatten() {
                    stub[key.as_str().unwrap()] = json!(true);
                }
                let Fault { code, .. } = run(&mut s, name, stub).unwrap_err();
                assert_eq!(code, "revision_conflict", "{name}");
            }
        }
    }
    for name in [
        "create_sketch",
        "solve_sketch",
        "extrude",
        "revolve",
        "sweep",
        "loft",
        "shell",
        "pattern",
        "edit_feature",
        "rollback",
        "inspect_geometry",
        "query_faces",
        "measure_between",
        "find_free_space",
        "section_view",
        "detect_interference",
        "visual_compare",
        "explain_model",
        "run_engineering_loop",
        "optimise_design",
        "simulate_load",
        "simulate_motion",
        "validate_tolerances",
        "suggest_material",
        "find_weak_points",
        "discover_tools",
        "plan_design",
        "spawn_specialist",
        "review_design",
        "remember_solution",
        "retrieve_designs",
        "compare_variants",
        "verify_requirements",
    ] {
        assert!(names.contains(name), "missing advertised tool {name}");
    }
    let hits = call(
        &mut s,
        "discover_tools",
        json!({"query":"SOLVE_sketch","details":true}),
    );
    assert_eq!(hits["groups"]["cad"][0]["name"], "solve_sketch");
    assert_eq!(s.revision, 0);
}

#[test]
fn atomic_edits_one_revision_preview_undo_and_redo() {
    let mut s = Session::default();
    call(&mut s, "put", json!({"part":cube("body")}));
    let changes = json!({"ifRevision":1,"steps":[
        {"op":"edit","args":{"name":"body","changes":{"color":"#ff0000"}}},
        {"op":"put","args":{"part":cube("cap")}}
    ],"preview":true});
    let after = call(&mut s, "transaction", changes.clone());
    assert_eq!(after["revision"], 2);
    assert_eq!(after["parts"], 2);
    assert!(after["pngBase64"].as_str().unwrap().starts_with("iVBOR"));
    let err = run(&mut s, "transaction", changes).unwrap_err();
    assert_eq!(err.code, "revision_conflict");
    let undo = call(&mut s, "undo", json!({"ifRevision":2}));
    assert_eq!(undo["revision"], 3);
    assert_eq!(undo["parts"], 1);
    assert_eq!(
        call(&mut s, "inspect", json!({"name":"body"}))["source"]["color"],
        Value::Null
    );
    assert_eq!(call(&mut s, "redo", json!({"ifRevision":3}))["revision"], 4);
    assert_eq!(
        call(&mut s, "inspect", json!({"name":"body"}))["source"]["color"],
        "#ff0000"
    );
    call(&mut s, "undo", json!({}));
    call(&mut s, "remove", json!({"name":"body"}));
    assert!(run(&mut s, "redo", json!({})).is_err());
    assert_eq!(s.revision, 6);
}

#[test]
fn failed_transaction_preserves_scene_and_redo() {
    let mut s = Session::default();
    call(&mut s, "put", json!({"part":cube("body")}));
    call(&mut s, "undo", json!({}));
    for op in [
        "remove",
        "export",
        "transaction",
        "undo",
        "spawn_specialist",
        "remember_solution",
    ] {
        let err = run(
            &mut s,
            "transaction",
            json!({"steps":[
                {"op":"put","args":{"part":cube("other")}},
                {"op":op,"args":{"name":"absent"}}
            ]}),
        )
        .unwrap_err();
        assert_eq!(err.report.unwrap()["index"], 1);
        assert_eq!(s.revision, 2);
        assert!(s.meshes().is_empty());
    }
    call(&mut s, "redo", json!({}));
    assert_eq!(s.meshes()[0].name, "body");
    call(
        &mut s,
        "load",
        json!({"scene":{"version":1,"name":"replaced","parts":[]}}),
    );
    call(&mut s, "undo", json!({}));
    assert_eq!(s.meshes()[0].name, "body");
}
