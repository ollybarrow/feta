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

#[test]
fn style_uses_its_own_snapshot_and_slot_before_generated_views() {
    let r = super::run("style");
    assert!(r.output.status.success(), "{}", r.error());
    let note = json!(["The finish is slightly warmer in this lighting."]);
    let round = |n| -> Value {
        serde_json::from_slice(&fs::read(r.dir().join(format!("rounds/{n}/review.json"))).unwrap())
            .unwrap()
    };
    let rejected = round("01");
    assert_eq!(rejected["accept"], false);
    assert_eq!(
        rejected["issues"],
        json!(["The handle protrudes through the shell."])
    );
    assert_eq!(rejected["notes"], note);
    let accepted = round("02");
    assert_eq!(accepted["accept"], true);
    assert_eq!(accepted["issues"], json!([]));
    assert_eq!(accepted["notes"], note);
    assert_eq!(r.status()["notes"], note);
    let inputs = r.dir().join("inputs");
    let style = inputs.join("style.png").canonicalize().unwrap();
    let reference = inputs.join("reference-1.png").canonicalize().unwrap();
    assert_eq!(
        fs::read(&style).unwrap(),
        fs::read(r.tmp.path().join("exemplar.png")).unwrap()
    );
    assert_ne!(fs::read(&style).unwrap(), fs::read(&reference).unwrap());
    for event in r.events.iter().filter(|e| e["role"] != "renderer") {
        let images = event["images"].as_array().unwrap();
        assert_eq!(event["references"], json!([reference]));
        assert_eq!(event["style_reference"], json!(style));
        assert_eq!(&images[..2], &[json!(reference), json!(style)]);
        assert_eq!(
            event["counts"],
            json!({"geometry_references":1,"style_references":1,"rendered_views":images.len()-2})
        );
    }
}
