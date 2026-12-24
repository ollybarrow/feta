use super::{edit, part, run, vector, Session};
use serde_json::{json, Value};

const TOOL: &str = "scene_transfer_holes";

fn jig() -> Value {
    json!({"version":1,"unit":"mm","name":"Offset jig","parts":[
        {"name":"Panel","color":"#5577CC","shape":{"type":"profile_extrusion",
            "plane":"xz","origin":[8,4,-11],"distance":-4,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[84,56],"radius":4},
            "holes":[{"type":"rectangle","size":[16,12]}]}},
        {"name":"Jig","shape":{"type":"profile_extrusion",
            "plane":"xz","origin":[4,4,-4],"distance":6,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[72,36]},
            "holes":[{"type":"circle","center":[-18,2],"radius":2},
                     {"type":"rectangle","size":[10,10]},
                     {"type":"circle","center":[21,-6],"radius":3}]}}
    ]})
}

fn close(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap() - expected).abs() < 1e-8,
        "{value} vs {expected}"
    );
}

#[test]
fn negative_depth_uses_world_axes_and_preserves_the_window() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":jig()})).unwrap();
    let original = s.scene();
    let args = json!({"parts":["Panel"],"fromParts":["Jig"],"radialClearanceMm":0.2});
    let proposed = run(&mut s, TOOL, args.clone()).unwrap();
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
    assert_eq!(proposed["bakedParts"], json!([]));
    let report = &proposed["holeTransfer"];
    assert_eq!(report["part"], "Panel");
    assert!((0.0..=0.05).contains(&report["maxErrorMm"].as_f64().unwrap()));
    let holes = report["holes"].as_array().unwrap();
    assert_eq!(holes.len(), 2);
    for (index, x, z, d) in [(0, -14., -2., 4.), (1, 25., -10., 6.)] {
        let h = &holes[index];
        assert_eq!(h["source"], "Jig");
        vector(&h["centerM"], [x / 1000., 0.002, z / 1000.]);
        close(&h["sourceDiameterMm"], d);
        close(&h["diameterMm"], d + 0.4);
        for key in ["nativeOpenRadiusMm", "packedOpenRadiusMm"] {
            let radius = h[key].as_f64().unwrap();
            assert!((radius - (d / 2. + 0.2)).abs() < 0.05);
        }
    }

    let mut restored = proposed["scene"].clone();
    let cuts = restored["parts"][0]["shape"]["holes"]
        .as_array_mut()
        .unwrap();
    assert_eq!(cuts.len(), 3);
    cuts.retain(|c| c["type"] != "circle");
    assert_eq!(restored, json!(original));

    let mut recipe = json!({"steps":[{"op":TOOL,"args":args}],"lockParts":["Panel"]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    recipe["lockParts"] = json!(["Jig"]);
    let job = json!({"steps":[{"op":"model_recipe","args":recipe}],"ifRevision":1});
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["changedParts"], json!(["Panel"]));
    assert_eq!(&result["recipes"][0]["steps"][0]["holeTransfer"], report);
    assert!(run(&mut s, "transaction", job).is_err());
    assert_eq!(s.revision, 2);
    assert_eq!(json!(s.scene()), proposed["scene"]);
    let replay = run(&mut s, "measure_surface_error", report["check"].clone()).unwrap();
    assert_eq!(replay["pass"], true);
    // Independent points on the two new walls and the original window.
    let samples = json!({"name":"Panel","unit":"mm","tolerance":0.05,
        "points":[[-16.2,0.3,-2],[-14,3.6,0.2],[28.2,1,-10],[25,3,-13.2],[8,2,-5]]});
    let check = run(&mut s, "measure_surface_error", samples).unwrap();
    assert_eq!(check["packed"]["pass"], true);
}

fn sleeves() -> Value {
    json!({"version":1,"unit":"mm","name":"Mount","parts":[
        {"name":"Bracket","shape":{"type":"box","center":[10,4,3],"size":[4,36,42]}},
        {"name":"A","shape":{"type":"lathe","closed":true,"origin":[8,8,9],
            "axis":[-1,0,0],"segments":48,"profile":[[0,2],[0,4],[6,4],[6,2]]}},
        {"name":"B","shape":{"type":"lathe","closed":true,"origin":[12,-5,-4],
            "axis":[1,0,0],"segments":48,"profile":[[0,3],[0,5],[6,5],[6,3]]}}
    ]})
}

#[test]
fn same_request_follows_moved_sleeves_on_opposite_faces() {
    let mut scene = sleeves();
    for y in [8, 13] {
        scene["parts"][1]["shape"]["origin"][1] = json!(y);
        let args = json!({"scene":scene,"parts":["Bracket"],"fromParts":["A","B"]});
        let result = edit(TOOL, args);
        let shape = &part(&result, "Bracket")["shape"];
        assert_eq!(shape["type"], "profile_extrusion");
        assert_eq!(shape["plane"], "yz");
        let holes = result["holeTransfer"]["holes"].as_array().unwrap();
        assert_eq!(holes.len(), 2);
        vector(&holes[0]["centerM"], [0.010, f64::from(y) / 1000., 0.009]);
        vector(&holes[1]["centerM"], [0.010, -0.005, -0.004]);
        close(&holes[0]["diameterMm"], 4.);
        close(&holes[1]["diameterMm"], 6.);
    }
}

#[test]
fn reject_invalid_sources_skew_and_overlapping_cuts() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":sleeves()})).unwrap();
    let original = s.scene();
    let args = json!({"parts":["Bracket"],"fromParts":["A","B"]});
    for (key, value) in [
        ("parts", json!(["A", "Bracket"])),
        ("fromParts", json!([])),
        ("fromParts", json!(["Bracket"])),
        ("fromParts", json!(["A", "A"])),
        ("fromParts", json!(["A", "Unknown"])),
        ("radialClearanceMm", json!(-0.1)),
        ("radialClearanceMm", json!(100)),
    ] {
        let mut invalid = args.clone();
        invalid[key] = value;
        assert!(run(&mut s, TOOL, invalid).is_err());
    }
    for (key, value) in [
        ("axis", json!([1, 0, 1])),
        ("axis", json!([0, 0, 1])),
        ("origin", json!([12, 9, 9])),
    ] {
        let mut scene = sleeves();
        scene["parts"][2]["shape"][key] = value;
        let mut invalid = args.clone();
        invalid["scene"] = scene;
        assert!(run(&mut s, TOOL, invalid).is_err());
    }
    let mut no_bores = jig();
    no_bores["parts"][1]["shape"]["holes"] = json!([{"type":"rectangle","size":[10,10]}]);
    let blank = json!({"scene":no_bores,"parts":["Panel"],"fromParts":["Jig"]});
    assert!(run(&mut s, TOOL, blank).is_err());
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
}

#[test]
fn discovery_and_transfer_budget_count_bores_not_owners() {
    let mut s = Session::default();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let fields = &schema["tool"]["inputSchema"]["properties"];
    for key in ["parts", "fromParts", "radialClearanceMm"] {
        assert!(fields.get(key).is_some(), "{key}");
    }
    let mut plate = jig();
    let holes: Vec<_> = (0..33)
        .map(|i| json!({"type":"circle","center":[-29+5*(i%11),5+5*(i/11)],"radius":1}))
        .collect();
    plate["parts"][1]["shape"]["holes"] = json!(holes);
    run(&mut s, "load", json!({"scene":plate})).unwrap();
    let args = json!({"parts":["Panel"],"fromParts":["Jig"]});
    assert!(run(&mut s, TOOL, args.clone()).is_err());
    assert_eq!(s.revision, 1);
    plate["parts"][1]["shape"]["holes"]
        .as_array_mut()
        .unwrap()
        .pop();
    run(&mut s, "load", json!({"scene":plate})).unwrap();
    let result = run(&mut s, TOOL, args).unwrap();
    assert_eq!(
        result["holeTransfer"]["holes"].as_array().unwrap().len(),
        32
    );
}

#[test]
fn coarse_tessellation_cannot_claim_a_nominal_radius() {
    let mut scene = jig();
    // The panel's 12-sided cuts lose more than 0.05 mm of open radius.
    scene["parts"][0]["shape"]["tolerance"] = json!(0.2);
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let args = json!({"parts":["Panel"],"fromParts":["Jig"]});
    let error = run(&mut s, TOOL, args).unwrap_err();
    assert!(format!("{error:?}").contains("0.05 mm"), "{error:?}");
    assert_eq!(s.revision, 1);
}
