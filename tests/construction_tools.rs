use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn call(name: &str, args: Value) -> Value {
    run(&mut Session::default(), name, args).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn example(name: &str) -> Value {
    let descriptor = call("discover_tools", json!({"name":name}));
    call(
        name,
        descriptor["tool"]["inputSchema"]["examples"][0].clone(),
    )
}

fn near(actual: &Value, expected: f64) {
    let v = actual.as_f64().expect("finite number");
    assert!((v - expected).abs() < 1e-8, "{v} != {expected}");
}

fn point(actual: &Value, expected: &[f64]) {
    let p = actual.as_array().unwrap();
    assert_eq!(p.len(), expected.len());
    for (x, &y) in p.iter().zip(expected) {
        near(x, y);
    }
}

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

#[test]
fn plane_fit_intersections_projection_and_location() {
    // z = x + 2y + 3. The dominant normal component is positive.
    let fit = call(
        "geom_fit_plane",
        json!({"points":[[0,0,3],[1,0,4],[0,1,5],[-1,3,8],[4,3,13]]}),
    );
    let k = 6.0_f64.sqrt().recip();
    point(&fit["normal"], &[k, 2. * k, -k]);
    near(&fit["maxError"], 0.);
    let line = example("geom_intersect_planes");
    point(&line["point"], &[1., 2., 0.]);
    point(&line["direction"], &[0., 0., 1.]);
    let corner = example("geom_intersect_three_planes");
    point(&corner["point"], &[1., 2., 3.]);
    let projected = example("geom_project_to_plane");
    point(&projected["signedDistances"], &[1., -1.]);
    point(&projected["points"][0], &[1., 2., 2.]);
    let circle = example("geom_intersect_plane_sphere");
    near(&circle["radius"], 4.);
    let positions = example("geom_trilaterate");
    for (i, z) in [7.0_f64.sqrt(), -7.0_f64.sqrt()].into_iter().enumerate() {
        point(&positions["points"][i], &[3., 3., z]);
    }
}

#[test]
fn transforms_and_curve_sampling() {
    let frame = example("geom_transform_frame");
    point(&frame["points"][0], &[2., 1., 0.]);
    let rotation = example("geom_rotate_about_axis");
    point(&rotation["points"][0], &[1., 1., 0.]);
    let arc = call(
        "geom_sample_arc",
        json!({"start":[1,0,0],"middle":[-1,0,0],"end":[0,0,-1],"segments":3}),
    );
    near(&arc["sweepDegrees"], 270.);
    point(&arc["points"][2], &[-1., 0., 0.]);
    point(&example("geom_sample_bezier")["points"][4], &[2., 2., 0.]);
    point(&example("geom_sample_spline")["points"][4], &[1., 2., 1.]);
    point(&example("geom_sample_helix")["points"][48], &[4., 0., 12.]);
    let samples = call(
        "geom_resample_polyline",
        json!({"points":[[0,0,0],[0,0,0],[3,0,0],[3,5,0],[3,5,0]],"segments":4}),
    );
    near(&samples["spacing"], 2.);
    point(&samples["points"][2], &[3., 1., 0.]);
    assert_eq!(
        example("geom_simplify_polyline")["indices"],
        json!([0, 2, 3])
    );
}

#[test]
fn reject_degenerate_geometry_and_invalid_nested_inputs() {
    for (op, args) in [
        ("geom_circumcircle", json!({"a":[0,0],"b":[1,1],"c":[2,2]})),
        (
            "geom_fillet_corner",
            json!({"start":[0,0],"corner":[0,1],"end":[1,1],"radius":3}),
        ),
        ("geom_convex_hull", json!({"points":[[1,2],[2,2],[1,2]]})),
        (
            "geom_polygon_properties",
            json!({"vertices":[[0,0],[2,2],[2,0],[0,2]]}),
        ),
        (
            "geom_offset_polygon",
            json!({"vertices":[[0,0],[2,0],[1,1],[2,2],[0,2]],"distance":1}),
        ),
        (
            "geom_fit_plane",
            json!({"points":[[1,1,1],[2,2,2],[3,3,3]]}),
        ),
        ("geom_fit_circle", json!({"points":[[0,0],[1,1],[2,2]]})),
        (
            "geom_fit_circle",
            json!({"points":[[0,0],[1e-79,0],[0,1e-79]]}),
        ),
        ("geom_fit_circle", json!({"points":[[0,0],[1,1],[2,"bad"]]})),
        (
            "geom_project_to_plane",
            json!({"points":[[1,2]],"origin":[0,0,0],"normal":[1,0,0]}),
        ),
        (
            "geom_project_to_plane",
            json!({"points":[[1,2,3]],"origin":[0,0,0],"normal":[0,0,0]}),
        ),
        (
            "geom_resample_polyline",
            json!({"points":[[0,0,0],[1,2,3]],"segments":1024}),
        ),
        (
            "geom_sample_spline",
            json!({"points":[[0,0,0],[1,2,3],[2,1,0]],"segmentsPerSpan":512}),
        ),
    ] {
        assert!(run(&mut Session::default(), op, args).is_err(), "{op}");
    }
}
