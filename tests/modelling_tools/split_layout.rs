//! Stress the intervals that cannot be recovered by a single equal-spacing rule.
use super::{edit, json, Value};

fn panel(length: f64, bed: f64, holes: Value) -> Value {
    json!({"parts":["Cover"],"bedMm":[bed,130,40],"marginMm":5,
    "clearanceMm":0.235,"minWebMm":3.485,"keyDepthMm":8,
    "scene":{"version":1,"name":"Long rail","unit":"mm","parts":[
        {"name":"Cover","shape":{"type":"profile_extrusion","plane":"xy",
          "distance":3,"origin":[0,0,0],"tolerance":0.01,
          "profile":{"type":"rectangle","size":[length,80]},"holes":holes}}
    ]}})
}

#[test]
fn reserve_space_before_a_long_window() {
    // From the left edge a first cut at 162 mm fills the bed, but
    // strands the next joint. To get past the window we must place
    // TWO cuts before it, with the second between 163.5 and 165.25.
    let args = panel(
        496.,
        180.,
        json!([
            {"type":"rectangle","center":[1.75,0],"size":[145.5,20]}
        ]),
    );
    let result = edit("scene_split_panel", args);
    let seams = result["split"]["seams"].as_array().unwrap();
    assert_eq!(seams.len(), 3);
    let x = |i: usize| seams[i]["positionMm"].as_f64().unwrap() + 248.;
    assert!(x(0) < 154.);
    assert!((163.45..165.3).contains(&x(1)));
    assert!(x(2) >= 325.9);
}

#[test]
fn reverse_search_keeps_the_endpoint_of_a_full_bed() {
    // Eight pieces can span at most 8 * 165.75 - 7 * 7.75 = 1271.75 mm.
    // Nine can span 1429.75. A rounded-away predecessor used to return no plan.
    let args = panel(
        1426.5,
        175.75,
        json!([
            {"type":"rectangle","center":[-32.75,0],"size":[5.5,7]},
            {"type":"rectangle","center":[-563.5,0],"size":[4,7]}
        ]),
    );
    let result = edit("scene_split_panel", args);
    assert_eq!(result["split"]["sections"].as_array().unwrap().len(), 9);
}

#[test]
fn bring_the_keys_inboard_to_clear_mounting_posts() {
    let mut holes = vec![];
    for sign in [-1, 1] {
        holes.push(json!({"type":"circle","center":[sign*73,0],"radius":5}));
        for y in [-30, 30] {
            holes.push(json!({"type":"circle","center":[sign*57,y],"radius":2.2}));
        }
    }
    let mut args = panel(440., 180., Value::Array(holes));
    args["minWebMm"] = json!(3.);
    args["clearanceMm"] = json!(0.25);
    let result = edit("scene_split_panel", args);
    let report = &result["split"];
    assert_eq!(report["sections"], json!(["Cover", "Cover 2", "Cover 3"]));
    let key = report["keyOffsetMm"].as_f64().unwrap();
    assert!((key - 80. / 6.).abs() < 1e-6);
    let base = report["seams"][0]["positionMm"].as_f64().unwrap();
    assert!((-65.0..-62.2).contains(&base));
    // The tip passes *below* the upper post, not through its bore.
    assert!(base + 8.265 > -57. - 2.2);
    assert!(30. - 2.2 - (key + 8.4) >= 3.);
}
