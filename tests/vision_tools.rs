#[path = "vision_tools/silhouette.rs"]
mod silhouette;
#[path = "vision_tools/template.rs"]
mod template;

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
