use super::{call, example, near, point};
use serde_json::json;

#[test]
fn triangle_centers_and_trimmed_corner() {
    let outer = example("geom_circumcircle");
    point(&outer["center"], &[2., 1.5]);
    near(&outer["radius"], 2.5);
    let inner = example("geom_incircle");
    point(&inner["center"], &[1., 1.]);
    point(&inner["contacts"]["bc"], &[1.6, 1.8]);
    let fillet = example("geom_fillet_corner");
    point(&fillet["start"], &[8., 0.]);
    point(&fillet["end"], &[10., 2.]);
    near(&fillet["sweepDegrees"], 90.);
    let fit = example("geom_fit_circle");
    near(&fit["radius"], 5.);
    near(&fit["maxError"], 0.);
}

#[test]
fn line_intersections_are_distinct_from_segment_hits() {
    let hit = call(
        "geom_intersect_lines",
        json!({"a":[0,0],"b":[1,0],"c":[3,-1],"d":[3,1]}),
    );
    point(&hit["point"], &[3., 0.]);
    assert_eq!(hit["onAB"], false);
    assert_eq!(hit["onCD"], true);
    let parallel = call(
        "geom_intersect_lines",
        json!({"a":[0,0],"b":[1,0],"c":[0,1],"d":[2,1]}),
    );
    assert_eq!(parallel["kind"], "parallel");
    let hit = example("geom_intersect_line_plane");
    near(&hit["travel"], 2.);
    assert_eq!(hit["onSegment"], true);
    let skew = example("geom_closest_lines");
    point(&skew["pointAB"], &[2., 0., 0.]);
    point(&skew["pointCD"], &[2., 0., 1.]);
}

#[test]
fn tangencies_and_disjoint_circles() {
    let hits = example("geom_intersect_circles");
    point(&hits["points"][0], &[3., 4.]);
    point(&hits["points"][1], &[3., -4.]);
    let hits = call(
        "geom_intersect_circles",
        json!({"centerA":[1,1],"radiusA":1,"centerB":[1,1],"radiusB":2}),
    );
    assert_eq!(hits["kind"], "disjoint");
    let tangent = call(
        "geom_intersect_line_circle",
        json!({"a":[1,1],"b":[1,2],"center":[0,0],"radius":1}),
    );
    assert_eq!(tangent["points"].as_array().unwrap().len(), 1);
    point(&tangent["points"][0], &[1., 0.]);
    let tangents = example("geom_tangents_from_point");
    point(&tangents["tangents"][0]["contact"], &[1.8, 2.4]);
    let common = example("geom_common_tangents");
    let lines = common["tangents"].as_array().unwrap();
    assert_eq!(lines.len(), 4);
    for tangent in lines {
        let [x, y]: [f64; 2] = serde_json::from_value(tangent["contactA"].clone()).unwrap();
        let [u, v]: [f64; 2] = serde_json::from_value(tangent["contactB"].clone()).unwrap();
        assert!((x * (u - x) + y * (v - y)).abs() < 1e-9);
        assert!(((u - 8.) * (u - x) + v * (v - y)).abs() < 1e-9);
    }
}

#[test]
fn polygon_area_clipping_offsets_and_distance() {
    let hull = example("geom_convex_hull");
    assert_eq!(hull["vertices"].as_array().unwrap().len(), 4);
    near(&example("geom_bounding_rectangle")["area"], 5.);
    let triangle = example("geom_polygon_properties");
    point(&triangle["centroid"], &[2., 4. / 3.]);
    near(&example("geom_clip_polygon")["area"], 12.);
    near(&example("geom_offset_polygon")["area"], 42.);
    let quad = json!([[0, 0], [0, 4], [5, 4], [5, 0]]);
    let inset = call(
        "geom_offset_polygon",
        json!({"vertices":quad,"distance":-1}),
    );
    near(&inset["area"], 6.);
    let empty = call(
        "geom_offset_polygon",
        json!({"vertices":quad,"distance":-2}),
    );
    assert_eq!(empty["vertices"], json!([]));
    let concave = example("geom_triangulate_polygon");
    assert_eq!(concave["triangles"].as_array().unwrap().len(), 4);
    near(&concave["area"], 12.);
    near(&example("geom_point_in_polygon")["signedDistance"], -1.);
    for (p, kind) in [
        ([0, 2], "boundary"),
        ([5, 4], "boundary"),
        ([6, 2], "outside"),
        ([1, 2], "inside"),
    ] {
        let hit = call("geom_point_in_polygon", json!({"vertices":quad,"point":p}));
        assert_eq!(hit["kind"], kind);
    }
}
