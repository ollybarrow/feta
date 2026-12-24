use super::{center, edit, part, run, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "scene_distribute";

fn shelf() -> Value {
    json!({"version":1,"name":"Shelves","unit":"mm","parts":[
        {"name":"lower","shape":{"type":"box","size":[70,20,25],"center":[0,26,0]}},
        {"name":"top","shape":{"type":"box","size":[70,12,25],"center":[0,102,0]}},
        {"name":"side","shape":{"type":"box","size":[2,108,25],"center":[36,54,0]}},
        {"name":"base","shape":{"type":"box","size":[70,10,25],"center":[0,5,0]}},
        {"name":"upper","shape":{"type":"box","size":[70,6,25],"center":[0,79,0]}}
    ]})
}

fn selection() -> Value {
    json!({"axis":"y","parts":["upper","base","top","lower"],"spacing":"surface"})
}

fn near_mm(actual: &Value, expected: &[f64]) {
    let values: Vec<f64> = serde_json::from_value(actual.clone()).unwrap();
    assert_eq!(values.len(), expected.len());
    for (a, b) in values.iter().zip(expected) {
        assert!((a - b).abs() <= 0.002, "{values:?} vs {expected:?}");
    }
}

#[test]
fn discover_and_distribute_unequal_shelves_in_one_guarded_recipe() {
    let mut s = Session::default();
    let query = json!({"query":"equal surface gaps","limit":1});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    assert!(
        schema["tool"]["inputSchema"]["properties"]["spacing"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("surface"))
    );

    run(&mut s, "load", json!({"scene":shelf()})).unwrap();
    let before = json!({"scene":s.scene()});
    let proposal = run(&mut s, TOOL, selection()).unwrap();
    let report = &proposal["distribution"];
    assert_eq!(report["parts"], json!(["base", "lower", "upper", "top"]));
    assert_eq!(report["axis"], "y");
    near_mm(&report["beforeMm"], &[6., 40., 14.]);
    near_mm(&report["afterMm"], &[20., 20., 20.]);
    near_mm(&report["offsetsMm"], &[0., 14., -6., 0.]);
    assert!((0.0..=0.002).contains(&report["spreadMm"].as_f64().unwrap()));
    assert_eq!(proposal["bakedParts"], json!([]));
    for name in ["base", "side", "top"] {
        assert_eq!(part(&proposal, name), part(&before, name));
    }
    for (name, y) in [("lower", 0.040), ("upper", 0.073)] {
        center(&proposal, name, [0., y, 0.]);
        let mut restored = part(&proposal, name).clone();
        restored["shape"]["center"][1] = part(&before, name)["shape"]["center"][1].clone();
        assert_eq!(&restored, part(&before, name));
    }

    let mut recipe = json!({"lockParts":["base","top","side","upper"],
        "steps":[{"op":TOOL,"args":selection()}]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    assert_eq!(s.revision, 1);
    assert_eq!(json!(s.scene()), before["scene"]);
    recipe["lockParts"] = json!(["base", "top", "side"]);
    let job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":recipe}]});
    let result = run(&mut s, "transaction", job).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(&result["recipes"][0]["steps"][0]["distribution"], report);
    assert_eq!(s.revision, 2);
    assert_eq!(json!(s.scene()), proposal["scene"]);
    let glb = STANDARD.encode(feta::glb::packed(&s.meshes()).unwrap());
    for (a, b) in [("base", "lower"), ("lower", "upper"), ("upper", "top")] {
        let args = json!({"glbBase64":glb,"a":a,"b":b});
        let measured = run(&mut Session::default(), "measure_between", args).unwrap();
        assert!((measured["distance"].as_f64().unwrap() * 1000. - 20.).abs() <= 0.002);
    }
}

fn stagger(x: i32) -> Value {
    json!({"axis":"z","spacing":"surface","parts":["a","b","c"],
    "scene":{"version":1,"unit":"mm","name":"Staggered","parts":[
        {"name":"a","shape":{"type":"box","size":[10,10,10]}},
        {"name":"b","shape":{"type":"box","size":[10,10,10],"center":[x,0,70]}},
        {"name":"c","shape":{"type":"box","size":[10,10,10],"center":[x,0,100]}}
    ]}})
}

#[test]
fn staggered_row_uses_the_closest_diagonal_and_preserves_other_axes() {
    // The first opening has a 40 mm lateral component. The two axial
    // openings total 80 mm. A 30-40-50 triangle gives 50 mm on both sides.
    let mut args = stagger(50);
    let solved = edit(TOOL, args.clone());
    center(&solved, "b", [0.05, 0., 0.04]);
    near_mm(&solved["distribution"]["afterMm"], &[50., 50.]);
    args.as_object_mut().unwrap().remove("spacing");
    let centers = edit(TOOL, args.clone());
    center(&centers, "b", [0.05, 0., 0.05]);
    args["spacing"] = json!("center");
    assert_eq!(edit(TOOL, args)["scene"], centers["scene"]);
}

fn bars(n: usize) -> Value {
    let mut parts = vec![];
    let mut names = vec![];
    for i in 0..n {
        let name = format!("bar{i}");
        let x = if i + 1 == n { 220 } else { 13 * i };
        names.push(name.clone());
        parts.push(json!({"name":name,
            "shape":{"type":"box","size":[10,10,10],"center":[x,0,0]}}));
    }
    json!({"axis":"x","spacing":"surface","parts":names,
        "scene":{"version":1,"unit":"mm","name":"Bars","parts":parts}})
}

#[test]
fn maximum_supported_row_preserves_every_bar_and_moves_only_inner_centers() {
    let solved = edit(TOOL, bars(12));
    near_mm(&solved["distribution"]["afterMm"], &[10.; 11]);
    for i in 0..12 {
        center(&solved, &format!("bar{i}"), [0.02 * f64::from(i), 0., 0.]);
    }
}

#[test]
fn reject_unreachable_or_ambiguous_rows_without_changing_the_session() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":shelf()})).unwrap();
    let before = s.scene();
    let mut overlap = stagger(50);
    overlap["scene"]["parts"][1]["shape"]["center"][2] = json!(8);
    let mut unnamed = bars(3);
    unnamed.as_object_mut().unwrap().remove("parts");
    for args in [
        stagger(150), // Minimum lateral gap already exceeds all available axial space.
        overlap,
        bars(13),
        unnamed,
        json!({"axis":"y","parts":["base","top"],"spacing":"surface"}),
        json!({"axis":"y","parts":["base","base","top"],"spacing":"surface"}),
        json!({"axis":"y","parts":["base","lower","top"],"spacing":"invalid"}),
    ] {
        assert!(run(&mut s, TOOL, args.clone()).is_err(), "{args}");
        assert_eq!(s.scene(), before);
        assert_eq!(s.revision, 1);
    }
}
