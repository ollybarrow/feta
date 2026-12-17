use super::{cad, fixture, read};
use serde_json::json;
use std::{f64::consts::PI, fs};

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn rebuilt_plate_matches_analytic_volume_and_replays_at_the_pad() {
    let dir = fixture();
    let root = dir.path();
    let args = "rebuild plate.json --set width=120 --set bore=18 -o variant";
    cad(root, args, true);
    cad(root, args, false);
    let bundle = root.join("variant");
    let report = read(&bundle.join("history.json"));
    let part = &report["parts"][0];
    let pad = 120. * 60. * 8.;
    let rounded = pad - (4. - PI) * 8. * 8. * 8.;
    let expected = rounded + PI * (17. * 17. * 10. - 9. * 9. * 18. - 4. * 3.3 * 3.3 * 8.);
    assert!((part["volume_mm3"].as_f64().unwrap() - expected).abs() < 1e-5);
    assert!((part["bounds_mm"][0][0].as_f64().unwrap() + 60.).abs() < 1e-6);
    assert!(fs::read_to_string(bundle.join("model.step"))
        .unwrap()
        .contains("CYLINDRICAL_SURFACE"));
    assert!(fs::read(bundle.join("model.glb"))
        .unwrap()
        .starts_with(b"glTF"));
    assert!(fs::read(bundle.join("preview.png"))
        .unwrap()
        .starts_with(b"\x89PNG"));
    assert_eq!(
        read(&bundle.join("scene.json"))["parts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let replay = cad(
        root,
        "build variant/design.json --through pad -o pad.iges",
        true,
    );
    assert!((replay["parts"][0]["volume_mm3"].as_f64().unwrap() - pad).abs() < 1e-5);
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn failed_cut_reports_its_feature_and_leaves_no_bundle() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let design = json!({
        "version":1,"name":"Missed hole","units":"mm",
        "features":[
            {"id":"stock","op":"box","size_mm":[10,10,10]},
            {"id":"off_stock","op":"hole","target":"stock","diameter_mm":2,"center_mm":[30,0,0]}
        ]
    });
    fs::write(root.join("miss.json"), design.to_string()).unwrap();
    let err = cad(root, "rebuild miss.json -o bundle", false);
    assert!(err["error"]["message"]
        .as_str()
        .unwrap()
        .contains("off_stock"));
    assert!(!root.join("bundle").exists());
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn pulley_port_count_changes_cut_volume_without_changing_the_rim() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("pulley.json"),
        include_str!("../../examples/cad/parametric-pulley.json"),
    )
    .unwrap();
    let model = cad(
        root,
        "build pulley.json --set port_count=8 -o wheel.step",
        true,
    );
    let turned = &model["features"][1];
    let body = &model["parts"][0];
    assert_eq!(model["features"][3]["solids"], 8);
    assert_eq!(body["solids"], 1);
    let removed = turned["volume_mm3"].as_f64().unwrap() - body["volume_mm3"].as_f64().unwrap();
    assert!((removed - 8. * PI * 25. * 6.).abs() < 1e-5);
    assert_eq!(turned["bounds_mm"], body["bounds_mm"]);
    cad(root, "history pulley.json --set port_count=20", false);
}
