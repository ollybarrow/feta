use super::{run, Session};
use feta::model::Mesh;
use serde_json::{json, Value};

const TOOL: &str = "scene_fit_shelf_pins";

fn fixture(side: usize) -> Session {
    // Shelf ends are inset and off centre. The holes must follow the shelves.
    let plank = |name: &str, mut size: [i32; 3], mut center: [i32; 3]| {
        size.swap(0, side);
        center.swap(0, side);
        json!({"name":name,"shape":{"type":"box","size":size,"center":center}})
    };
    let mut s = Session::default();
    let scene = json!({"version":1,"unit":"mm","name":"Adjustable","parts":[
        plank("Left", [18,284,222], [-117,142,0]),
        plank("Right", [18,284,222], [117,142,0]),
        plank("Lower", [214,16,164], [0,90,7]),
        plank("Upper", [214,16,164], [0,205,7])
    ]});
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    s
}

fn request() -> Value {
    json!({"parts":["Left","Right"],"fromParts":["Lower","Upper"],"prefix":"Peg",
           "pinDiameterMm":5,"clearanceMm":0.1,"depthMm":10,"projectionMm":10,
           "insetMm":37,"offsetsMm":[-32,0,32],"minWebMm":3})
}

fn vertex(mesh: &Mesh, i: u32, side: usize) -> [f64; 3] {
    let mut p = mesh.positions[i as usize].map(|x| f64::from(x) * 1000.);
    p.swap(0, side);
    p
}

// Sum signed floor areas in the reopened GLB. A through hole, an inverted
// floor and a recess on the outer face must all fail this check.
fn floor_area(panel: &Mesh, side: usize, face: f64, y: f64, z: f64) -> f64 {
    let mut area = 0.;
    for tri in panel.indices.as_chunks::<3>().0 {
        let p = tri.map(|i| vertex(panel, i, side));
        if p.iter()
            .all(|[a, b, c]| (a - face).abs() < 0.01 && (b - y).hypot(c - z) < 2.65)
        {
            let [[_, a, b], [_, c, d], [_, e, f]] = p;
            area += ((c - a) * (f - b) - (d - b) * (e - a)) / 2.;
        }
    }
    if side == 0 {
        area
    } else {
        -area
    }
}

fn check_export(s: &Session, side: usize, move_mm: f64) {
    let data = feta::glb::packed(&s.meshes()).unwrap();
    let model = feta::inspect::import::glb(&data).unwrap();
    let find = |name: &str| model.meshes.iter().find(|m| m.name == name).unwrap();
    assert_eq!(model.meshes.len(), 12);
    let mut id = 0;
    for (shelf, base, shift) in [("Lower", 79.5, move_mm), ("Upper", 194.5, 0.)] {
        let shelf = find(shelf);
        let underside = shelf
            .indices
            .iter()
            .map(|&i| vertex(shelf, i, side)[1])
            .fold(f64::INFINITY, f64::min);
        assert!((underside - base - shift - 2.5).abs() < 0.025);
        for (name, sign) in [("Left", -1.), ("Right", 1.)] {
            for z in [-38., 52.] {
                for delta in [-32., 0., 32.] {
                    let area = floor_area(find(name), side, sign * 118., base + delta, z);
                    assert!(
                        (area + sign * std::f64::consts::PI * 2.6 * 2.6).abs() < 0.75,
                        "{area}"
                    );
                }
                id += 1;
                let pin = find(&format!("Peg {id}"));
                let mut top = f64::NEG_INFINITY;
                let mut lo = f64::INFINITY;
                let mut hi = f64::NEG_INFINITY;
                let mut radius = 0_f64;
                for &i in &pin.indices {
                    let [a, b, c] = vertex(pin, i, side);
                    top = top.max(b);
                    lo = lo.min(sign * a);
                    hi = hi.max(sign * a);
                    radius = radius.max((b - base - shift).hypot(c - z));
                }
                assert!((lo - 98.).abs() < 0.01 && (hi - 118.).abs() < 0.01);
                assert!((radius - 2.5).abs() < 0.01);
                assert!((top - underside).abs() < 0.025);
            }
        }
    }
}

#[test]
fn fit_on_both_panel_axes_and_move_one_shelf_without_recutting() {
    for side in [0, 2] {
        let mut s = fixture(side);
        let before = s.scene();
        let plan = json!({"steps":[{"op":TOOL,"args":request()}],"lockParts":["Lower","Upper"]});
        let job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":plan}]});
        let fitted = run(&mut s, "transaction", job).unwrap();
        assert_eq!(fitted["committed"], true);
        let info = &fitted["recipes"][0]["steps"][0];
        let bores = info["shelfPins"]["bores"].as_array().unwrap();
        assert_eq!(bores.len(), 24);
        assert_eq!(bores.iter().filter(|b| b["pin"].is_string()).count(), 8);
        let first = bores.iter().find(|b| b["pin"] == "Peg 1").unwrap();
        assert_eq!(first["panel"], "Left");
        assert_eq!(first["shelf"], "Lower");
        for (field, x) in [("centerMm", -108.), ("floorMm", -118.)] {
            let mut p: [f64; 3] = serde_json::from_value(first[field].clone()).unwrap();
            p.swap(0, side);
            for (v, w) in p.into_iter().zip([x, 79.5, -38.]) {
                assert!((v - w).abs() < 0.001);
            }
        }
        let installed = s.scene();
        assert_eq!(installed.parts[2..4], before.parts[2..]);
        check_export(&s, side, 0.);
        let actions = info["shelfPins"]["adjustments"].as_array().unwrap();
        assert_eq!(actions.len(), 4);
        let up = actions
            .iter()
            .find(|a| a["shelf"] == "Lower" && a["offsetMm"] == 32.0)
            .unwrap();
        let move_one = json!({"steps":[up["step"]],
            "lockParts":["Left","Right","Upper","Peg 5","Peg 6","Peg 7","Peg 8"]});
        let job = json!({"ifRevision":2,"steps":[{"op":"model_recipe","args":move_one}]});
        let moved = run(&mut s, "transaction", job).unwrap();
        assert_eq!(moved["committed"], true);
        assert_eq!(s.scene().parts[..2], installed.parts[..2]);
        check_export(&s, side, 32.);
    }
}

#[test]
fn refuse_bad_stock_or_unusable_settings_without_mutation() {
    let mut s = fixture(0);
    let before = s.scene();
    for (field, bad) in [
        ("parts", json!(["Left", "Lower"])),
        ("parts", json!(["Left", "Left"])),
        ("fromParts", json!(["Upper", "Upper"])),
        ("depthMm", json!(16)),
        ("projectionMm", json!(0.5)),
        ("pinDiameterMm", json!(0)),
        ("insetMm", json!(82)),
        ("clearanceMm", json!(-0.1)),
        ("offsetsMm", json!([-32, 32])),
        ("offsetsMm", json!([0, 32, 32])),
        ("offsetsMm", json!([0, 4])),
        // The upper shelf fits, but not the raised lower shelf and lowered upper shelf together.
        ("offsetsMm", json!([-50, 0, 50])),
        ("offsetsMm", json!([-100, 0])),
    ] {
        let mut args = request();
        args[field] = bad;
        assert!(run(&mut s, TOOL, args).is_err(), "{field}");
    }
    let mut stale = request();
    stale["ifRevision"] = json!(0);
    assert_eq!(
        run(&mut s, TOOL, stale).unwrap_err().code,
        "revision_conflict"
    );
    let recipe = json!({"lockParts":["Right"],"steps":[{"op":TOOL,"args":request()}]});
    assert!(run(&mut s, "model_recipe", recipe).is_err());
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), before);
}

#[test]
fn refuse_a_spare_level_blocked_by_a_fixed_part() {
    for (center, reason) in [
        ([0., 0.122, 0.], "blocked shelf position"),
        ([-0.113, 0.1115, -0.038], "drill path blocked"),
    ] {
        let mut s = fixture(0);
        let fitting = json!({"name":"Fitting","shape":{"type":"box",
            "center":center,"size":[0.003,0.003,0.003]}});
        run(&mut s, "put", json!({"part":fitting})).unwrap();
        let mut args = request();
        args["ifRevision"] = json!(2);
        let failure = run(&mut s, TOOL, args).unwrap_err();
        assert!(failure.message.contains(reason), "{}", failure.message);
        assert_eq!(s.revision, 2);
    }
}
