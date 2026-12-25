use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

const TOOL: &str = "panel_cut_sheet";
type Point = [f64; 2];

fn fixture() -> Session {
    let scene = json!({"version":1,"name":"Housing","unit":"mm","parts":[
        {"name":"Lid","shape":{"type":"profile_extrusion","plane":"xz",
            "origin":[20,4,-2],"distance":-3,"tolerance":0.01,
            "profile":{"type":"rectangle","center":[8,-3],"size":[80,40]},
            "holes":[{"type":"rectangle","center":[27,5],"size":[12,6]}]}},
        {"name":"Side","shape":{"type":"box","size":[3,20,80],"center":[100,0,0]}},
        {"name":"Tab","shape":{"type":"profile_extrusion","distance":3,"tolerance":0.01,
            "profile":{"type":"polygon","points":[[0,0],[40,0],[40,10],[15,10],[15,30],[0,30]]}}},
        {"name":"Thick","shape":{"type":"box","size":[60,50,4]}},
        {"name":"Bar","shape":{"type":"box","size":[30,3,3]}},
        {"name":"Knob","shape":{"type":"ellipsoid","radii":[10,10,2]}}
    ]});
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    s
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.0001, "{a} vs {b}");
}

fn point(value: &Value) -> Point {
    serde_json::from_value(value.clone()).unwrap()
}

fn check(actual: Point, [x, y]: Point) {
    close(actual[0], x);
    close(actual[1], y);
}

// Read the delivered geometry independently of the placement report.
fn paths(out: &Value, holes: usize) -> Vec<Vec<Point>> {
    assert_eq!(out["mimeType"], "image/vnd.dxf");
    let bytes = STANDARD
        .decode(out["dataBase64"].as_str().unwrap())
        .unwrap();
    assert_eq!(out["bytes"], bytes.len());
    let lines = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>();
    let (pairs, extra) = lines.as_chunks::<2>();
    assert!(extra.is_empty());
    assert!(pairs
        .windows(2)
        .any(|p| p == [["9", "$INSUNITS"], ["70", "4"]]));
    let mut paths = vec![];
    for (i, pair) in pairs.iter().enumerate() {
        if *pair != ["0", "LWPOLYLINE"] {
            continue;
        }
        let entity = pairs[i + 1..].iter().take_while(|p| p[0] != "0");
        let field = |code: &str| entity.clone().find(|p| p[0] == code).unwrap()[1];
        let inner = paths.len() < holes;
        assert_eq!(field("8"), if inner { "CUT_INNER" } else { "CUT_OUTER" });
        assert_eq!(field("70"), "1");
        let axis = |code: &str| {
            entity
                .clone()
                .filter(|p| p[0] == code)
                .map(|p| p[1].parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        };
        let (x, y) = (axis("10"), axis("20"));
        assert_eq!(x.len(), y.len());
        assert_eq!(x.len(), field("90").parse::<usize>().unwrap());
        paths.push(x.into_iter().zip(y).map(|(x, y)| [x, y]).collect());
    }
    assert_eq!(out["contourCount"], paths.len());
    paths
}

#[test]
fn rotated_cutout_and_two_vertical_planes_share_one_sheet() {
    let mut s = fixture();
    let before = s.scene();
    let packed = feta::glb::packed(&s.meshes()).unwrap();
    let mut args = json!({"parts":["Side","Lid"],"sheetMm":[73.01,90.01],"ifRevision":1});
    // 80 mm cannot fit across this stock with the default grain direction.
    assert!(run(&mut s, TOOL, args.clone()).is_err());
    args["allowRotate"] = json!(true);
    let out = run(&mut s, TOOL, args.clone()).unwrap();
    assert_eq!(out["revision"], 1);
    close(out["thicknessMm"].as_f64().unwrap(), 3.);
    close(
        out["utilization"].as_f64().unwrap(),
        (40. * 80. + 20. * 80. - 12. * 6.) / (73.01 * 90.01),
    );
    assert!(out["maxErrorMm"].as_f64().unwrap() <= 0.05);
    let pieces = out["placements"].as_array().unwrap();
    assert_eq!(pieces.len(), 2);
    let locate = |name: &str| pieces.iter().find(|p| p["part"] == name).unwrap();
    let lid = locate("Lid");
    let side = locate("Side");
    assert_eq!(lid["plane"], "xz");
    assert_eq!(side["plane"], "yz");
    assert_eq!(lid["rotationDeg"], 90);
    assert_eq!(side["rotationDeg"], 0);
    assert_eq!(lid["holes"], 1);
    check(point(&lid["sourceMinMm"]), [-12., -25.]);
    check(point(&lid["sizeMm"]), [40., 80.]);
    check(point(&side["sizeMm"]), [20., 80.]);
    let [x, y] = point(&lid["originMm"]);
    let [a, b] = point(&side["originMm"]);
    assert!(x.min(a) >= 5. && (x + 40.).max(a + 20.) <= 68.01);
    assert!(y.min(b) >= 5. && y.max(b) <= 5.01);
    assert!(a - x >= 42.9999 || x - a >= 22.9999);
    let contours = paths(&out, 1);
    assert_eq!(contours.len(), 3);
    // Both outside contours follow the opening in placement order.
    assert_eq!(pieces[0]["part"], "Side");
    // The window spans [53,65] by [25,31] from the lower left before rotation.
    for (ring, [u, v, w, h]) in contours.iter().zip([
        [x + 9., y + 53., 6., 12.],
        [a, b, 20., 80.],
        [x, y, 40., 80.],
    ]) {
        assert_eq!(ring.len(), 4);
        for (p, q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            assert!(p[0] == q[0] || p[1] == q[1], "diagonal in rectangle");
        }
        for [cx, cy] in [[u, v], [u + w, v], [u + w, v + h], [u, v + h]] {
            assert!(ring.iter().any(|p| (p[0] - cx).hypot(p[1] - cy) < 0.0001));
        }
    }
    assert_eq!(run(&mut s, TOOL, args).unwrap(), out);
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), before);
    assert_eq!(feta::glb::packed(&s.meshes()).unwrap(), packed);
}

#[test]
fn retains_concavity_and_subtracts_the_notch_from_stock_usage() {
    let args = json!({"parts":["Tab"],"sheetMm":[50,40],"marginMm":2});
    let out = run(&mut fixture(), TOOL, args).unwrap();
    close(out["utilization"].as_f64().unwrap(), 700. / 2000.);
    let rings = paths(&out, 0);
    assert_eq!(rings.len(), 1);
    assert_eq!(rings[0].len(), 6);
    assert!(rings[0]
        .iter()
        .any(|p| (p[0] - 17.).hypot(p[1] - 12.) < 0.0001));
}

#[test]
fn discovery_revision_and_incompatible_stock_guards() {
    let mut s = fixture();
    let query = json!({"query":"cut sheet","details":true,"limit":1});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    assert_eq!(hits["groups"]["spatial"][0]["readOnly"], true);
    let stale = json!({"parts":["Lid"],"sheetMm":[150,100],"ifRevision":0});
    assert_eq!(
        run(&mut s, TOOL, stale).unwrap_err().code,
        "revision_conflict"
    );
    for parts in [
        json!([]),
        json!(["lid"]),
        json!(["Lid", "Lid"]),
        json!(["Lid", "Thick"]),
        json!(["Bar"]),
        json!(["Knob"]),
    ] {
        assert!(
            run(&mut s, TOOL, json!({"parts":parts,"sheetMm":[300,300]})).is_err(),
            "{parts}"
        );
    }
    for args in [
        json!({"parts":["Side","Lid"],"sheetMm":[72.9,90.01],"allowRotate":true}),
        json!({"parts":["Lid"],"sheetMm":[150,100],"gapMm":-1}),
        json!({"parts":["Lid"],"sheetMm":[150,100],"marginMm":-1}),
    ] {
        assert!(run(&mut s, TOOL, args).is_err());
    }
    assert_eq!(s.revision, 1);
}

#[path = "panel_cut_sheet/accuracy.rs"]
mod accuracy;
