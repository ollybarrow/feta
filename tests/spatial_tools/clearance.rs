use super::{cube, fixture, tool};
use feta::{operations::run, session::Session};
use serde_json::json;

#[test]
fn containment_and_close_disjoint_surfaces_are_distinguished() {
    let mut s = fixture(json!([
        cube("case", 0., 4.),
        cube("core", 0., 1.),
        cube("near", 3., 1.),
        cube("touch", -2.5, 1.)
    ]));
    let report = tool(&mut s, "detect_interference", json!({"limit":1}));
    assert_eq!(report["count"], 2);
    assert_eq!(report["truncated"], true);
    assert_eq!(report["hits"][0]["kind"], "containment");
    assert_eq!(report["hits"][0]["distance"], 1.5);
    assert_eq!(report["surfaceOnly"], json!([]));
    let gap = tool(&mut s, "measure_between", json!({"a":"case","b":"near"}));
    assert_eq!(gap["distance"], 0.5);
    let hits = tool(&mut s, "detect_interference", json!({"clearance":0.5}));
    assert_eq!(hits["count"], 3);
    assert_eq!(hits["hits"][1]["kind"], "within_clearance");
    assert_eq!(hits["hits"][2]["kind"], "contact_or_crossing");
    let pair = tool(
        &mut s,
        "detect_interference",
        json!({"parts":["case","near"],"clearance":0.49}),
    );
    assert_eq!(pair["count"], 0);
}

#[test]
fn containment_uses_each_island_and_does_not_fill_open_surfaces() {
    let mut s = fixture(
        json!([cube("box",0.,2.), {"name":"sheet","shape":{"type":"mesh",
        "positions":[[5,5,5],[5,6,5],[6,5,5],[0,0,0],[0.5,0,0],[0,0.5,0]],"indices":[0,1,2,3,4,5]}}]),
    );
    let report = tool(&mut s, "detect_interference", json!({}));
    assert_eq!(report["surfaceOnly"], json!(["sheet"]));
    assert_eq!(report["hits"][0]["kind"], "containment");
    // Both X/Y/Z bounds intersect, but the sampled spheres are disjoint.
    let mut spheres = fixture(
        json!([{"name":"a","shape":{"type":"ellipsoid","radii":[1,1,1]}},
        {"name":"b","shape":{"type":"ellipsoid","center":[1.5,1.5,1.5],"radii":[1,1,1]}}]),
    );
    assert_eq!(
        tool(&mut spheres, "detect_interference", json!({}))["count"],
        0
    );
}

#[test]
fn placement_sweeps_three_axes_and_pads_walls_and_obstacles() {
    let mut s = fixture(json!([
        {"name":"wallX","shape":{"type":"box","center":[0.5,1,1],"size":[1,2,2]}},
        {"name":"wallY","shape":{"type":"box","center":[1,0.5,1],"size":[2,1,2]}},
        {"name":"wallZ","shape":{"type":"box","center":[1,1,0.5],"size":[2,2,1]}}
    ]));
    let mut args = json!({"min":[0,0,0],"max":[2,2,2],"size":[0.75,0.75,0.75],"clearance":0.125});
    let space = tool(&mut s, "find_free_space", args.clone());
    assert_eq!(space["found"], true);
    assert_eq!(space["center"], json!([1.5, 1.5, 1.5]));
    args["size"][1] = json!(0.76);
    assert_eq!(
        tool(&mut s, "find_free_space", args.clone())["found"],
        false
    );
    args["size"][1] = json!(-1.);
    assert!(run(&mut s, "find_free_space", args).is_err());
    let mut empty = Session::default();
    assert!(run(&mut empty, "inspect_geometry", json!({})).is_err());
    let free = tool(
        &mut empty,
        "find_free_space",
        json!({"min":[0,0,0],"max":[1,1,1],"size":[1,1,1]}),
    );
    assert_eq!(free["found"], true);
}
