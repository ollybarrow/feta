use super::{edit, part, run, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::f64::consts::PI;

const TOOL: &str = "scene_fit_pockets";

fn housing() -> Value {
    // The panel runs from Y=8 to Y=2. The glass is flush at Y=8 and
    // the rear insert projects 1 mm beyond the opposite face.
    json!({"version":1,"unit":"mm","name":"Instrument","parts":[
        {"name":"Panel","color":"#ABE4DD","shape":{"type":"profile_extrusion",
            "plane":"xz","origin":[2,8,-3],"distance":-6,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[64,38]},
            "holes":[{"type":"circle","center":[-12,0],"radius":2},
                     {"type":"circle","center":[14,0],"radius":1.5},
                     {"type":"circle","center":[1,13],"radius":1}]}},
        {"name":"Glass","shape":{"type":"box","center":[-10,7,-3],"size":[20,2,14]}},
        {"name":"Insert","shape":{"type":"box","center":[16,3,-3],"size":[12,4,10]}}
    ]})
}

fn request() -> Value {
    json!({"parts":["Panel"],"fromParts":["Glass","Insert"],"clearanceMm":0.25,"minFloorMm":2})
}

#[test]
fn fit_both_faces_in_one_revision_and_check_the_exported_sections() {
    let mut s = Session::default();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    for key in ["parts", "fromParts", "clearanceMm", "minFloorMm"] {
        assert!(schema["tool"]["inputSchema"]["properties"]
            .get(key)
            .is_some());
    }
    run(&mut s, "load", json!({"scene":housing()})).unwrap();
    let before = s.scene();
    let out = run(&mut s, TOOL, request()).unwrap();
    assert_eq!(s.scene(), before);
    assert_eq!(out["bakedParts"], json!(["Panel"]));
    assert_eq!(part(&out, "Panel")["shape"]["type"], "mesh");
    assert_eq!(part(&out, "Panel")["color"], "#ABE4DD");
    let mut recipe = json!({"lockParts":["Panel"],"steps":[{"op":TOOL,"args":request()}]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    recipe["lockParts"] = json!(["Glass", "Insert"]);
    let job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":recipe}]});
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["changedParts"], json!(["Panel"]));
    assert_eq!(s.scene().parts[1..], before.parts[1..]);
    assert_eq!(result["recipes"][0]["steps"][0]["pockets"], out["pockets"]);
    assert!(run(&mut s, "transaction", job).is_err());
    assert_eq!(s.revision, 2);
    let cuts = out["pockets"].as_array().unwrap();
    assert_eq!(cuts.len(), 2);
    for (name, depth) in [("Glass", 2.), ("Insert", 3.)] {
        let cut = cuts.iter().find(|c| c["fromPart"] == name).unwrap();
        assert!((cut["depthMm"].as_f64().unwrap() - depth).abs() < 0.001);
        assert!((cut["remainingMm"].as_f64().unwrap() + depth - 6.).abs() < 0.001);
        assert!((0.25..=0.30).contains(&cut["projectedGapMm"].as_f64().unwrap()));
        let check = run(&mut s, "measure_surface_error", cut["check"].clone()).unwrap();
        assert_eq!(check["pass"], true);
    }

    let report = run(&mut s, "inspect_geometry", json!({"parts":["Panel"]})).unwrap();
    let solid = &report["parts"][0];
    assert_eq!(solid["watertight"], true);
    assert_eq!(solid["topology"]["components"], 1);
    assert_eq!(solid["topology"]["inconsistent_edges"], 0);
    assert_eq!(solid["topology"]["inverted_shells"], 0);
    // Rounded offsets give A + perimeter * clearance + pi * clearance².
    // Each bore removes only the material left below its own recess.
    let area = |w: f64, h: f64| w * h + 0.5 * (w + h) + PI * 0.25 * 0.25;
    let expected = 64. * 38. * 6.
        - 2. * area(20., 14.)
        - 3. * area(12., 10.)
        - PI * (4. * 4. + 2.25 * 3. + 6.);
    assert!((solid["volumeM3"].as_f64().unwrap() * 1e9 - expected).abs() < 2.);

    let glb = STANDARD.encode(feta::glb::packed(&s.meshes()).unwrap());
    let mut empty = Session::default();
    let mut probe = json!({"name":"Panel","unit":"mm","tolerance":0.05,"glbBase64":glb,
        "points":[[-10,6,-8],[-20.25,7,-3],[-10,7,4.25],[-8,3,-3],
                  [19,5,-3],[22.25,3,-3],[16,3,-8.25],[17.5,7,-3],
                  [4,3,10],[4,7,10],[-16,2,-3],[19,8,-3]]});
    let check = run(&mut empty, "measure_surface_error", probe.clone()).unwrap();
    assert_eq!(check["pass"], true, "{check}");
    // Neither a leftover cap at an entrance nor a plugged floor is valid.
    probe["points"] = json!([
        [-16, 8, -3],
        [19, 2, -3],
        [-10, 6, -3],
        [16, 5, -3],
        [3, 8, 10]
    ]);
    let voids = run(&mut empty, "measure_surface_error", probe).unwrap();
    assert_eq!(voids["delivered"]["outsideTolerance"], 5, "{voids}");
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), before);
}

#[test]
fn a_keyed_insert_in_a_thin_box_retains_both_shoulders() {
    let args = json!({"parts":["Panel"],"fromParts":["Key"],"clearanceMm":0.25,
    "scene":{"version":1,"name":"Catch","unit":"mm","parts":[
        {"name":"Panel","shape":{"type":"box","center":[6,0,0],"size":[4,44,34]}},
        {"name":"Key","shape":{"type":"profile_extrusion","plane":"yz",
            "origin":[6,0,0],"distance":4,"tolerance":0.01,
            "profile":{"type":"polygon","points":[[-9,-4],[9,-4],[9,2],[3,2],
                [3,5],[-3,5],[-3,2],[-9,2]]}}}
    ]}});
    let proposal = edit(TOOL, args);
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
    let sections = json!({"name":"Panel","unit":"mm","tolerance":0.05,
        "points":[[7,-6,2.25],[7,6,2.25],[7,3.25,4],[7,-3.25,4],[7,0,5.25],
                  [6,0,0],[6,0,4],[8,6,4],[8,-6,4],[4,0,0]]});
    let check = run(&mut s, "measure_surface_error", sections).unwrap();
    assert_eq!(check["pass"], true, "{check}");
}

#[test]
fn invalid_seats_and_ambiguous_selections_leave_the_source_intact() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":housing()})).unwrap();
    let before = s.scene();
    for (field, value) in [
        ("parts", json!(["Panel", "Glass"])),
        ("fromParts", json!([])),
        ("fromParts", json!(["Missing"])),
        ("fromParts", json!(["Panel"])),
        ("fromParts", json!(["Glass", "Glass"])),
        ("clearanceMm", json!(-1)),
        ("minFloorMm", json!(-1)),
        ("minFloorMm", json!(3.5)), // Only the second recess is too deep.
    ] {
        let mut args = request();
        args[field] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{field}");
    }
    for (center, size) in [
        ([-10, 5, -3], [20, 2, 14]), // Wholly buried
        ([-10, 9, -3], [20, 2, 14]), // Contact without overlap
        ([-10, 5, -3], [20, 8, 14]), // Through
        ([-10, 7, -3], [2, 2, 2]),   // Inside an existing bore
        ([0, 7, -3], [20, 2, 14]),   // Cuts across a bore
        ([-25, 7, -3], [20, 2, 14]), // Crosses an outer edge
        ([16, 7, -3], [18, 2, 14]),  // Overlapping projected recesses
    ] {
        let mut args = request();
        args["scene"] = housing();
        args["scene"]["parts"][1]["shape"] = json!({"type":"box","center":center,"size":size});
        assert!(run(&mut s, TOOL, args).is_err(), "{center:?}");
    }
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn eight_independent_inserts_fit_but_a_ninth_cannot_be_silently_ignored() {
    let mut parts = vec![json!({"name":"Panel","shape":{"type":"box","size":[120,24,6]}})];
    let mut names = vec![];
    for i in 0..9 {
        let name = format!("Tile {i}");
        let x = 12 * (i - 4);
        parts.push(json!({"name":name,"shape":{"type":"box","size":[6,10,2],"center":[x,0,2]}}));
        names.push(name);
    }
    let mut s = Session::default();
    let mut args = json!({"parts":["Panel"],"fromParts":names,"clearanceMm":0.25,
        "scene":{"unit":"mm","name":"Tiles","version":1,"parts":parts}});
    assert!(run(&mut s, TOOL, args.clone()).is_err());
    args["fromParts"].as_array_mut().unwrap().pop();
    args["scene"]["parts"].as_array_mut().unwrap().pop();
    let out = run(&mut s, TOOL, args).unwrap();
    assert_eq!(out["pockets"].as_array().unwrap().len(), 8);
    run(&mut s, "load", json!({"scene":out["scene"]})).unwrap();
    let points: Vec<_> = (-4..4).map(|i| [12 * i, 0, 1]).collect();
    let probe = json!({"name":"Panel","unit":"mm","tolerance":0.05,"points":points});
    let check = run(&mut s, "measure_surface_error", probe).unwrap();
    assert_eq!(check["pass"], true, "{check}");
}

#[test]
fn a_stem_over_a_bore_cannot_support_the_insert() {
    for x in [-10, -5] {
        let mut scene = housing();
        let stem = json!({"name":"Stem","shape":{"type":"box","center":[x,5,-3],"size":[2,2,2]}});
        scene["parts"].as_array_mut().unwrap().push(stem);
        let join = json!({"scene":scene,"parts":["Glass","Stem"],"name":"Key"});
        let key = edit("scene_join", join);
        let args =
            json!({"scene":key["scene"],"parts":["Panel"],"fromParts":["Key"],"clearanceMm":0.25});
        let result = run(&mut Session::default(), TOOL, args);
        assert_eq!(result.is_ok(), x == -5, "stem at {x}");
    }
}
