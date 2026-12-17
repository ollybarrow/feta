use feta::{model, operations::run, session::Session};
use serde_json::{json, Value};

fn panel() -> Session {
    let mut s = Session::default();
    s.load(serde_json::from_str(include_str!("../examples/vision/panel.json")).unwrap())
        .unwrap();
    s
}

#[test]
fn resolve_reference_names_before_applying_spatial_filters() {
    let mut s = panel();
    let start = s.scene();
    let query = |q| json!({"query":q, "ifRevision":1});
    let many = run(&mut s, "select_parts", query("buttons below the screen")).unwrap();
    assert_eq!(many["reference"]["count"], 2);
    assert_eq!(many["matches"], json!([]));
    assert_eq!(many["ambiguous"], true);
    let missing = run(&mut s, "select_parts", query("buttons behind xyz")).unwrap();
    assert_eq!(missing["reference"]["count"], 0);
    assert_eq!(missing["total"], 0);

    for (q, part) in [
        ("slider in front of the LED", "cover"),
        ("find the ellipsoid behind the cover", "status"),
        ("reset button to the right of key.mode", "key.reset"),
        ("mode button left of key.reset", "key.mode"),
        ("rail above the slider", "rail.top"),
        ("rail below the slider", "rail.bottom"),
    ] {
        let selected = run(&mut s, "select_parts", query(q)).unwrap();
        assert_eq!(selected["total"], 1, "{q}: {selected}");
        assert_eq!(selected["matches"][0]["name"], part);
        assert_eq!(selected["ambiguous"], false);
    }
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), start);
}

#[test]
fn pagination_preserves_ambiguity_and_invalid_arguments_are_rejected() {
    let mut s = panel();
    let mut args = json!({"query":"buttons below display.glass","limit":1});
    for (index, name) in ["key.mode", "key.pause", "key.reset"]
        .into_iter()
        .enumerate()
    {
        let page = run(&mut s, "select_parts", args.clone()).unwrap();
        assert_eq!(page["matches"][0]["name"], name);
        assert_eq!(page["matches"].as_array().unwrap().len(), 1);
        assert_eq!(page["ambiguous"], true);
        assert_eq!(page["truncated"], index < 2);
        args["offset"] = page["nextOffset"].clone();
    }
    for bad in [
        json!({"query":"  "}),
        json!({"query":"x".repeat(257)}),
        json!({"query":"key","limit":33}),
        json!({"query":"key","limit":0}),
        json!({"query":"key","offset":513}),
        json!({"query":"key","ifRevision":0}),
    ] {
        assert!(run(&mut s, "select_parts", bad).is_err());
    }
    let unknown = run(&mut s, "select_parts", json!({"query":"nonsense display"})).unwrap();
    assert_eq!(unknown["total"], 0);
}

fn collar(name: &str, z: i32) -> Value {
    json!({"name":name,"unit":"mm","shape":{"type":"lathe","origin":[0,0,z],"axis":[0,0,1],
        "closed":true,"profile":[[0,6],[3,6],[3,2],[0,2]]}})
}

#[test]
fn mounting_holes_behind_the_display_use_bores_and_report_units() {
    let mut s = panel();
    let args = json!({"query":"mounting holes behind the display","scene":{
        "version":1,"name":"test","parts":[collar("rear", -8), collar("front",5),
        {"name":"display","shape":{"type":"box","size":[0.04,0.02,0.002]}}]
    }});
    let report = run(&mut s, "select_parts", args).unwrap();
    assert_eq!(report["total"], 1);
    let candidate = &report["matches"][0];
    assert_eq!(candidate["name"], "rear");
    assert!(candidate["reason"].as_str().unwrap().contains("unverified"));
    let feature = &candidate["features"][0];
    assert_eq!(feature["diameterM"], 0.004);
    assert!((feature["centerM"][2].as_f64().unwrap() + 0.0065).abs() < 1e-9);
    assert_eq!(s.revision, 1);
    assert_eq!(s.summary()["parts"], 21);
}

#[test]
fn mesh_walls_recover_inner_diameter_without_counting_outer_rim() {
    let mut s = Session::default();
    let native = serde_json::from_value(collar("ring", 0)).unwrap();
    let mesh = model::generate(&native).unwrap();
    let part = json!({"name":"machined","shape":{"type":"mesh","positions":mesh.positions,
        "indices":mesh.indices,"normals":mesh.normals}});
    s.put(serde_json::from_value(part).unwrap()).unwrap();
    let report = run(&mut s, "select_parts", json!({"query":"bores"})).unwrap();
    let part = &report["matches"][0];
    assert_eq!(part["featureCount"], 1);
    assert!((part["features"][0]["diameterM"].as_f64().unwrap() - 0.004).abs() < 1e-7);
}
