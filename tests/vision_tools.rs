use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn png(w: usize, h: usize, on: impl Fn(usize, usize) -> bool) -> String {
    let mut bytes = Vec::new();
    let samples: Vec<_> = (0..w * h)
        .map(|i| if on(i % w, i / w) { 0 } else { 255 })
        .collect();
    {
        let mut encoder = png::Encoder::new(&mut bytes, w as u32, h as u32);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let mut out = encoder.write_header().unwrap();
        out.write_image_data(&samples).unwrap();
    }
    STANDARD.encode(bytes)
}
fn plate() -> Value {
    json!({"version":1,"name":"Plate","parts":[{"name":"plate","shape":{"type":"box","size":[0.04,0.02,0.01]}}]})
}
fn call(op: &str, args: Value) -> Value {
    run(&mut Session::default(), op, args).unwrap_or_else(|err| panic!("{op} failed: {err:?}"))
}

fn example(op: &str) -> Value {
    call("discover_tools", json!({"name":op}))["tool"]["inputSchema"]["examples"][0].take()
}

#[test]
fn calibration_holes_and_parameter_edits_survive_replay() {
    for op in ["reverse_image", "reverse_orthographic"] {
        let traced = call(op, example(op));
        assert_eq!(traced["revision"], 0);
        assert_eq!(traced["sizeMm"], json!([32., 20., 8.]));
        let front = &traced["projections"]["front"];
        assert_eq!(front["mmPerPixel"], 2.);
        assert_eq!(front["cutouts"], 1);
        assert_eq!(front["areaMm2"], 576.);
        let replay = call(
            "cad_history",
            json!({"design":traced["design"],"overrides":{"width_mm":64,"depth_mm":10}}),
        );
        assert_eq!(replay["features"][1]["resolved"]["distance_mm"], 10.);
        assert_eq!(
            replay["features"][0]["resolved"]["profile"]["points_mm"][0],
            json!([-32., 10.])
        );
        if op == "reverse_orthographic" {
            assert_eq!(replay["outputs"], json!(["hull"]));
            assert_eq!(
                replay["features"][2]["resolved"]["profile"]["points_mm"][0],
                json!([-32., -5.])
            );
        }
    }
}

#[test]
fn outline_mode_distinguishes_strokes_from_filled_regions_and_removes_labels() {
    let image = png(50, 36, |x, y| {
        ((5..=34).contains(&x) && (y == 3 || y == 32))
            || ((3..=32).contains(&y) && (x == 5 || x == 34))
            || ((12..=17).contains(&x) && (y == 14 || y == 19))
            || ((14..=19).contains(&y) && (x == 12 || x == 17))
            || x > 44
    });
    let args = json!({"imageBase64":image,"widthMm":30,"thicknessMm":2,"interpretation":"outline","crop":[1,1,42,34]});
    let result = call("reverse_image", args);
    let front = &result["projections"]["front"];
    assert_eq!(front["boundsPx"], json!([4., 2., 34., 32.]));
    assert_eq!(front["cutouts"], 1);
    assert_eq!(front["areaMm2"], 864.);
    assert_eq!(front["touchesBorder"], false);
}

#[test]
fn rotated_staircase_and_nonconvex_corners_remain_in_silhouette() {
    let image = png(80, 80, |x, y| {
        (4..72).contains(&x) && (4..72).contains(&y) && x < y + 8 && !(x > 40 && y > 55)
    });
    let design = call(
        "reverse_image",
        json!({"imageBase64":image,"widthMm":68,"thicknessMm":4,"simplifyPx":0.8}),
    );
    let n = design["projections"]["front"]["outerVertices"]
        .as_u64()
        .unwrap();
    assert!((6..=12).contains(&n));
    assert_eq!(design["projections"]["front"]["cutouts"], 0);
}

#[test]
fn fixed_cameras_measure_clipping_and_return_rechecked_correction() {
    let result = call(
        "inspect_views",
        json!({"scene":plate(),"size":64,"frameWidthM":0.01,"views":["front"],"autoCorrect":true}),
    );
    assert_eq!(result["pass"], false);
    assert_eq!(result["views"][0]["clipped"], true);
    assert_eq!(result["views"][0]["marginPx"], 0);
    assert_eq!(result["proposal"]["report"]["pass"], true);
    assert!(result["proposal"].get("scene").is_none());
}

#[test]
fn depth_buffer_exposes_hidden_parts_on_other_views() {
    let mut scene = plate();
    scene["parts"].as_array_mut().unwrap().push(
        json!({"name":"tag","shape":{"type":"box","size":[0.02,0.01,0.005],"center":[0,0,-0.02]}}),
    );
    let mut session = Session::default();
    session
        .load(serde_json::from_value(scene).unwrap())
        .unwrap();
    let result=run(&mut session,"inspect_views",json!({"ifRevision":1,"views":["front"],"images":true,"autoCorrect":true,"requiredParts":["tag"]})).unwrap();
    let view = &result["views"][0];
    assert_eq!(result["pass"], false);
    assert_eq!(result["missingParts"], json!(["tag"]));
    assert_eq!(view["parts"][1]["visiblePixels"], 0);
    assert!(view["parts"][1]["projectedPixels"].as_u64().unwrap() > 0);
    let fixed = &result["proposal"]["report"];
    assert_eq!(fixed["pass"], true);
    let rear = fixed["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["view"] == "rear")
        .unwrap();
    assert_eq!(rear["parts"][1]["visibleFraction"], 1.);
    // Round-trip a diagnostic image as an alpha mask at the matching angle.
    let reference =
        json!({"view":"front","imageBase64":view["imageBase64"],"mode":"alpha","minIoU":1.});
    let review = run(
        &mut session,
        "inspect_views",
        json!({"references":[reference]}),
    )
    .unwrap();
    assert_eq!(review["pass"], true);
    assert_eq!(review["views"][0]["comparison"]["iou"], 1.);
    assert_eq!(session.revision, 1);
}

#[test]
fn calibrated_reference_proposes_a_resized_scene_and_never_mutates_the_input() {
    let mask = png(30, 30, |x, y| (5..25).contains(&x) && (5..25).contains(&y));
    let mut session = Session::default();
    session
        .load(serde_json::from_value(plate()).unwrap())
        .unwrap();
    let result=run(&mut session,"inspect_views",json!({
        "autoCorrect":true,"references":[{"view":"front","imageBase64":mask,"widthMm":60,"minIoU":0.9}]
    })).unwrap();
    assert_eq!(result["pass"], false);
    assert_eq!(result["views"][0]["comparison"]["pass"], false);
    assert_eq!(result["proposal"]["report"]["pass"], true, "{result}");
    assert_eq!(
        result["proposal"]["report"]["views"][0]["comparison"]["iou"],
        1.
    );
    assert_eq!(session.revision, 1);
    assert_eq!(
        run(
            &mut session,
            "inspect_views",
            json!({"references":[{"view":"front","imageBase64":mask,"widthMm":60}]})
        )
        .unwrap()["pass"],
        false
    );
    let replay = call(
        "inspect_views",
        json!({"scene":result["proposal"]["scene"],"references":[{"view":"front","imageBase64":mask,"widthMm":60}]}),
    );
    assert_eq!(replay["pass"], true);
}

#[test]
fn invalid_images_controls_and_nested_fields_fail() {
    let filled = png(8, 8, |_, _| true);
    let diagonal = png(8, 8, |x, y| x == y);
    let mut session = Session::default();
    for (key, value) in [
        ("widthMm", json!(0)),
        ("thicknessMm", json!(-1)),
        ("mode", json!("red")),
        ("threshold", json!(256)),
        ("imageBase64", json!(filled)),
        ("imageBase64", json!(diagonal)),
        ("imageBase64", json!("YQ==")),
        ("imageBase64", json!("@@")),
        ("crop", json!([18446744073709551615u64, 1, 8, 8])),
    ] {
        let mut args = example("reverse_image");
        args[key] = value;
        assert!(run(&mut session, "reverse_image", args).is_err(), "{key}");
    }
    for (key, value) in [
        ("size", json!(500)),
        ("views", json!(["front", "front"])),
        ("views", json!(["bad"])),
        ("frameWidthM", json!(0)),
        ("requiredParts", json!(["missing"])),
        (
            "references",
            json!([{"view":"front","imageBase64":example("reverse_image")["imageBase64"],"typo":true}]),
        ),
        (
            "references",
            json!([{"view":"iso","imageBase64":example("reverse_image")["imageBase64"],"widthMm":30}]),
        ),
    ] {
        let mut args = example("inspect_views");
        args[key] = value;
        assert!(run(&mut session, "inspect_views", args).is_err(), "{key}");
    }
}
