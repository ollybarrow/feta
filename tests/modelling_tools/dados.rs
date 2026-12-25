use super::{edit, part, run, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "scene_fit_dados";

fn divider() -> Value {
    // Shelves enter opposite faces by 6 mm and stop short of the panel ends.
    json!({"version":1,"name":"Divider","unit":"mm","parts":[
        {"name":"Panel","color":"#81522A","shape":{"type":"box","size":[24,160,90],"center":[0,0,0]}},
        {"name":"Upper","shape":{"type":"box","size":[60,10,50],"center":[36,20,8]}},
        {"name":"Lower","shape":{"type":"box","size":[60,10,50],"center":[-36,-20,8]}}
    ]})
}

fn request() -> Value {
    json!({"parts":["Panel"],"fromParts":["Upper","Lower"],"clearanceMm":0.2,"minWebMm":4})
}

#[test]
fn discover_fit_and_reopen_opposing_dados_with_shelves_locked() {
    let mut s = Session::default();
    let query = json!({"query":"dado joints","limit":1});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    for key in ["parts", "fromParts", "clearanceMm", "minWebMm"] {
        assert!(schema["tool"]["inputSchema"]["properties"]
            .get(key)
            .is_some());
    }
    run(&mut s, "load", json!({"scene":divider()})).unwrap();
    let original = s.scene();
    let preview = run(&mut s, TOOL, request()).unwrap();
    assert_eq!(preview["bakedParts"], json!([]));
    assert_eq!(
        part(&preview, "Panel")["shape"]["type"],
        "profile_extrusion"
    );
    assert_eq!(part(&preview, "Panel")["color"], "#81522A");
    let mut recipe = json!({"steps":[{"op":TOOL,"args":request()}],"lockParts":["Panel"]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    recipe["lockParts"] = json!(["Upper", "Lower"]);
    let mut job = json!({"ifRevision":0,"steps":[{"op":"model_recipe","args":recipe}]});
    assert!(run(&mut s, "transaction", job.clone()).is_err());
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
    job["ifRevision"] = json!(1);
    let result = run(&mut s, "transaction", job).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["changedParts"], json!(["Panel"]));
    assert_eq!(result["recipes"][0]["steps"][0]["dados"], preview["dados"]);
    assert_eq!(s.scene().parts[1..], original.parts[1..]);

    let report = run(&mut s, "inspect_geometry", json!({"parts":["Panel"]})).unwrap();
    let panel = &report["parts"][0];
    assert_eq!(panel["watertight"], true);
    assert_eq!(panel["topology"]["components"], 1);
    assert_eq!(panel["topology"]["inconsistent_edges"], 0);
    let volume = (24. * 160. - 2. * 6.2 * 10.4) * 90.;
    assert!((panel["volumeM3"].as_f64().unwrap() * 1e9 - volume).abs() < 30.);

    let glb = STANDARD.encode(feta::glb::packed(&s.meshes()).unwrap());
    let mut empty = Session::default();
    let cuts = preview["dados"].as_array().unwrap();
    assert_eq!(cuts.len(), 2);
    for (name, start, face) in [("Upper", 94.8, "+x"), ("Lower", 54.8, "-x")] {
        let cut = cuts.iter().find(|c| c["fromPart"] == name).unwrap();
        assert_eq!(cut["part"], "Panel");
        assert_eq!(cut["face"], face);
        assert_eq!(cut["axis"], "z");
        for (key, value) in [
            ("startMm", start),
            ("widthMm", 10.4),
            ("depthMm", 6.2),
            ("remainingMm", 17.8),
        ] {
            assert!((cut[key].as_f64().unwrap() - value).abs() < 0.01, "{cut}");
        }
        for key in ["nativeGapMm", "packedGapMm"] {
            assert!((0.2..=0.25).contains(&cut[key].as_f64().unwrap()), "{cut}");
        }
        let mut check = cut["check"].clone();
        check["glbBase64"] = json!(glb);
        let error = run(&mut empty, "measure_surface_error", check).unwrap();
        assert_eq!(error["pass"], true, "{error}");
    }
    // Independent probes on the floors and shoulders, including beyond the shelf ends.
    let mut probe = json!({"name":"Panel","unit":"mm","tolerance":0.05,"glbBase64":glb,
        "points":[[5.8,20,0],[9,14.8,42],[8,25.2,-40],[-5.8,-20,-42],[-9,-14.8,0],[-8,-25.2,39]]});
    let error = run(&mut empty, "measure_surface_error", probe.clone()).unwrap();
    assert_eq!(error["pass"], true, "{error}");
    // The entrances and both ends of each channel must be open.
    probe["points"] = json!([
        [12, 20, 0],
        [-12, -20, 0],
        [9, 20, 45],
        [9, 20, -45],
        [-9, -20, 45],
        [-9, -20, -45]
    ]);
    let voids = run(&mut empty, "measure_surface_error", probe).unwrap();
    assert_eq!(voids["delivered"]["outsideTolerance"], 6, "{voids}");
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), original);
}

#[test]
fn infer_the_run_on_all_three_axes_for_a_pair_of_sides() {
    let mut scene = divider();
    let mut other = scene["parts"][0].clone();
    other["name"] = json!("Right");
    other["shape"]["center"] = json!([72, 0, 0]);
    scene["parts"].as_array_mut().unwrap().push(other);
    scene["parts"][2]["shape"]["center"] = json!([36, -20, 8]);
    // Supply centimetres while the clearance and cut list remain in millimetres.
    scene["unit"] = json!("cm");
    for p in scene["parts"].as_array_mut().unwrap() {
        for field in ["size", "center"] {
            for coord in p["shape"][field].as_array_mut().unwrap() {
                *coord = json!(coord.as_f64().unwrap() / 10.);
            }
        }
    }
    for (axis, plane, normal) in [("z", "xy", "x"), ("x", "yz", "y"), ("y", "xz", "z")] {
        let args = json!({"parts":["Panel","Right"],"fromParts":["Upper","Lower"],
            "clearanceMm":0.2,"scene":scene});
        let reply = edit(TOOL, args);
        let mut fitted = Session::default();
        run(&mut fitted, "load", json!({"scene":reply["scene"]})).unwrap();
        let cuts = reply["dados"].as_array().unwrap();
        assert_eq!(cuts.len(), 4);
        for (name, sign) in [("Panel", "+"), ("Right", "-")] {
            assert_eq!(part(&reply, name)["shape"]["plane"], plane);
            for shelf in ["Upper", "Lower"] {
                let cut = cuts
                    .iter()
                    .find(|c| c["part"] == name && c["fromPart"] == shelf)
                    .unwrap();
                assert_eq!(cut["axis"], axis);
                assert!((cut["widthMm"].as_f64().unwrap() - 10.4).abs() < 0.01);
                assert_eq!(cut["face"], format!("{sign}{normal}"));
                let score =
                    run(&mut fitted, "measure_surface_error", cut["check"].clone()).unwrap();
                assert_eq!(score["pass"], true, "{score}");
            }
        }
        for p in scene["parts"].as_array_mut().unwrap() {
            for field in ["size", "center"] {
                p["shape"][field].as_array_mut().unwrap().rotate_right(1);
            }
        }
    }
}

#[test]
fn reject_ambiguous_entries_and_insufficient_material_before_any_edit() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":divider()})).unwrap();
    let before = s.scene();
    for (key, value) in [
        ("parts", json!([])),
        ("fromParts", json!(["Panel"])),
        ("fromParts", json!(["Upper", "Upper"])),
        ("fromParts", json!(["Upper", "Unknown"])),
        ("clearanceMm", json!(0.009)),
        ("clearanceMm", json!(10.1)),
        ("minWebMm", json!(18)),
    ] {
        let mut args = request();
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    for (key, value) in [
        ("size", [60, 10, 10]),    // ambiguous thickness
        ("size", [60, 70, 80]),    // parallel panel
        ("size", [60, 50, 10]),    // incompatible run
        ("center", [42, -20, 8]),  // touching only
        ("center", [0, -20, 8]),   // crosses both faces
        ("center", [36, -75, 8]),  // open shoulder
        ("center", [36, -71, 8]),  // width clears edge, web does not
        ("center", [36, 6, 8]),    // only 3.6 mm of web to upper slot
        ("center", [36, -20, 70]), // no shared run
    ] {
        let mut args = request();
        args["scene"] = divider();
        args["scene"]["parts"][2]["shape"][key] = json!(value);
        assert!(run(&mut s, TOOL, args).is_err(), "{key} {value:?}");
    }
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}
