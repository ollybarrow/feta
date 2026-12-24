//! Spatial tools share the read-only session dispatcher across MCP and JSON Lines.
#[path = "spatial_tools/clearance.rs"]
mod clearance;
#[path = "spatial_tools/export_gap.rs"]
mod export_gap;
#[path = "spatial_tools/inspection.rs"]
mod inspection;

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
