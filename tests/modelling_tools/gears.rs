#[path = "gears/measure.rs"]
mod measure;
use super::{run, Session};
use feta::model::Mesh;
use measure::wheel;
use serde_json::{json, Value};

const TOOL: &str = "scene_fit_gears";

fn pins() -> Value {
    // Reversed scene order. The common Y span is [-4, 5] mm and the two
    // axes are at XZ = (7, 25) and (37, 65), exactly 50 mm apart.
    json!({"version":1,"unit":"mm","name":"Winch","parts":[
        {"name":"Output pin","shape":{"type":"profile_extrusion","plane":"xz",
            "origin":[32,-7,67],"distance":12,"tolerance":0.01,
            "profile":{"type":"circle","center":[5,-2],"radius":4}}},
        {"name":"Drive pin","shape":{"type":"profile_extrusion","plane":"xz",
            "origin":[10,8,20],"distance":-12,"tolerance":0.01,
            "profile":{"type":"circle","center":[-3,5],"radius":3}}}
    ]})
}

fn request() -> Value {
    json!({"parts":["Drive pin","Output pin"],"names":["Driver","Follower"],
        "driverTeeth":21,"drivenTeeth":29,"faceWidthMm":6,
        "boreClearanceMm":0.2,"backlashMm":0.2})
}

fn reopen(s: &Session) -> Vec<Mesh> {
    let bytes = feta::glb::packed(&s.meshes()).unwrap();
    feta::inspect::import::glb(&bytes).unwrap().meshes
}

#[test]
fn mesh_odd_tooth_counts_on_offset_pins_and_revise_without_moving_the_pins() {
    let mut s = Session::default();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    for key in request().as_object().unwrap().keys() {
        assert!(schema["tool"]["inputSchema"]["properties"]
            .get(key)
            .is_some());
    }
    run(&mut s, "load", json!({"scene":pins()})).unwrap();
    let original = s.scene();
    let before = reopen(&s);
    let mut proposal = run(&mut s, TOOL, request()).unwrap();
    assert_eq!(original, s.scene());
    assert_eq!(s.revision, 1);
    assert_eq!(proposal["bakedParts"], json!([]));
    let gears = &proposal["gears"];
    assert_eq!(gears["sampleCount"], 17);
    assert!((gears["moduleMm"].as_f64().unwrap() - 2.).abs() < 1e-8);
    assert!((gears["ratio"].as_f64().unwrap() + 21. / 29.).abs() < 1e-8);
    assert_eq!(
        gears["motion"]["joints"][1]["drive"]["ratio"],
        gears["ratio"]
    );
    for key in ["nativeGapMm", "packedGapMm"] {
        assert!(
            (0.05..=0.12).contains(&gears[key].as_f64().unwrap()),
            "{key}"
        );
    }
    for (i, axle) in ["Drive pin", "Output pin"].iter().enumerate() {
        let gear = &gears["wheels"][i];
        assert_eq!(gear["axle"], *axle);
        for key in ["nativeBoreGapMm", "packedBoreGapMm"] {
            assert!((0.2..=0.25).contains(&gear[key].as_f64().unwrap()), "{key}");
        }
        assert_eq!(
            proposal["scene"]["parts"][2 + i]["shape"]["type"],
            "profile_extrusion"
        );
    }
    let driver = &mut proposal["scene"]["parts"][2];
    driver["color"] = json!("#AB4321");
    driver["material"] = json!({"metallic":0.7});
    run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
    let initial = reopen(&s);
    wheel(&initial[2], [7., 25.], 3.2, 23.);
    wheel(&initial[3], [37., 65.], 4.2, 31.);
    let approved = s.scene();
    assert!(run(&mut s, TOOL, request()).is_err());
    let mut args = request();
    args["replace"] = json!(true);
    args["driverTeeth"] = json!(20);
    args["drivenTeeth"] = json!(30);
    let recipe = json!({"lockParts":["Output pin","Drive pin"],"steps":[{"op":TOOL,"args":args}]});
    let job = json!({"ifRevision":2,"steps":[{"op":"model_recipe","args":recipe}]});
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["changedParts"], json!(["Driver", "Follower"]));
    let revised = &result["recipes"][0]["steps"][0]["gears"];
    assert_eq!(revised["wheels"][0]["teeth"], 20);
    assert_eq!(revised["wheels"][1]["teeth"], 30);
    assert!(run(&mut s, "transaction", job).is_err());
    let parts = s.scene().parts;
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[..2], original.parts);
    assert_eq!(parts[2].color, approved.parts[2].color);
    assert_eq!(parts[2].material, approved.parts[2].material);
    let after = reopen(&s);
    assert_eq!(before[0].positions, after[0].positions);
    assert_eq!(before[1].positions, after[1].positions);
    wheel(&after[2], [7., 25.], 3.2, 22.);
    wheel(&after[3], [37., 65.], 4.2, 32.);
}

#[test]
fn reject_ambiguous_or_impossible_fits_before_any_edit() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":pins()})).unwrap();
    let before = s.scene();
    for (key, value) in [
        ("parts", json!(["Drive pin", "Drive pin"])),
        ("names", json!(["Driver", "Driver"])),
        ("names", json!(["Output pin", "Follower"])),
        ("replace", json!(true)),
        ("driverTeeth", json!(17)),
        ("drivenTeeth", json!(65)),
        ("driverTeeth", json!(21.5)),
        ("faceWidthMm", json!(10)),
        ("boreClearanceMm", json!(-0.2)),
        ("backlashMm", json!(1.1)),
    ] {
        let mut args = request();
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    for (key, value) in [
        ("plane", json!("yz")),
        ("origin", json!([32, 12, 67])),
        ("origin", json!([2, -7, 27])),
        (
            "holes",
            json!([{"type":"circle","center":[5,-2],"radius":2}]),
        ),
        (
            "profile",
            json!({"type":"circle","radius":34,"center":[5,-2]}),
        ),
    ] {
        let mut args = request();
        args["scene"] = pins();
        args["scene"]["parts"][0]["shape"][key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), before);
}
