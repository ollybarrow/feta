use feta::{operations::run, session::Session};
use serde_json::{json, Value};

const TOOL: &str = "register_landmarks";

// An exact compound rotation with row denominators of nine, followed by a
// translation in mm. Integer fixtures avoid fitting our own solver's output.
fn target([x, y, z]: [i32; 3]) -> [i32; 3] {
    [
        180 + (x + 4 * y + 8 * z) / 9,
        -30 + (4 * x + 7 * y - 4 * z) / 9,
        50 + (-8 * x + 4 * y - z) / 9,
    ]
}

fn fixture() -> Value {
    json!({"version":1,"name":"Clamp","unit":"mm","parts":[
        {"name":"plate","shape":{"type":"box","size":[144,18,90]}},
        {"name":"cap","shape":{"type":"box","size":[18,18,18],"center":[0,18,0]}},
        {"name":"fixed","shape":{"type":"box","size":[5,5,5],"center":[-100,0,0]}}
    ]})
}

fn request() -> Value {
    let pairs = [[-72, 0, -45], [72, 0, -45], [-72, 0, 45], [72, 0, 45]]
        .map(|p| json!({"source":p,"target":target(p)}));
    let plate = [[-72, 9, 45], [72, -9, -45], [72, 9, 45], [-72, -9, -45]].map(target);
    let cap = [[-9, 27, 9], [9, 27, -9], [-9, 9, -9], [9, 9, 9]].map(target);
    json!({"parts":["plate","cap"],"unit":"mm","tolerance":0.001,"pairs":pairs,
        "checkpoints":[{"name":"plate","points":plate},{"name":"cap","points":cap}]})
}

#[test]
fn discover_fit_and_independently_check_exported_parts() {
    let mut s = Session::default();
    let query = json!({"query":"align measured landmarks","details":true,"limit":1});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL, "{hits}");
    assert_eq!(hits["groups"]["modelling"][0]["readOnly"], true);

    run(&mut s, "load", json!({"scene":fixture()})).unwrap();
    let before = s.scene();
    let mut args = request();
    args["ifRevision"] = json!(1);
    let proposal = run(&mut s, TOOL, args.clone()).unwrap();
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
    assert_eq!(proposal["pass"], true, "{}", proposal["report"]);
    assert_eq!(proposal["bakedParts"], json!(["plate", "cap"]));
    let report = &proposal["report"];
    assert_eq!(report["fit"]["pointCount"], 4);
    assert!(report["fit"]["maxErrorMm"].as_f64().unwrap() < 1e-9);
    let rows = [[1., 4., 8.], [4., 7., -4.], [-8., 4., -1.]];
    for (i, row) in rows.into_iter().enumerate() {
        for (j, value) in row.into_iter().enumerate() {
            assert!((report["rotation"][i][j].as_f64().unwrap() - value / 9.).abs() < 1e-12);
        }
    }
    for (i, value) in [180., -30., 50.].into_iter().enumerate() {
        assert!((report["translationMm"][i].as_f64().unwrap() - value).abs() < 1e-9);
    }
    let load = json!({"scene":proposal["scene"],"ifRevision":proposal["revision"]});
    run(&mut s, "load", load).unwrap();
    assert_eq!(s.scene().parts[2], before.parts[2]);
    let stale = run(&mut s, TOOL, args.clone()).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    let glb = run(&mut s, "export", json!({"format":"glb"})).unwrap();
    for (i, group) in args["checkpoints"].as_array().unwrap().iter().enumerate() {
        let verified = &report["surfaces"][i];
        assert_eq!(verified["name"], group["name"]);
        assert_eq!(verified["native"]["pass"], true);
        assert_eq!(verified["packed"]["pass"], true);
        let samples = json!({"glbBase64":glb["dataBase64"],"unit":"mm","tolerance":0.001,
            "name":group["name"],"points":group["points"]});
        let replay = run(&mut Session::default(), "measure_surface_error", samples).unwrap();
        assert_eq!(replay["pass"], true, "{replay}");
    }
    assert_eq!(s.revision, 2);
}

#[test]
fn translation_in_inches_keeps_native_boxes_and_converts_only_once() {
    let mut s = Session::default();
    let args = json!({"scene":fixture(),"unit":"in","tolerance":0.0001,"pairs":[
        {"source":[0,0,0],"target":[1,-2,3]},
        {"source":[1,0,0],"target":[2,-2,3]},
        {"source":[0,1,0],"target":[1,-1,3]}]});
    let proposed = run(&mut s, TOOL, args).unwrap();
    assert_eq!(s.revision, 0);
    assert_eq!(proposed["bakedParts"], json!([]));
    let cap = &proposed["scene"]["parts"][1]["shape"];
    assert_eq!(cap["type"], "box");
    for (i, metres) in [0.0254, -0.0328, 0.0762].into_iter().enumerate() {
        assert!((cap["center"][i].as_f64().unwrap() - metres).abs() < 1e-12);
        assert!((cap["size"][i].as_f64().unwrap() - 0.018).abs() < 1e-12);
    }
}

#[test]
fn a_bad_pair_or_withheld_surface_point_blocks_the_scene() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":fixture()})).unwrap();
    let before = s.scene();
    let mut args = request();
    args["pairs"][0]["target"][0] = json!(300);
    let bad = run(&mut s, TOOL, args).unwrap();
    assert_eq!(bad["pass"], false);
    assert_eq!(bad["report"]["fit"]["pass"], false);
    assert!(bad["report"]["fit"]["outsideTolerance"].as_u64().unwrap() > 0);
    assert!(bad.get("scene").is_none());

    let mut args = request();
    args["checkpoints"][1]["points"][0] = json!([500, 500, 500]);
    let held = run(&mut s, TOOL, args).unwrap();
    assert_eq!(held["pass"], false);
    assert_eq!(held["report"]["fit"]["pass"], true);
    assert_eq!(
        held["report"]["surfaces"][1]["packed"]["outsideTolerance"],
        1
    );
    assert!(held.get("scene").is_none());
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn rejects_ambiguous_data_and_checkpoint_selection_errors() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":fixture()})).unwrap();
    let valid = request();
    let line = [0, 1, 2].map(|x| json!({"source":[x,0,0],"target":[0,x,0]}));
    let oversized: Vec<_> = valid["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .cycle()
        .take(513)
        .collect();
    for (field, value) in [
        ("pairs", json!(line)),
        ("pairs", json!([valid["pairs"][0], valid["pairs"][1]])),
        ("pairs", json!(oversized)),
        ("tolerance", json!(0)),
        ("parts", json!([])),
        ("parts", json!(["plate", "plate"])),
        ("checkpoints", json!([{"name":"fixed","points":[[0,0,0]]}])),
        (
            "checkpoints",
            json!([valid["checkpoints"][0], valid["checkpoints"][0]]),
        ),
        ("checkpoints", json!([{"name":"plate","points":[]}])),
    ] {
        let mut args = valid.clone();
        args[field] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{field}");
    }
    assert_eq!(s.revision, 1);
}
