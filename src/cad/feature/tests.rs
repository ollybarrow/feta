use super::*;
use serde_json::json;

#[test]
fn profile_defaults_and_sketch_dependencies() {
    let sketch = parse(json!({
        "id": "s", "op": "sketch",
        "profile": {"type": "rectangle", "size_mm": [20, 10]},
        "holes": [{"type": "circle", "radius_mm": 2}]
    }))
    .unwrap();
    assert_eq!(sketch.kind, Kind::Sketch);
    assert_eq!(sketch.data["plane"], "xy");
    assert_eq!(sketch.data["origin_mm"], json!([0.0, 0.0, 0.0]));
    assert_eq!(sketch.data["holes"][0]["center_mm"], json!([0.0, 0.0]));
    assert_eq!(sketch.data["suppressed"], false);
    let body = parse(json!({"op":"extrude","id":"b","sketch":"s","distance_mm":-3})).unwrap();
    assert_eq!(body.dependencies, [("s".into(), Kind::Sketch)]);
    assert_eq!(body.data["distance_mm"], -3.0);
    let rev = parse(json!({"op":"revolve","id":"r","sketch":"s","axis":"v"})).unwrap();
    assert_eq!(rev.data["angle_deg"], 360.0);
}

#[test]
fn sweep_and_loft_keep_section_order_and_defaults() {
    let sweep = parse(json!({"id":"bar","op":"sweep","sketch":"s",
        "path_mm":[[0,0,0],[0,0,40],[10,0,40]]}))
    .unwrap();
    assert_eq!(sweep.dependencies, [("s".into(), Kind::Sketch)]);
    assert_eq!(sweep.data["bend_radius_mm"], 0.0);
    let loft = parse(json!({"id":"body","op":"loft","sketches":["s","m","e"]})).unwrap();
    assert_eq!(
        loft.dependencies,
        ["s", "m", "e"].map(|id| (id.into(), Kind::Sketch))
    );
    assert_eq!(loft.data["ruled"], false);
}

#[test]
fn modifiers_preserve_target() {
    let cut = parse(json!({"op":"subtract","id":"cut","target":"a","tool":"b","suppressed":true}))
        .unwrap();
    assert_eq!(
        cut.dependencies,
        [("a".into(), Kind::Body), ("b".into(), Kind::Body)]
    );
    assert_eq!(cut.passthrough.as_deref(), Some("a"));
    let hole =
        parse(json!({"op":"hole","id":"h","target":"a","center_mm":[0,0,0],"diameter_mm":2}))
            .unwrap();
    assert_eq!(hole.passthrough.as_deref(), Some("a"));
    assert_eq!(hole.data["axis"], "z");
    assert!(hole.data.get("depth_mm").is_none());
}

#[test]
fn rejects_invalid_features_before_geometry() {
    for value in [
        json!({"id":"","op":"box","size_mm":[1,1,1]}),
        json!({"id":"b","op":"box","size_mm":[1,0,1]}),
        json!({"id":"b","op":"box","size_mm":[1,1,1],"extra":true}),
        json!({"id":"s","op":"sketch","profile":{"type":"circle","radius_mm":1,"extra":true}}),
        json!({"id":"s","op":"sketch","profile":{"type":"polygon","points_mm":[[0,0],[1,1]]}}),
        json!({"id":"b","op":"extrude","sketch":"s","distance_mm":0}),
        json!({"id":"b","op":"revolve","sketch":"s","axis":"u","angle_deg":361}),
        json!({"id":"b","op":"sweep","sketch":"s","path_mm":[[0,0,0]]}),
        json!({"id":"b","op":"sweep","sketch":"s","path_mm":[[0,0,0],[0,0,0]]}),
        json!({"id":"b","op":"sweep","sketch":"s","path_mm":[[0,0,0],[0,0,1]],"bend_radius_mm":-2}),
        json!({"id":"b","op":"loft","sketches":["s"]}),
        json!({"id":"b","op":"loft","sketches":["s","s"]}),
        json!({"id":"b","op":"cylinder","radius_mm":1,"height_mm":3,"axis":"u"}),
        json!({"id":"b","op":"linear_pattern","target":"a","count":3,"step_mm":[0,0,0]}),
        json!({"id":"b","op":"circular_pattern","target":"a","count":129}),
        json!({"id":"b","op":"union","target":"a","tool":"a"}),
        json!({"id":"b","op":"fillet","target":" a","radius_mm":2}),
        json!({"id":"b","op":"chamfer","target":"a","distance_mm":-1}),
        json!({"id":"b","op":"hollow","target":"a","thickness_mm":1,"opening":"x"}),
        json!({"id":"b","op":"hole","target":"a","center_mm":[0,0,0],"diameter_mm":2,"depth_mm":0}),
    ] {
        assert!(parse(value.clone()).is_err(), "accepted {value}");
    }
}
