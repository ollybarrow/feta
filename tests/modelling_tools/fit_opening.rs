use super::{edit, part, run, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "scene_fit_opening";

fn display() -> Value {
    json!({"version":1,"unit":"mm","name":"Keyed inlet","parts":[
        {"name":"Panel","color":"#ABE4DD","shape":{"type":"profile_extrusion",
            "plane":"yz","origin":[7,10,-8],"distance":-4,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[56,48],"radius":4},
            "holes":[{"type":"circle","center":[0,12],"radius":2}]}},
        {"name":"Port","shape":{"type":"profile_extrusion",
            "plane":"yz","origin":[0,7,-9],"distance":11,"tolerance":0.01,
            "profile":{"type":"polygon","points":[[-9,-4],[9,-4],[9,2],[3,2],
                [3,4],[-3,4],[-3,2],[-9,2]]}}}
    ]})
}

fn request() -> Value {
    json!({"parts":["Panel"],"fromPart":"Port","clearanceMm":0.25})
}

#[test]
fn keyed_inlet_preserves_the_other_cut_and_checks_both_shoulders_on_export() {
    let mut s = Session::default();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    for key in ["parts", "fromPart", "clearanceMm"] {
        assert!(schema["tool"]["inputSchema"]["properties"]
            .get(key)
            .is_some());
    }
    run(&mut s, "load", json!({"scene":display()})).unwrap();
    let original = s.scene();
    let proposal = run(&mut s, TOOL, request()).unwrap();
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
    assert_eq!(proposal["bakedParts"], json!([]));
    let info = &proposal["opening"];
    assert_eq!(info["part"], "Panel");
    assert_eq!(info["fromPart"], "Port");
    assert_eq!(info["clearanceMm"], 0.25);
    for key in ["nativeGapMm", "packedGapMm"] {
        assert!(
            (0.25..=0.30).contains(&info[key].as_f64().unwrap()),
            "{info}"
        );
    }
    let mut restored = proposal["scene"].clone();
    let cut = restored["parts"][0]["shape"]["holes"]
        .as_array_mut()
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(cut["type"], "polygon");
    assert_eq!(info["vertices"], cut["points"].as_array().unwrap().len());
    assert_eq!(restored, json!(original));

    let mut recipe = json!({"steps":[{"op":TOOL,"args":request()}],"lockParts":["Panel"]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    recipe["lockParts"] = json!(["Port"]);
    let job = json!({"steps":[{"op":"model_recipe","args":recipe}],"ifRevision":1});
    let commit = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(commit["committed"], true);
    assert_eq!(commit["changedParts"], json!(["Panel"]));
    assert_eq!(&commit["recipes"][0]["steps"][0]["opening"], info);
    assert!(run(&mut s, "transaction", job).is_err());
    assert_eq!(s.revision, 2);
    assert_eq!(json!(s.scene()), proposal["scene"]);
    let replay = run(&mut s, "measure_surface_error", info["check"].clone()).unwrap();
    assert_eq!(replay["pass"], true);

    let mut empty = Session::default();
    let glb = STANDARD.encode(feta::glb::packed(&s.meshes()).unwrap());
    let pair = json!({"a":"Panel","b":"Port","glbBase64":glb});
    let gap = run(&mut empty, "measure_between", pair).unwrap();
    let mm = gap["distance"].as_f64().unwrap() * 1000.;
    assert!((0.25..=0.30).contains(&mm));
    assert!((mm - info["packedGapMm"].as_f64().unwrap()).abs() < 0.001);
    // A bounding rectangle would pass the minimum-gap test but miss both shoulders.
    let samples = json!({"name":"Panel","unit":"mm","tolerance":0.05,"glbBase64":glb,
        "points":[[3.5,1,-6.75],[5,13,-6.75],[6.5,3.75,-6],[5,10.25,-6],
                  [5,7,-4.75],[5,7,-13.25],[5,-2.25,-10],[5,12,4]]});
    let check = run(&mut empty, "measure_surface_error", samples).unwrap();
    assert_eq!(check["pass"], true, "{check}");
}

#[test]
fn project_the_whole_sloping_mesh_for_straight_insertion_through_a_box() {
    // The two caps have disjoint projections. The side walls connect them.
    let scene = json!({"version":1,"unit":"mm","name":"Offset plug","parts":[
        {"name":"Panel","shape":{"type":"box","size":[42,4,32],"center":[3,10,-8]}},
        {"name":"Port","shape":{"type":"mesh","positions":[
            [-6,5,-11],[-2,5,-11],[-2,5,-5],[-6,5,-5],
            [0,15,-11],[4,15,-11],[4,15,-5],[0,15,-5]],
            "indices":[0,1,2,0,2,3,4,6,5,4,7,6,0,4,1,1,4,5,1,5,2,2,5,6,
                2,6,3,3,6,7,3,7,0,0,7,4]}}
    ]});
    let mut args = request();
    args["scene"] = scene;
    let out = edit(TOOL, args);
    let shape = &part(&out, "Panel")["shape"];
    assert_eq!(shape["type"], "profile_extrusion");
    assert_eq!(shape["plane"], "xz");
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":out["scene"]})).unwrap();
    let probe = json!({"name":"Panel","unit":"mm","tolerance":0.05,
        "points":[[-6.25,10,-8],[4.25,10,-8],[-1,10,-11.25],[-1,10,-4.75],
                  [3,8,0],[3,12,0],[-18,10,-8],[24,10,-8]]});
    let check = run(&mut s, "measure_surface_error", probe).unwrap();
    assert_eq!(check["pass"], true, "{check}");
}

#[test]
fn reject_ambiguous_or_impossible_openings_without_mutation() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":display()})).unwrap();
    let original = s.scene();
    for (field, value) in [
        ("parts", json!(["Panel", "Port"])),
        ("fromPart", json!("Panel")),
        ("fromPart", json!("Missing")),
        ("clearanceMm", json!(0)),
        ("clearanceMm", json!(-1)),
        ("clearanceMm", json!(100)),
    ] {
        let mut args = request();
        args[field] = value;
        assert!(run(&mut s, TOOL, args).is_err());
    }
    for field in ["parts", "fromPart", "clearanceMm"] {
        let mut args = request();
        args.as_object_mut().unwrap().remove(field);
        assert!(run(&mut s, TOOL, args).is_err());
    }
    for origin in [
        [5, 7, -9],  // Extends only halfway through.
        [0, 7, 4],   // Covers the previous cut.
        [0, 35, -9], // Crosses the panel edge.
    ] {
        let mut args = request();
        args["scene"] = display();
        args["scene"]["parts"][1]["shape"]["origin"] = json!(origin);
        assert!(run(&mut s, TOOL, args).is_err());
    }
    let mut args = request();
    args["scene"] = display();
    args["scene"]["parts"][0]["shape"] = json!({"type":"box","center":[5,7,-9],"size":[32,32,32]});
    args["scene"]["parts"][1]["shape"]["origin"] = json!([-15, 7, -9]);
    args["scene"]["parts"][1]["shape"]["distance"] = json!(40);
    assert!(run(&mut s, TOOL, args).is_err());
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
}

#[test]
fn a_round_sleeve_cuts_one_exterior_without_a_floating_island() {
    let mut args = request();
    args["scene"] = display();
    let shape = &mut args["scene"]["parts"][1]["shape"];
    shape["profile"] = json!({"type":"circle","radius":5});
    shape["holes"] = json!([{"type":"circle","radius":2}]);
    let out = edit(TOOL, args);
    let holes = part(&out, "Panel")["shape"]["holes"].as_array().unwrap();
    assert_eq!(holes.len(), 2);
    assert_eq!(holes[0]["type"], "circle");
    for point in holes[1]["points"].as_array().unwrap() {
        let dy = point[0].as_f64().unwrap() * 1000. + 3.;
        let dz = point[1].as_f64().unwrap() * 1000. + 1.;
        assert!((dy.hypot(dz) - 5.25).abs() < 0.02);
    }
}

#[test]
fn separate_silhouettes_cannot_silently_cut_the_material_between_them() {
    let mut scene = display();
    scene["parts"][1]["shape"] = json!({"type":"mesh",
        "positions":[[0,0,-8],[10,2,-8],[0,0,-6],[0,10,-8],[10,12,-8],[0,10,-6]],
        "indices":[0,1,2,3,4,5]});
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let err = run(&mut s, TOOL, request()).unwrap_err();
    assert!(err.message.contains("single connected"), "{err:?}");
    assert_eq!(s.revision, 1);
}
