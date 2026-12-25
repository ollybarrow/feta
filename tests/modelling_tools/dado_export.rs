use super::{edit, run, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;

#[test]
fn fit_the_locked_shelf_even_when_its_packed_edge_rounds_out() {
    // Sizing from native positions alone leaves only 0.199974 mm in the GLB.
    let scene = json!({"name":"Bookcase","version":1,"unit":"mm","parts":[
        {"name":"Side","shape":{"type":"box","size":[18,711.2,300],"center":[-600.6,355.6,0]}},
        {"name":"Upper","shape":{"type":"box","size":[1195.2,18,300],"center":[0,469,0]}}
    ]});
    let proposal = edit(
        "scene_fit_dados",
        json!({
            "scene":scene,"parts":["Side"],"fromParts":["Upper"],"clearanceMm":0.2
        }),
    );
    let mut assembled = Session::default();
    assembled
        .load(serde_json::from_value(proposal["scene"].clone()).unwrap())
        .unwrap();
    let data = STANDARD.encode(feta::glb::packed(&assembled.meshes()).unwrap());
    let pair = json!({"a":"Side","b":"Upper","glbBase64":data});
    let gap = run(&mut Session::default(), "measure_between", pair).unwrap();
    assert_eq!(gap["source"], "glb");
    let mm = gap["distance"].as_f64().unwrap() * 1000.;
    assert!((0.2..=0.25).contains(&mm), "{mm}");
    assert_eq!(proposal["dados"][0]["packedGapMm"], json!(mm));
}
