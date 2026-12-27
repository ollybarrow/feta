use crate::{inspect::image::Image, operations::run, session::Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "fit_surface_views";

// The ordered camera sees the corners (±10, ±8, 0) at 1 px/mm.
fn anchor() -> Value {
    json!({"eye":[0,0,100],"target":[0,0,0],"up":[0,1,0],
        "focalPx":100,"principalPx":[50.5,50.5],
        "pixels":[[[40.5,42.5],[60.5,42.5]],[[40.5,58.5],[60.5,58.5]]]})
}

fn dots([x, y, z]: [i32; 3], up: [i32; 3], pixels: &[(usize, usize)]) -> Value {
    let mut image = Image::new(100, 100, [255; 4]);
    for &(u, v) in pixels {
        image.pixels[v * 100 + u] = [0, 0, 0, 255];
    }
    let mut bytes = vec![];
    image.encode_png(&mut bytes, false).unwrap();
    json!({"eye":[x,y,z],"target":[x,y,0],"up":up,
        "focalPx":100,"principalPx":[50.5,50.5],
        "markers":{"rows":2,"columns":2,"order":"epipolar","imageBase64":STANDARD.encode(bytes)}})
}

fn pair() -> [Value; 2] {
    // Opposite 90° rolls. Each image sees one diagonal of the grid.
    [
        dots([20, 8, 100], [-1, 0, 0], &[(50, 20), (34, 40)]),
        dots([-20, 8, 100], [1, 0, 0], &[(50, 20), (66, 40)]),
    ]
}

fn complete() -> Value {
    dots(
        [20, 8, 100],
        [-1, 0, 0],
        &[(50, 20), (50, 40), (34, 20), (34, 40)],
    )
}

fn job(others: &[Value]) -> Value {
    let views: Vec<_> = std::iter::once(anchor())
        .chain(others.iter().cloned())
        .collect();
    json!({"name":"lid","unit":"mm","tolerance":0.01,"flip":true,"views":views,
        "checkpoints":[[-10,8,0],[10,8,0],[-10,-8,0],[10,-8,0],[0,0,0]]})
}

#[test]
fn complementary_rolled_images_recover_an_editable_surface_in_anchor_order() {
    let mut s = Session::default();
    let result = run(&mut s, TOOL, job(&pair())).unwrap();
    assert_eq!(result["pass"], true);
    assert_eq!(result["report"]["packed"]["pass"], true);
    let t = &result["report"]["triangulation"];
    assert_eq!(t["points"], 4);
    assert!(t["maxReprojectionPx"].as_f64().unwrap() < 1e-9);
    let c = &t["correspondence"];
    assert_eq!(c["observations"], 8);
    assert_eq!(c["matchedPerView"], json!([4, 2, 2]));
    assert_eq!(c["minViewsPerPoint"], 2);
    let grid: Vec<Vec<[f64; 3]>> =
        serde_json::from_value(result["part"]["shape"]["grid"].clone()).unwrap();
    assert_eq!(grid.len(), 2);
    for (row, y) in grid.iter().zip([0.008, -0.008]) {
        assert_eq!(row.len(), 2);
        for (point, x) in row.iter().zip([-0.01, 0.01]) {
            assert!((point[0] - x).abs() < 1e-9);
            assert!((point[1] - y).abs() < 1e-9);
            assert!(point[2].abs() < 1e-9);
        }
    }
    let full = run(&mut s, TOOL, job(&[complete()])).unwrap();
    assert_eq!(full["pass"], true);
    assert_eq!(
        full["report"]["triangulation"]["correspondence"]["matchedPerView"],
        json!([4, 4])
    );
    assert_eq!(s.revision, 0);
}

#[test]
fn ambiguous_rows_and_missing_coverage_leave_the_recipe_uncommitted() {
    let mut s = Session::default();
    let scene = json!({"version":1,"name":"Meter","unit":"mm","parts":[
        {"name":"lid","shape":{"type":"box","size":[20,16,1]}},
        {"name":"lamp","shape":{"type":"box","size":[1,1,2],"center":[0,0,-10]}}]});
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let before = s.scene();
    // Both dots on each scan line could match either anchor in that row.
    let ambiguous = dots(
        [28, 0, 100],
        [0, 1, 0],
        &[(12, 42), (32, 42), (12, 58), (32, 58)],
    );
    for (args, reason) in [
        (job(&[ambiguous]), "ambiguous"),
        (job(&pair()[..1]), "coverage"),
    ] {
        let tx = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":{
            "lockParts":["lamp"],"steps":[{"op":TOOL,"replace":true,"args":args}]}}]});
        let error = run(&mut s, "transaction", tx).unwrap_err();
        assert!(error.message.contains(reason), "{}", error.message);
        assert_eq!(s.scene(), before);
        assert_eq!(s.revision, 1);
    }
}

#[test]
fn redundant_capture_cannot_hide_bad_dots_or_invalid_calibration() {
    let mut s = Session::default();
    let mut wrong_size = complete();
    wrong_size["markers"]["columns"] = json!(3);
    for bad in [
        wrong_size,
        dots([20, 8, 100], [-1, 0, 0], &[]),
        dots(
            [20, 8, 100],
            [-1, 0, 0],
            &[(50, 20), (50, 40), (34, 20), (34, 40), (13, 13)],
        ),
        // Both dots claim the same top-left corner.
        dots([20, 8, 100], [-1, 0, 0], &[(50, 20), (52, 25)]),
        // No corresponding station lies on this sight line.
        dots([20, 8, 100], [-1, 0, 0], &[(3, 10)]),
        // The top-left corner is on the baseline between the two eyes.
        dots([5, -4, 150], [0, 1, 0], &[(40, 42)]),
    ] {
        assert!(run(&mut s, TOOL, job(&[complete(), bad])).is_err());
    }
    let mut invalid = job(&[complete()]);
    invalid["views"][0] = complete();
    assert!(run(&mut s, TOOL, invalid).is_err());
    assert_eq!(s.revision, 0);
}

#[test]
fn reprojection_statistics_count_only_observed_pixels() {
    // Introduce a subpixel calibration error in the last view. Project
    // back with the known 90° rolls and original diagonal visibility.
    let mut args = job(&pair());
    args["views"][2]["principalPx"][0] = json!(50.85);
    let report = super::reconstruct(&mut args).unwrap();
    let grid: Vec<Vec<[f64; 3]>> = serde_json::from_value(args["grid"].take()).unwrap();
    let mut sum = 0.;
    let mut worst = (0., [0; 3]);
    for (j, row) in grid.iter().enumerate() {
        for (i, &[x, y, z]) in row.iter().enumerate() {
            let s = 100. / (100. - z);
            let (dx, dy) = (20. * i as f64, 16. * j as f64);
            let a = (x * s + 10. - dx).hypot(-y * s + 8. - dy);
            let (k, b) = if i == j {
                (1, ((y - 8.) * s + dy).hypot((x - 20.) * s + 30. - dx))
            } else {
                (
                    2,
                    (0.35 - (y - 8.) * s - dy).hypot(30. - (x + 20.) * s - 20. * j as f64),
                )
            };
            for (view, error) in [(0, a), (k, b)] {
                sum += error * error;
                if error > worst.0 {
                    worst = (error, [view, j, i]);
                }
            }
        }
    }
    assert!(worst.0 > 0.01);
    assert!((report["rmsReprojectionPx"].as_f64().unwrap() - (sum / 8.).sqrt()).abs() < 1e-10);
    assert!((report["maxReprojectionPx"].as_f64().unwrap() - worst.0).abs() < 1e-10);
    let [view, row, col] = worst.1;
    assert_eq!(report["worst"], json!({"view":view,"row":row,"column":col}));
}
