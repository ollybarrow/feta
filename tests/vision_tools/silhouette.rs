use super::{call, example, png};
use serde_json::json;

#[test]
fn calibration_holes_and_parameter_edits_survive_replay() {
    for op in ["reverse_image", "reverse_orthographic"] {
        let traced = call(op, example(op));
        assert_eq!(traced["revision"], 0);
        assert_eq!(traced["sizeMm"], json!([32., 20., 8.]));
        let front = &traced["projections"]["front"];
        assert_eq!(front["mmPerPixel"], 2.);
        assert_eq!(front["cutouts"], 1);
        assert_eq!(front["areaMm2"], 576.);
        let replay = call(
            "cad_history",
            json!({"design":traced["design"],"overrides":{"width_mm":64,"depth_mm":10}}),
        );
        assert_eq!(replay["features"][1]["resolved"]["distance_mm"], 10.);
        assert_eq!(
            replay["features"][0]["resolved"]["profile"]["points_mm"][0],
            json!([-32., 10.])
        );
        if op == "reverse_orthographic" {
            assert_eq!(replay["outputs"], json!(["hull"]));
            assert_eq!(
                replay["features"][2]["resolved"]["profile"]["points_mm"][0],
                json!([-32., -5.])
            );
        }
    }
}

#[test]
fn outline_mode_distinguishes_strokes_from_filled_regions_and_removes_labels() {
    let image = png(50, 36, |x, y| {
        ((5..=34).contains(&x) && (y == 3 || y == 32))
            || ((3..=32).contains(&y) && (x == 5 || x == 34))
            || ((12..=17).contains(&x) && (y == 14 || y == 19))
            || ((14..=19).contains(&y) && (x == 12 || x == 17))
            || x > 44
    });
    let args = json!({"imageBase64":image,"widthMm":30,"thicknessMm":2,"interpretation":"outline","crop":[1,1,42,34]});
    let result = call("reverse_image", args);
    let front = &result["projections"]["front"];
    assert_eq!(front["boundsPx"], json!([4., 2., 34., 32.]));
    assert_eq!(front["cutouts"], 1);
    assert_eq!(front["areaMm2"], 864.);
    assert_eq!(front["touchesBorder"], false);
}

#[test]
fn rotated_staircase_and_nonconvex_corners_remain_in_silhouette() {
    let image = png(80, 80, |x, y| {
        (4..72).contains(&x) && (4..72).contains(&y) && x < y + 8 && !(x > 40 && y > 55)
    });
    let design = call(
        "reverse_image",
        json!({"imageBase64":image,"widthMm":68,"thicknessMm":4,"simplifyPx":0.8}),
    );
    let n = design["projections"]["front"]["outerVertices"]
        .as_u64()
        .unwrap();
    assert!((6..=12).contains(&n));
    assert_eq!(design["projections"]["front"]["cutouts"], 0);
}
