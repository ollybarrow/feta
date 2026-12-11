use serde_json::{json, Value};
use std::{fs, path::Path};

pub(super) fn write(dir: &Path, role: &str) {
    let scale = if role == "author" { 20 } else { 200 };
    let setting = json!({"reference":1, "world_anchor":[0,0,0],"pixel_anchor":[10,10],
        "up":[0,1,0],"right":[1,0,0],"pixels_per_unit":scale});
    fs::write(dir.join("registration.json"), setting.to_string()).unwrap();
}

pub(super) fn render(root: &Path, args: &[String], views: &Path, image: &[u8]) {
    let index = args.iter().position(|s| s == "--registration").unwrap();
    let frozen = Path::new(&args[index + 1]);
    let value: Value = serde_json::from_slice(&fs::read(frozen).unwrap()).unwrap();
    assert_eq!(
        value["pixels_per_unit"], 20,
        "later workers changed the matched view"
    );
    let initial = root.join("out/rounds/base-1/registration.json");
    assert_eq!(frozen, initial.canonicalize().unwrap());
    let reference = Path::new(&args[index + 2]);
    assert_eq!(
        reference,
        root.join("out/inputs/reference-1.png")
            .canonicalize()
            .unwrap()
    );
    fs::write(views.join("registered.png"), image).unwrap();
}

#[test]
fn preserves_author_registration_and_attaches_each_new_matched_view() {
    let r = super::run("registration");
    assert!(r.output.status.success(), "{}", r.error());
    assert_eq!(r.status()["round"], 2);
    let mut comparison = None;
    for event in &r.events {
        if event["role"] == "renderer" {
            comparison = Some(Path::new(event["views"].as_str().unwrap()).join("registered.png"));
        } else if let Some(ref png) = comparison {
            assert!(event["images"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p.as_str() == png.to_str()));
        }
    }
}
