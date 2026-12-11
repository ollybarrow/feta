use serde_json::{json, Value};
use std::{fs, path::Path};

pub(super) fn write(dir: &Path, mode: &str, role: &str) {
    let view =
        json!({"label":"Carriage", "target":[1,2,3],"width":1.2, "toward_camera":[1,0.2,0.8]});
    let mut views = vec![
        view.clone(),
        json!({"label":"Gauge","target":[0,0,0],"width":0.1,"toward_camera":[0,1,0],"up":[0,0,1]}),
    ];
    match mode {
        "focal-duplicate" => views[1]["label"] = json!(" carriage "),
        "focal-parallel" => views[1]["up"] = json!([0, 3, 0]),
        "focal-limit" => views = vec![view; 5],
        "focal-width" => views[0]["width"] = json!(0),
        "focal-vector" => views[0]["toward_camera"] = json!([0, 0, 0]),
        "focal" if role != "author" => views.clear(),
        _ => (),
    }
    fs::write(
        dir.join("camera.json"),
        json!({"focal_views":views}).to_string(),
    )
    .unwrap();
}

pub(super) fn render(args: &[String], dir: &Path, image: &[u8]) {
    let index = args.iter().position(|s| s == "--focal").unwrap();
    let path = Path::new(&args[index + 1]);
    let spec: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(path.ends_with("base-1/focal-views.json"));
    assert_eq!(spec[0]["label"], "Carriage");
    assert_eq!(spec[1]["up"], json!([0.0, 0.0, 1.0]));
    for name in ["focal.png", "focal-01.png", "focal-02.png"] {
        fs::write(dir.join(name), image).unwrap();
    }
}

#[test]
fn freezes_named_focal_views_and_attaches_the_current_round_to_every_role() {
    let r = super::run("focal");
    assert!(r.output.status.success(), "{}", r.error());
    let mut round_views = None;
    for e in &r.events {
        if e["role"] == "renderer" {
            round_views = Some(Path::new(e["views"].as_str().unwrap()).join("focal.png"));
        } else if let Some(png) = &round_views {
            assert_eq!(
                e["images"].as_array().unwrap().last().unwrap().as_str(),
                png.to_str()
            );
        }
    }
}

#[test]
fn rejects_invalid_focal_views_before_blender_and_requests_correction() {
    for mode in [
        "focal-duplicate",
        "focal-parallel",
        "focal-limit",
        "focal-width",
        "focal-vector",
    ] {
        let r = super::run(mode);
        assert!(!r.output.status.success(), "{mode}");
        assert_eq!(r.roles(), ["author", "author"]);
        assert!(r.error().contains("focal view"), "{mode}: {}", r.error());
    }
}
