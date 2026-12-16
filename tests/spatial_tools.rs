//! Spatial tools share the read-only session dispatcher across MCP and JSON Lines.
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn fixture(parts: Value) -> Session {
    let mut s = Session::default();
    s.load(
        serde_json::from_value(json!({"version":1,"name":"Spatial tests","parts":parts})).unwrap(),
    )
    .unwrap();
    s
}
fn cube(name: &str, x: f64, size: f64) -> Value {
    json!({"name":name,"shape":{"type":"box","center":[x,0,0],"size":[size,size,size]}})
}
fn tool(s: &mut Session, name: &str, args: Value) -> Value {
    let before = s.revision;
    let result = run(s, name, args).unwrap();
    assert_eq!(s.revision, before);
    assert_eq!(result["revision"], before);
    result
}

#[test]
fn volume_requires_a_closed_oriented_part() {
    let mut s = fixture(
        json!([cube("body",4.,2.),{"name":"sheet","shape":{"type":"mesh",
        "positions":[[0,0,0],[1,0,0],[0,1,0]],"indices":[0,1,2]}}]),
    );
    let report = tool(&mut s, "inspect_geometry", json!({}));
    let body = &report["parts"][0];
    assert_eq!(body["areaM2"], 24.);
    assert_eq!(body["volumeM3"], 8.);
    assert_eq!(body["volumeCentroid"], json!([4., 0., 0.]));
    assert_eq!(body["weldedVertices"], 8);
    let sheet = &report["parts"][1];
    assert_eq!(sheet["areaM2"], 0.5);
    assert!(!sheet["watertight"].as_bool().unwrap());
    assert!(sheet["volumeM3"].is_null());
    assert!(sheet["volumeCentroid"].is_null());
    assert_eq!(sheet["topology"]["boundary_edges"], 3);
    assert!(run(
        &mut s,
        "inspect_geometry",
        json!({"parts":["sheet","sheet"]})
    )
    .is_err());
    assert!(run(&mut s, "inspect_geometry", json!({"parts":["missing"]})).is_err());
    assert_eq!(
        run(&mut s, "inspect_geometry", json!({"ifRevision":0}))
            .unwrap_err()
            .code,
        "revision_conflict"
    );
}

#[test]
fn face_and_edge_ids_survive_paging_and_normal_filters() {
    let mut s = fixture(json!([cube("block", 0., 2.)]));
    let all = tool(&mut s, "query_faces", json!({"part":"block"}));
    assert_eq!(all["count"], 6);
    let first = tool(&mut s, "query_faces", json!({"part":"block","limit":2}));
    assert_eq!(first["nextOffset"], 2);
    let rest = tool(
        &mut s,
        "query_faces",
        json!({"part":"block","offset":first["nextOffset"]}),
    );
    assert_eq!(rest["faces"][0], all["faces"][2]);
    assert!(rest["nextOffset"].is_null());
    let top = tool(
        &mut s,
        "query_faces",
        json!({"part":"block","normal":[0,2,0],"maxAngleDeg":0}),
    );
    assert_eq!(top["count"], 1);
    let top = &top["faces"][0];
    assert_eq!(top["triangles"], 2);
    assert_eq!(top["centroid"], json!([0., 1., 0.]));
    assert_eq!(top["areaM2"], 4.);
    assert!(all["faces"].as_array().unwrap().contains(top));
    let edges = tool(
        &mut s,
        "query_faces",
        json!({"part":"block","kind":"edges"}),
    );
    assert_eq!(edges["count"], 12);
    let edge = edges["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["endpoints"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p[1] == -1.)
        })
        .unwrap();
    let gap = tool(
        &mut s,
        "measure_between",
        json!({"a":"block","b":"block","featureA":top["id"],"featureB":edge["id"]}),
    );
    assert_eq!(gap["distance"], 2.);
    assert_eq!(gap["delta"][1], -2.);
    assert_eq!(gap["points"][0][1], 1.);
    assert!(run(
        &mut s,
        "measure_between",
        json!({"a":"block","b":"block","featureA":"f9999"})
    )
    .is_err());
    for args in [
        json!({"part":"block","normal":[0,0,0]}),
        json!({"part":"block","limit":0}),
        json!({"part":"block","kind":"edges","normal":[0,1,0]}),
        json!({"part":"block","maxAngleDeg":30}),
    ] {
        assert!(run(&mut s, "query_faces", args).is_err());
    }
}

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
    s.load(serde_json::from_str(include_str!("../examples/mechanics/gears.json")).unwrap())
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
