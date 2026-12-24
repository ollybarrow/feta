use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

#[test]
fn exported_gap_uses_the_supplied_geometry_even_when_the_live_names_match() {
    let exported = fixture(json!([cube("a", 0., 1.), cube("b", 4., 1.)]));
    let mut live = fixture(json!([cube("a", 0., 1.), cube("b", 2., 1.)]));
    for bytes in [
        feta::glb::packed(&exported.meshes()).unwrap(),
        feta::glb::standard(&exported.meshes()).unwrap(),
    ] {
        let data = STANDARD.encode(bytes);
        let mut request = json!({"a":"a","b":"b","glbBase64":data});
        for s in [&mut live, &mut Session::default()] {
            let gap = tool(s, "measure_between", request.clone());
            assert_eq!(gap["source"], "glb");
            assert_eq!(gap["distance"], 3.);
            assert_eq!(gap["points"][0][0], 0.5);
            assert_eq!(gap["points"][1][0], 3.5);
        }
        request["featureA"] = json!("f0");
        assert!(run(&mut live, "measure_between", request).is_err());
    }
    let gap = tool(&mut live, "measure_between", json!({"a":"a","b":"b"}));
    assert_eq!(gap["distance"], 1.);
}

#[test]
fn invalid_or_incomplete_exports_never_fall_back_to_the_live_session() {
    let mut live = fixture(json!([cube("a", 0., 1.), cube("b", 2., 1.)]));
    let other = fixture(json!([cube("a", 0., 1.)]));
    let glb = STANDARD.encode(feta::glb::packed(&other.meshes()).unwrap());
    for data in [json!(null), json!("?"), json!("AAAA"), json!(glb)] {
        let args = json!({"a":"a","b":"b","glbBase64":data});
        assert!(run(&mut live, "measure_between", args).is_err());
    }
}
