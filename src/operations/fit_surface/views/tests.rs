use crate::{inspect::image::Image, operations::run, session::Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "fit_surface_views";

// At Z=0 the two pinhole cameras see 1 mm per pixel, 12 px disparity.
fn photo(x: i32) -> Value {
    let mut image = Image::new(60, 40, [255; 4]);
    for i in [20 - x, 40 - x] {
        for j in [13, 33] {
            image.pixels[j * 60 + i as usize] = [0, 0, 0, 255];
        }
    }
    let mut bytes = vec![];
    image.encode_png(&mut bytes, false).unwrap();
    json!({"eye":[x,0,100],"target":[x,0,0],"up":[0,1,0],
        "focalPx":100,"principalPx":[30.5,22.5],
        "markers":{"imageBase64":STANDARD.encode(bytes),"rows":2,"columns":2}})
}

fn request() -> Value {
    json!({"name":"visor","unit":"mm","views":[photo(-6),photo(6)],"tolerance":0.02,
        "checkpoints":[[0,0,0]],"flip":true})
}

#[test]
fn discover_fit_and_replace_only_the_selected_part() {
    let mut s = Session::default();
    let hits = run(
        &mut s,
        "discover_tools",
        json!({"query":"calibrated stereo","limit":1}),
    )
    .unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let input = &schema["tool"]["inputSchema"];
    assert!(input["properties"].get("grid").is_none());
    let example = run(&mut s, TOOL, input["examples"][0].clone()).unwrap();
    assert_eq!(example["pass"], true, "{example}");
    let res = run(&mut s, TOOL, request()).unwrap();
    assert_eq!(s.revision, 0);
    assert_eq!(res["pass"], true);
    assert_eq!(res["report"]["triangulation"]["points"], 4);
    assert_eq!(res["report"]["packed"]["pass"], true);
    assert_eq!(res["part"]["shape"]["type"], "spline_surface");

    let seed = json!({"scene":{"version":1,"name":"case","unit":"mm","parts":[
        {"name":"visor","color":"#336699","shape":{"type":"box","size":[18,18,1]}},
        {"name":"lamp","shape":{"type":"box","size":[4,5,6],"center":[0,0,-30]}}]}});
    run(&mut s, "load", seed).unwrap();
    let before = s.scene();
    let mut job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":{
        "steps":[{"op":TOOL,"replace":true,"args":request()}],"lockParts":["lamp"]}}]});
    let mut bad = job.clone();
    bad["steps"][0]["args"]["steps"][0]["args"]["checkpoints"] = json!([[0, 0, 2]]);
    assert!(run(&mut s, "transaction", bad).is_err());
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
    job["dryRun"] = json!(true);
    let preview = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(s.scene(), before);
    job["dryRun"] = json!(false);
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["recipes"], preview["recipes"]);
    assert_eq!(
        result["recipes"][0]["steps"][0]["measurements"],
        res["report"]
    );
    assert_eq!(result["changedParts"], json!(["visor"]));
    assert_eq!(s.scene().parts[0].color, before.parts[0].color);
    assert_eq!(s.scene().parts[1], before.parts[1]);
    let glb = STANDARD.encode(crate::glb::packed(&s.meshes()).unwrap());
    let check = run(
        &mut s,
        "measure_surface_error",
        json!({"glbBase64":glb,"name":"visor","unit":"mm",
        "tolerance":0.01,"points":[[-10,9,0],[10,-11,0],[0,-1,0],[-10,-11,0],[10,9,0]]}),
    )
    .unwrap();
    assert_eq!(check["pass"], true);
    assert_eq!(
        run(&mut s, "transaction", job).unwrap_err().code,
        "revision_conflict"
    );
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(before, s.scene());
}

#[test]
fn converge_with_a_third_oblique_camera_and_reject_bad_correspondence() {
    let mut s = Session::default();
    let mut args = request();
    // Forward = (-0.6,0,-0.8), right = (0.8,0,-0.6).
    let pixels = [9., -11.].map(|y| {
        [-10., 10.].map(|x| {
            let depth = 100. - 0.6 * x;
            [80. * x / depth, -100. * y / depth]
        })
    });
    let third = json!({"eye":[60,0,80],"target":[0,0,0],"up":[0,1,0],"focalPx":100,
        "principalPx":[0,0],"pixels":pixels});
    args["views"].as_array_mut().unwrap().push(third);
    let fit = run(&mut s, TOOL, args.clone()).unwrap();
    let report = &fit["report"]["triangulation"];
    assert_eq!(report["views"], 3);
    assert!(report["minAngleDeg"].as_f64().unwrap() > 30.);
    assert!(report["maxReprojectionPx"].as_f64().unwrap() < 1e-9);
    args["views"][2]["pixels"][0][0][1] = json!(5);
    let err = run(&mut s, TOOL, args).unwrap_err();
    assert!(err.message.contains("reprojection"));
}

#[test]
fn reject_weak_or_impossible_surveys_before_fitting() {
    let mut s = Session::default();
    let a = request();
    let left = &a["views"][0];
    for views in [json!([left]), json!([left, left]), json!(vec![left; 9])] {
        let mut input = request();
        input["views"] = views;
        assert!(run(&mut s, TOOL, input).is_err());
    }
    for (key, value) in [
        ("focalPx", json!(0)),
        ("up", json!([0, 0, 1])),
        ("target", json!([-6, 0, 100])),
        ("pixels", json!([])),
        ("eye", json!([0, 0])),
    ] {
        let mut input = request();
        input["views"][0][key] = value;
        assert!(run(&mut s, TOOL, input).is_err());
    }
    let mut shallow = request();
    shallow["minAngleDeg"] = json!(10);
    assert!(run(&mut s, TOOL, shallow)
        .unwrap_err()
        .message
        .contains("angle"));
    let mut behind = request();
    behind["views"][0]["markers"] = a["views"][1]["markers"].clone();
    behind["views"][1]["markers"] = left["markers"].clone();
    assert!(run(&mut s, TOOL, behind)
        .unwrap_err()
        .message
        .contains("in front"));
    let mut extra = request();
    extra["grid"] = json!([]);
    assert!(run(&mut s, TOOL, extra).is_err());
    assert_eq!(s.revision, 0);
}
