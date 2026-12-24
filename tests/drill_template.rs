use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

const TOOL: &str = "drill_template";

fn panel(plane: &str) -> Value {
    json!({"type":"profile_extrusion","plane":plane,"origin":[30,-8,11],
        "distance":-4,"tolerance":0.01,
        "profile":{"type":"rectangle","center":[7,-3],"size":[100,70]},
        "holes":[{"type":"rectangle","size":[10,10]},
                 {"type":"circle","center":[28,-15],"radius":3}]})
}

fn load(shape: Value) -> Session {
    let mut s = Session::default();
    let scene = json!({"version":1,"name":"Mount","unit":"mm","parts":[
        {"name":"Rail","shape":shape},
        {"name":"Block","shape":{"type":"box","center":[1,2,3],"size":[6,7,8]}}]});
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    s
}

fn pair(value: &Value) -> [f64; 2] {
    serde_json::from_value(value.clone()).unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 0.0001, "{actual} vs {expected}");
}

fn verify_pdf(report: &Value) {
    assert_eq!(report["mimeType"], "application/pdf");
    let pdf = STANDARD
        .decode(report["dataBase64"].as_str().unwrap())
        .unwrap();
    assert_eq!(report["bytes"], pdf.len());
    assert!(pdf.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&pdf);
    let mut tail = text.rsplit_once("startxref").unwrap().1.split_whitespace();
    let offset: usize = tail.next().unwrap().parse().unwrap();
    assert!(pdf[offset..].starts_with(b"xref"));
    assert_eq!(tail.next(), Some("%%EOF"));
}

#[test]
fn projects_offset_panels_from_both_sides_and_rechecks_export() {
    // The circle is 71 mm from the low U edge and 23 mm from the low V edge.
    for (plane, center_mm, front, back) in [
        ("xy", [58., -23., 9.], [71., 23.], [29., 23.]),
        ("xz", [58., -10., -4.], [71., 47.], [29., 47.]),
        ("yz", [28., 20., -4.], [47., 71.], [23., 71.]),
    ] {
        let mut s = load(panel(plane));
        let before = s.scene();
        let glb = feta::glb::packed(&s.meshes()).unwrap();
        for (reverse, expected) in [(false, front), (true, back)] {
            let mut args = json!({"part":"Rail","ifRevision":1});
            if reverse {
                args["reverse"] = json!(true);
            }
            let out = run(&mut s, TOOL, args).unwrap();
            assert_eq!(out["revision"], 1);
            assert_eq!(out["part"], "Rail");
            assert_eq!(out["tiles"].as_array().unwrap().len(), 1);
            let [w, h] = pair(&out["pageSizeMm"]);
            close(w.min(h), 210.);
            close(w.max(h), 297.);
            assert_eq!(out["holes"].as_array().unwrap().len(), 1);
            let hole = &out["holes"][0];
            for (k, mm) in center_mm.into_iter().enumerate() {
                close(hole["centerM"][k].as_f64().unwrap() * 1000., mm);
            }
            for (actual, mm) in pair(&hole["sheetMm"]).into_iter().zip(expected) {
                close(actual, mm);
            }
            close(hole["diameterMm"].as_f64().unwrap(), 6.);
            let radius = hole["packedOpenRadiusMm"].as_f64().unwrap();
            assert!((radius - 3.).abs() <= 0.05);
            verify_pdf(&out);
            let mut probe = out["check"].clone();
            probe["glbBase64"] = json!(STANDARD.encode(&glb));
            let check = run(&mut Session::default(), "measure_surface_error", probe).unwrap();
            assert_eq!(check["pass"], true);
        }
        assert_eq!(s.revision, 1);
        assert_eq!(s.scene(), before);
        assert_eq!(feta::glb::packed(&s.meshes()).unwrap(), glb);
    }
}

#[test]
fn letter_tiles_cover_every_bore_including_the_centre() {
    let mut shape = panel("xy");
    shape["profile"] = json!({"type":"rectangle","size":[440,360]});
    let points = [[-204, -164], [204, -164], [-204, 164], [204, 164], [0, 0]];
    shape["holes"] = json!(points.map(|p| json!({"type":"circle","center":p,"radius":2.5})));
    let args = json!({"part":"Rail","paper":"Letter"});
    let out = run(&mut load(shape), TOOL, args).unwrap();
    verify_pdf(&out);
    let [w, h] = pair(&out["pageSizeMm"]);
    close(w.min(h), 215.9);
    close(w.max(h), 279.4);
    let tiles = out["tiles"].as_array().unwrap();
    assert!((4..=16).contains(&tiles.len()));
    let holes = out["holes"].as_array().unwrap();
    assert_eq!(holes.len(), points.len());
    for [u, v] in points {
        let (x, y) = (f64::from(u + 220), f64::from(v + 180));
        assert!(holes.iter().any(|hole| {
            let [a, b] = pair(&hole["sheetMm"]);
            (a - x).hypot(b - y) < 0.0001
        }));
        assert!(
            tiles.iter().any(|tile| {
                let [dx, dy] = pair(&tile["offsetMm"]);
                (5.0..w - 5.).contains(&(x + dx)) && (5.0..h - 5.).contains(&(y + dy))
            }),
            "uncovered mark at ({x},{y})"
        );
    }
}

#[test]
fn discoverable_read_only_and_rejects_unsafe_templates() {
    let mut s = load(panel("xy"));
    let query = json!({"query":"drill template","details":true,"limit":1});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    assert_eq!(hits["groups"]["spatial"][0]["readOnly"], true);
    let stale = json!({"part":"Rail","ifRevision":0});
    assert_eq!(
        run(&mut s, TOOL, stale).unwrap_err().code,
        "revision_conflict"
    );
    for args in [
        json!({"part":"rail"}),
        json!({"part":"Block"}),
        json!({"part":"Rail","paper":"A3"}),
    ] {
        assert!(run(&mut s, TOOL, args).is_err());
    }
    assert_eq!(s.revision, 1);
    let mut window = panel("xy");
    window["holes"].as_array_mut().unwrap().pop();
    let mut coarse = panel("xy");
    coarse["tolerance"] = json!(0.5);
    let mut long = panel("xy");
    long["profile"]["size"] = json!([6000, 70]);
    let mut dense = panel("xy");
    dense["holes"] = (0..33)
        .map(|i| {
            json!({"type":"circle","radius":1,
        "center":[-33+8*(i%11),-20+16*(i/11)]})
        })
        .collect();
    for shape in [window, coarse, long, dense] {
        let mut s = load(shape);
        assert!(run(&mut s, TOOL, json!({"part":"Rail"})).is_err());
        assert_eq!(s.revision, 1);
    }
}

#[path = "drill_template/printed.rs"]
mod printed;
