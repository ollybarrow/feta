use crate::{inspect::image::Image, operations::run, session::Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "fit_surface_sections";

// Each [top, bottom) run is a column of ink, with one clear column
// on either side of the drawing. All drawings span 8 mm in world X.
fn drawing(y: usize, runs: &[(usize, usize)]) -> Value {
    let width = runs.len() + 2;
    let mut image = Image::new(width, 8, [255; 4]);
    for (i, &(top, bottom)) in runs.iter().enumerate() {
        for row in top..bottom {
            image.pixels[row * width + i + 1] = [0, 0, 0, 255];
        }
    }
    let mut bytes = vec![];
    image.encode_png(&mut bytes, false).unwrap();
    let pitch = 8. / (runs.len() - 1) as f64;
    json!({"imageBase64":STANDARD.encode(bytes),"origin":[-1.5*pitch,y,8],
        "right":[pitch,0,0],"down":[0,0,-2]})
}

fn request() -> Value {
    json!({"name":"visor","unit":"mm","tolerance":0.05,
        "sections":[drawing(0,&[(2,5);5]),drawing(8,&[(2,5);9])]})
}

#[test]
fn discover_and_execute_the_section_example() {
    let mut s = Session::default();
    let query = json!({"query":"section drawings","limit":1});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let input = &schema["tool"]["inputSchema"];
    assert!(input["properties"].get("sections").is_some());
    assert!(input["properties"].get("grid").is_none());
    let result = run(&mut s, TOOL, input["examples"][0].clone()).unwrap();
    assert_eq!(result["pass"], true, "{result}");
    assert_eq!(s.revision, 0);
}

#[test]
fn edge_and_midline_use_calibrated_pixels_and_report_metre_parts() {
    let mut s = Session::default();
    for (trace, z) in [("center", 1.), ("upper", 4.), ("lower", -2.)] {
        let mut args = request();
        args["trace"] = json!(trace);
        args["checkpoints"] = json!([[0, 0, z], [8, 8, z], [3, 6, z]]);
        let result = run(&mut s, TOOL, args).unwrap();
        assert_eq!(result["pass"], true, "{result}");
        let report = &result["report"];
        assert_eq!(report["sectionTrace"]["observations"], 14);
        assert_eq!(report["native"]["pass"], true);
        assert_eq!(report["packed"]["pass"], true);
        let grid: Vec<Vec<[f64; 3]>> =
            serde_json::from_value(result["part"]["shape"]["grid"].clone()).unwrap();
        for row in grid {
            assert!(row[0][0].abs() < 1e-9);
            assert!((row.last().unwrap()[0] - 0.008).abs() < 1e-9);
            for p in row {
                assert!((p[2] - z / 1000.).abs() < 1e-9);
            }
        }
    }
}

#[test]
fn one_third_knot_from_seven_columns_interpolates_the_five_column_trace() {
    let mut args = request();
    let mut runs = [(2, 5); 7];
    runs[2] = (1, 5);
    args["sections"][1] = drawing(8, &runs);
    let result = run(&mut Session::default(), TOOL, args).unwrap();
    let x = result["part"]["shape"]["grid"][0][2][0].as_f64().unwrap();
    assert!((x - 0.008 / 3.).abs() < 1e-9);
}

#[test]
fn unevenly_spaced_drawings_recover_curvature_between_planes() {
    let mut args = request();
    args["sections"] = json!([
        drawing(0, &[(3, 5); 5]),
        drawing(2, &[(2, 4); 9]),
        drawing(8, &[(2, 4); 17])
    ]);
    args["v"] = json!([0, 2, 8]);
    // The three midlines lie on z = 1.25y - y²/8. Check two
    // intermediate sections independently of the raster samples.
    args["checkpoints"] = json!([[0, 4, 3], [8, 4, 3], [4, 6, 3]]);
    let result = run(&mut Session::default(), TOOL, args).unwrap();
    assert_eq!(result["pass"], true, "{result}");
    assert_eq!(result["report"]["sectionTrace"]["observations"], 31);
    assert_eq!(result["report"]["rows"], 3);
}

#[test]
fn diagonally_touching_pixels_describe_one_continuous_slope() {
    let mut args = request();
    let slope = [(1, 2), (2, 3), (3, 4), (4, 5), (5, 6)];
    args["sections"] = json!([drawing(0, &slope), drawing(8, &slope)]);
    args["checkpoints"] = json!([[0, 0, 5], [1, 4, 4], [8, 8, -3]]);
    let result = run(&mut Session::default(), TOOL, args).unwrap();
    assert_eq!(result["pass"], true, "{result}");
}

#[test]
fn full_trace_detects_an_isolated_deviation_beyond_the_control_budget() {
    let mut args = request();
    let mut runs = [(2, 5); 257];
    runs[39] = (1, 5);
    args["sections"] = json!([drawing(0, &runs), drawing(8, &runs)]);
    args["trace"] = json!("upper");
    args["maxColumns"] = json!(2);
    let result = run(&mut Session::default(), TOOL, args).unwrap();
    assert_eq!(result["pass"], false, "{result}");
    assert!(result["part"].is_null());
    assert_eq!(result["report"]["sectionTrace"]["observations"], 514);
}

#[test]
fn disconnected_or_clipped_ink_and_invalid_calibration_fail() {
    let mut s = Session::default();
    // A hole inside a connected stroke gives two possible midlines.
    let mut split = request();
    let source = &mut split["sections"][0]["imageBase64"];
    let mut bytes = STANDARD.decode(source.as_str().unwrap()).unwrap();
    let mut image = Image::decode(&bytes).unwrap();
    image.pixels[3 * image.w + 3] = [255; 4];
    bytes.clear();
    image.encode_png(&mut bytes, false).unwrap();
    *source = json!(STANDARD.encode(bytes));
    assert!(run(&mut s, TOOL, split).is_err());

    for runs in [
        [(2, 3), (3, 4), (0, 0), (3, 4), (2, 3)],
        [(2, 3), (2, 3), (5, 6), (5, 6), (5, 6)],
        [(2, 3), (1, 3), (0, 3), (1, 3), (2, 3)],
    ] {
        let mut args = request();
        args["sections"][0] = drawing(0, &runs);
        assert!(run(&mut s, TOOL, args).is_err());
    }
    for (key, vector) in [
        ("down", [0, 0, 0]),
        ("down", [1, 0, 0]),
        ("offset", [0, 1, 0]),
    ] {
        let mut args = request();
        args["sections"][1][key] = json!(vector);
        assert!(run(&mut s, TOOL, args).is_err());
    }
    for (key, value) in [
        ("sections", json!([drawing(0, &[(2, 5); 5])])),
        ("v", json!([1, 1])),
        ("trace", json!("outside")),
        ("grid", json!([])),
    ] {
        let mut args = request();
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err());
    }
}

#[test]
fn failed_check_preserves_scene_and_success_replaces_only_the_selected_part() {
    let mut s = Session::default();
    let scene = json!({"version":1,"name":"Meter","unit":"mm","parts":[
        {"name":"visor","color":"#228866","shape":{"type":"box","size":[8,8,1]}},
        {"name":"lamp","shape":{"type":"box","size":[1,1,2],"center":[0,0,-10]}}]});
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let before = s.scene();
    let mut tx = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":{
        "lockParts":["lamp"],"steps":[{"op":TOOL,"replace":true,"args":request()}]}}]});
    let mut bad = tx.clone();
    bad["steps"][0]["args"]["steps"][0]["args"]["checkpoints"] = json!([[4, 4, 7]]);
    assert!(run(&mut s, "transaction", bad).is_err());
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), before);
    tx["dryRun"] = json!(true);
    let preview = run(&mut s, "transaction", tx.clone()).unwrap();
    assert_eq!(s.scene(), before);
    tx["dryRun"] = json!(false);
    let result = run(&mut s, "transaction", tx.clone()).unwrap();
    assert_eq!(result["recipes"], preview["recipes"]);
    assert_eq!(result["changedParts"], json!(["visor"]));
    assert_eq!(s.scene().parts[0].color, before.parts[0].color);
    assert_eq!(s.scene().parts[1], before.parts[1]);
    let glb = STANDARD.encode(crate::glb::packed(&s.meshes()).unwrap());
    let probe = json!({"glbBase64":glb,"name":"visor","unit":"mm","tolerance":0.05,
        "points":[[0,0,1],[8,8,1],[4,5,1]]});
    let check = run(&mut s, "measure_surface_error", probe).unwrap();
    assert_eq!(check["pass"], true);
    let stale = run(&mut s, "transaction", tx).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
}
