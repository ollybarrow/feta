use super::{cube, fixture, tool};
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::operations::run;
use serde_json::json;

#[test]
fn sections_intersect_real_surfaces_and_previews_can_be_compared() {
    let mut s = fixture(json!([cube("front", 0., 1.), cube("other", 2., 1.)]));
    let section = tool(
        &mut s,
        "section_view",
        json!({"view":"front","sectionMm":0,"parts":["front"]}),
    );
    assert_eq!(section["mimeType"], "image/svg+xml");
    assert!(STANDARD
        .decode(section["dataBase64"].as_str().unwrap())
        .unwrap()
        .starts_with(b"<svg"));
    assert!(run(
        &mut s,
        "section_view",
        json!({"view":"front","sectionMm":600})
    )
    .is_err());
    let preview = run(
        &mut s,
        "preview",
        json!({"view":"top","size":96,"background":"transparent"}),
    )
    .unwrap();
    let args =
        json!({"view":"top","background":"transparent","referenceBase64":preview["pngBase64"]});
    let before = tool(&mut s, "visual_compare", args.clone());
    assert_eq!(before["comparison"]["maxError"], 0);
    assert!(before["comparison"]["changedBoundsPx"].is_null());
    s.remove("front").unwrap();
    let after = tool(&mut s, "visual_compare", args);
    assert!(after["comparison"]["changedPixels"].as_u64().unwrap() > 0);
    assert!(after["comparison"]["changedBoundsPx"].is_array());
    assert!(run(&mut s, "visual_compare", json!({"referenceBase64":"AQID"})).is_err());
}

#[test]
fn explain_labels_inferred_gears_and_static_geometry() {
    let mut s = fixture(json!([cube("block", 0., 1.)]));
    let report = tool(&mut s, "explain_model", json!({}));
    assert_eq!(report["analysis"]["recognized"], false);
    assert_eq!(report["inferredJoints"], json!([]));
    s.load(serde_json::from_str(include_str!("../../examples/mechanics/gears.json")).unwrap())
        .unwrap();
    let report = tool(&mut s, "explain_model", json!({}));
    assert_eq!(report["analysis"]["features"][0]["kind"], "spur");
    assert!(report["summary"]
        .as_str()
        .unwrap()
        .contains("opposite direction"));
    assert_eq!(report["analysis"]["movingParts"], 4);
    assert!(!report["inferredJoints"].as_array().unwrap().is_empty());
}
