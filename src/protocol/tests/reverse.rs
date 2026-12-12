use super::*;
use crate::{glb, model};
#[test]
fn reverse_returns_reusable_source_without_replacing_session() {
    let block = model::generate(
        &serde_json::from_value(json!({"name":"a","shape":{"type":"box","size":[1,2,3]}})).unwrap(),
    )
    .unwrap();
    for bytes in [
        glb::standard(&[&block]).unwrap(),
        glb::packed(&[&block]).unwrap(),
    ] {
        let args = json!({"glbBase64":STANDARD.encode(bytes),"ifRevision":0});
        let request = json!({"op":"reverse","args":args});
        let nd = exchange(false, &[request.clone(), json!({"op":"inspect"})]);
        let rpc = exchange(true, &[hello(), ready(), call(1, "reverse", args)]);
        let out = &rpc[1]["result"]["structuredContent"];
        assert_eq!(out["scene"]["parts"][0]["shape"]["type"], "box", "{rpc:?}");
        assert_eq!(out["report"]["summary"]["recovered"], 1);
        assert_eq!(out["plan"]["parameters"]["p001.y"], 2.);
        assert_eq!(nd[0]["result"], *out);
        assert_eq!(nd[1]["result"]["revision"], 0);
        let results = exchange(
            false,
            &[json!({"op":"load","args":{"scene":out["scene"]}}), request],
        );
        assert_eq!(results[0]["ok"], true);
        assert_eq!(results[1]["error"]["code"], "revision_conflict");
    }
}
