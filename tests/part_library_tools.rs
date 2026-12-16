//! Component search, provenance, physical geometry and caller-supplied records.
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn call(op: &str, args: Value) -> Value {
    let mut s = Session::default();
    let out = run(&mut s, op, args).unwrap_or_else(|e| panic!("{op}: {e:?}"));
    assert_eq!(s.revision, 0);
    assert_eq!(out["revision"], 0);
    out
}

#[test]
fn footprint_index_is_searchable_and_paginated() {
    let summary = call("search_parts", json!({"limit":2}));
    assert_eq!(summary["total"], 9378);
    assert_eq!(
        summary["counts"],
        json!({"connector":1428,"electronics":7919,"bearing":27,"motor":4})
    );
    assert_eq!(summary["nextOffset"], 2);
    let page = call("search_parts", json!({"limit":2,"offset":2}));
    assert_ne!(summary["parts"], page["parts"]);
    let board = call(
        "search_parts",
        json!({"query":"RP2040","kind":"electronics","brand":"Raspberry Pi","maxWidthMm":8.26,"maxDepthMm":8.26,"padCount":57}),
    );
    assert_eq!(board["total"], 1);
    assert!(board.get("nextOffset").is_none());
    let ic = &board["parts"][0];
    assert_eq!(ic["id"], "kicad:RP2040");
    assert_eq!(
        ic["sourceUrl"],
        "https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf"
    );
    assert!(ic["footprintUrl"].as_str().unwrap().contains("QFN-56-1EP_"));
    assert!(ic["symbolUrl"]
        .as_str()
        .unwrap()
        .ends_with("MCU_RaspberryPi.kicad_sym"));
    assert!(ic.get("heightMm").is_none());
    let filtered = call("search_parts", json!({"query":"rp2040","maxHeightMm":10}));
    assert_eq!(filtered["total"], 0);
}

#[test]
fn board_centres_preserve_the_original_origin_and_height_is_explicit() {
    let args = json!({"id":"kicad:B2B-PH-K"});
    let outline = call("model_part", args.clone());
    assert_eq!(outline["solid"], false);
    assert_eq!(outline["pads"], json!([["1", 0., 0.], ["2", 2., 0.]]));
    assert_eq!(
        outline["part"]["dimensionsMm"],
        json!({"width":6.9,"depth":5.5})
    );
    let center = &outline["design"]["features"][0]["profile"]["center_mm"];
    assert_eq!(center[0], 1.);
    assert!((center[1].as_f64().unwrap() - 0.55).abs() < 1e-12);
    let solid = call("model_part", json!({"id":args["id"],"heightMm":6.4}));
    assert_eq!(solid["solid"], true);
    assert_eq!(solid["design"]["parameters"]["height"], 6.4);
    assert_eq!(solid["design"]["features"][1]["op"], "extrude");
}

#[test]
fn editable_mechanical_parts_keep_sourced_dimensions_and_guard_bad_edits() {
    let selection = call(
        "search_parts",
        json!({"kind":"bearing","boreMm":8,"maxWidthMm":22}),
    );
    assert_eq!(selection["parts"][0]["id"], "timken:608");
    let bearing = call("model_part", json!({"id":"timken:608"}));
    assert_eq!(
        bearing["design"]["parameters"],
        json!({"bore":8,"outside":22,"width":7})
    );
    let invalid = json!({"design":bearing["design"],"overrides":{"bore":23}});
    assert_eq!(
        run(&mut Session::default(), "cad_history", invalid)
            .unwrap_err()
            .code,
        "dimension_constraint"
    );
    let motors = call(
        "search_parts",
        json!({"kind":"motor","query":"NEMA17","maxHeightMm":65,"shaftMm":5}),
    );
    assert_eq!(motors["parts"][0]["id"], "pololu:2267");
    assert_eq!(motors["total"], 1);
    let motor = call("model_part", json!({"id":"pololu:1200"}));
    assert_eq!(motor["mountCentersXZMm"][0], json!([-15.5, -15.5]));
    assert_eq!(motor["part"]["heightMm"], 72.);
}

#[test]
fn imported_specs_are_portable_without_registry_or_scene_writes() {
    let specs = json!([{"kind":"bearing","brand":"Timken","partNumber":"608","dimensionsMm":{"bore":8,"outside":22,"width":7},"sourceUrl":"https://www.timken.com/resources/deep-groove-ball-bearing-catalog/"}]);
    let imported = call("import_part_specs", json!({"specs":specs}));
    assert_eq!(imported["specs"], specs);
    assert_eq!(imported["stored"], false);
    let key = &imported["parts"][0]["id"];
    let result = call("search_parts", json!({"query":key,"specs":specs}));
    assert_eq!(result["total"], 1);
    let generated = call("model_part", json!({"id":key,"specs":imported["specs"]}));
    assert_eq!(generated["part"]["dimensionsMm"], specs[0]["dimensionsMm"]);
    assert_eq!(generated["part"]["source"], "user");
    assert_eq!(call("search_parts", json!({"query":key}))["total"], 0);
}

#[test]
fn rejects_incomplete_specs_inconsistent_dimensions_and_unsupported_lookups() {
    let spec = json!({"kind":"connector","brand":"Example","partNumber":"J1","sourceUrl":"https://example.org/j1","dimensionsMm":{"width":10,"height":5,"depth":4}});
    let mut invalid = spec.clone();
    invalid["dimensionsMm"]["depth"] = json!(-1);
    let mut url = spec.clone();
    url["sourceUrl"] = json!("file:///local");
    for (op, args) in [
        ("import_part_specs", json!({"specs":[spec,spec]})),
        ("import_part_specs", json!({"specs":[spec,invalid]})),
        ("import_part_specs", json!({"specs":[url]})),
        ("import_part_specs", json!({"specs":[{"kind":"motor"}]})),
        ("model_part", json!({"id":"timken:608","heightMm":6})),
        ("model_part", json!({"id":"nonexistent"})),
        ("search_parts", json!({"offset":-1})),
        ("search_parts", json!({"limit":51})),
        ("search_parts", json!({"padCount":0})),
        ("search_parts", json!({"kind":"unknown"})),
    ] {
        assert!(run(&mut Session::default(), op, args).is_err(), "{op}");
    }
}
