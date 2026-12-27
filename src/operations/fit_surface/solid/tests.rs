use crate::{inspect::image::Image, operations::run, session::Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "fit_solid_sections";

// Rotate the local section planes and the station direction off all world axes.
fn world(x: f64, y: f64, z: f64) -> [f64; 3] {
    [
        0.8 * x - 0.36 * y + 0.48 * z,
        0.6 * x + 0.48 * y - 0.64 * z,
        0.8 * y + 0.6 * z,
    ]
}

// Sample two different parabolas with 8 pixels/mm in height. The solid
// spans 16 mm in X. Its thickness also changes between the measured cuts.
fn drawing(y: usize, n: usize) -> Value {
    let mut image = Image::new(n + 2, 192, [255; 4]);
    for i in 0..n {
        let x = 16 * i / (n - 1);
        let bow = x * (16 - x);
        let top = 64 - 2 * x - y - bow / 4;
        let bottom = 112 - x + 2 * y + bow / 2;
        for row in top..bottom {
            image.pixels[row * (n + 2) + i + 1] = [0, 0, 0, 255];
        }
    }
    let mut bytes = vec![];
    image.encode_png(&mut bytes, false).unwrap();
    let dx = 16. / (n - 1) as f64;
    json!({"imageBase64":STANDARD.encode(bytes),"origin":world(-1.5*dx,y as f64,12.),
        "right":world(dx,0.,0.),"down":world(0.,0.,-0.125)})
}

fn request() -> Value {
    json!({"name":"vane","unit":"mm","minWallMm":0.8,"tolerance":0.1,
        "sections":[drawing(0,5),drawing(4,9),drawing(16,3)],"v":[0,4,16]})
}

fn witnesses() -> Value {
    // Between stations, test both skins, the end caps and both side walls.
    json!([
        world(6., 8., 8.375),
        world(6., 8., -7.),
        world(11., 10., 9.71875),
        world(11., 10., -6.5625),
        world(8., 0., 0.),
        world(8., 16., 0.),
        world(0., 8., 0.),
        world(16., 8., 0.)
    ])
}

#[test]
fn discover_and_execute_the_solid_example() {
    let mut s = Session::default();
    let query = json!({"query":"fit solid sections","limit":1});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let input = &schema["tool"]["inputSchema"];
    let fields = &input["properties"];
    for key in ["minWallMm", "sections", "checkpoints"] {
        assert!(fields.get(key).is_some());
    }
    for key in ["u", "grid", "trace", "flip"] {
        assert!(fields.get(key).is_none());
    }
    let result = run(&mut s, TOOL, input["examples"][0].clone()).unwrap();
    assert_eq!(result["pass"], true, "{result}");
    assert_eq!(s.revision, 0);
}

#[test]
fn both_faces_survive_uneven_oblique_cuts_in_either_order() {
    for reverse in [false, true] {
        let mut args = request();
        if reverse {
            args["sections"].as_array_mut().unwrap().reverse();
            args["v"] = json!([0, 12, 16]);
        }
        args["checkpoints"] = witnesses();
        let result = run(&mut Session::default(), TOOL, args).unwrap();
        assert_eq!(result["pass"], true, "{result}");
        let report = &result["report"];
        let columns = if reverse { [3, 9, 5] } else { [5, 9, 3] };
        assert_eq!(report["sectionTrace"]["columnsPerSection"], json!(columns));
        assert_eq!(report["sectionTrace"]["observations"], 34);
        for key in ["native", "packed"] {
            assert_eq!(report[key]["pass"], true);
            assert_eq!(report[key]["watertight"], true);
            assert!(report[key]["minWallMm"].as_f64().unwrap() >= 0.8);
        }
        let shape = &result["part"]["shape"];
        assert_eq!(shape["type"], "section_loft");
        let sections: Vec<Vec<[f64; 3]>> =
            serde_json::from_value(shape["sections"].clone()).unwrap();
        let corner = world(0., 0., 4.).map(|v| v / 1000.);
        assert!(sections
            .iter()
            .flatten()
            .any(|p| p.iter().zip(corner).all(|(a, b)| (a - b).abs() < 1e-9)));
    }
}

#[test]
fn incompatible_planes_or_drawing_directions_are_rejected() {
    for (key, value) in [
        ("origin", world(0., 23., 12.)),
        ("origin", world(0., 0., 12.)),
        ("right", world(-2., 0., 0.)),
        ("down", world(0., 0., 0.125)),
        ("down", world(0., 1., -0.125)),
    ] {
        let mut args = request();
        args["sections"][1][key] = json!(value);
        assert!(
            run(&mut Session::default(), TOOL, args).is_err(),
            "{key}: {value:?}"
        );
    }
}

#[test]
fn solid_requires_both_edges_and_a_physical_wall_limit() {
    let mut s = Session::default();
    let mut missing = request();
    missing.as_object_mut().unwrap().remove("minWallMm");
    assert!(run(&mut s, TOOL, missing).is_err());
    let mut unknown = request();
    unknown["sections"][0]["offset"] = json!([0, 0, 1]);
    assert!(run(&mut s, TOOL, unknown).is_err());
    for (key, value) in [
        ("trace", json!("upper")),
        ("flip", json!(true)),
        ("v", json!([0, 4, 4])),
    ] {
        let mut args = request();
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err());
    }
}

#[test]
fn missed_checkpoints_and_impossible_walls_cannot_return_a_solid() {
    let mut s = Session::default();
    let mut args = request();
    args["checkpoints"] = json!([world(6., 8., -10.)]);
    let bad = run(&mut s, TOOL, args).unwrap();
    assert_eq!(bad["pass"], false);
    assert!(bad["part"].is_null());
    let mut rim = request();
    rim["minWallMm"] = json!(8);
    let result = run(&mut s, TOOL, rim).unwrap();
    assert_eq!(result["pass"], false);
    assert!((result["report"]["minSectionDepthMm"].as_f64().unwrap() - 6.).abs() < 1e-8);
    for (key, value) in [("minWallMm", 0), ("minWallMm", 100), ("maxColumns", 2)] {
        let mut args = request();
        args[key] = json!(value);
        if let Ok(result) = run(&mut s, TOOL, args) {
            assert_eq!(result["pass"], false);
            assert!(result["part"].is_null());
        }
    }
}

#[test]
fn guarded_replacement_reopens_with_both_profiles_and_keeps_the_lamp() {
    let mut s = Session::default();
    let scene = json!({"version":1,"name":"Duct","unit":"mm","parts":[
        {"name":"vane","color":"#228866","shape":{"type":"box","size":[8,8,1]}},
        {"name":"lamp","shape":{"type":"box","size":[1,1,2],"center":[0,0,-30]}}]});
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let before = s.scene();
    let mut tx = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":{
        "lockParts":["lamp"],"steps":[{"op":TOOL,"replace":true,"args":request()}]}}]});
    let mut bad = tx.clone();
    bad["steps"][0]["args"]["steps"][0]["args"]["checkpoints"] = json!([[50, 50, 50]]);
    assert!(run(&mut s, "transaction", bad).is_err());
    tx["dryRun"] = json!(true);
    let preview = run(&mut s, "transaction", tx.clone()).unwrap();
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
    tx["dryRun"] = json!(false);
    let result = run(&mut s, "transaction", tx.clone()).unwrap();
    assert_eq!(result["recipes"], preview["recipes"]);
    assert_eq!(result["changedParts"], json!(["vane"]));
    assert_eq!(s.scene().parts[0].color, before.parts[0].color);
    assert_eq!(s.scene().parts[1], before.parts[1]);
    let glb = STANDARD.encode(crate::glb::packed(&s.meshes()).unwrap());
    let probe =
        json!({"glbBase64":glb,"name":"vane","unit":"mm","tolerance":0.1,"points":witnesses()});
    let check = run(&mut s, "measure_surface_error", probe).unwrap();
    assert_eq!(check["pass"], true, "{check}");
    assert_eq!(s.revision, 2);
    let stale = run(&mut s, "transaction", tx).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
}
