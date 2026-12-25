use super::{run, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "scene_fit_keyholes";

fn fixture(side: bool) -> Value {
    // Change mounting face, normal sign and extrusion direction together.
    let xyz = |x: f64, y: f64, z: f64| if side { [-z, y, x] } else { [x, y, z] };
    let screw = |name: &str, x: f64, r: f64| {
        json!({"name":name,"shape":{"type":"lathe",
        "origin":xyz(x,17.,11.5),"axis":xyz(0.,0.,-1.),"segments":96,
        "profile":[[-3,0],[-3,r],[0,r],[0,2],[10,2],[10,0]]}})
    };
    let back = if side {
        json!({"type":"box","center":[-9.5,5,10],"size":[3,70,120]})
    } else {
        json!({"type":"profile_extrusion","plane":"xy","origin":[10,5,11],"distance":-3,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[120,70],"radius":3},
            "holes":[{"type":"circle","center":[0,-20],"radius":2}]})
    };
    json!({"version":1,"name":"Meter","unit":"mm","parts":[
        {"name":"Back","color":"#339955","shape":back},
        {"name":"Case","shape":{"type":"box","center":xyz(10.,5.,15.),"size":[6,12,6]}},
        screw("Right",40.,5.),screw("Left",-20.,4.5)
    ]})
}

fn request() -> Value {
    json!({"parts":["Back"],"fromParts":["Left","Right"],"carry":["Case"],
        "dropMm":14,"clearanceMm":0.2,"minOverlapMm":1.5})
}

fn replay(s: &mut Session, report: &Value, side: bool, drop: f64) {
    let args = json!({"ifRevision":s.revision,"includeModel":true,"plan":report["motion"]});
    let result = run(s, "simulate_motion", args).unwrap();
    assert_eq!(result["report"]["pass"], true);
    let bytes = STANDARD
        .decode(result["dataBase64"].as_str().unwrap())
        .unwrap();
    let (u, k, sign) = if side { (2, 0, -1.) } else { (0, 2, 1.) };
    for (time, lift) in [(0., drop), (1., drop), (1.5, drop / 2.), (2., 0.)] {
        let pose = feta::animation::pose(&bytes, time).unwrap();
        let meshes = feta::inspect::import::glb(&pose).unwrap().meshes;
        let find = |name: &str| meshes.iter().find(|m| m.name == name).unwrap();
        let min = |name: &str, axis: usize, factor: f64| {
            let m = find(name);
            m.indices
                .iter()
                .map(|&i| f64::from(m.positions[i as usize][axis]) * 1000. * factor)
                .fold(f64::INFINITY, f64::min)
        };
        let z = min("Back", k, sign);
        if time == 0. {
            assert!(z > 14.5);
        } else {
            assert!((z - 8.).abs() < 0.01);
        }
        assert!((min("Case", k, sign) - z - 4.).abs() < 0.01);
        assert!((min("Back", 1, 1.) + 30. - lift).abs() < 0.01);
        assert!((min("Case", 1, 1.) - (-1. + lift)).abs() < 0.01);
        let back = find("Back");
        for (name, x, r) in [("Left", -20., 4.5), ("Right", 40., 5.)] {
            assert!((min(name, 1, 1.) - 17. + r).abs() < 0.01);
            assert!((min(name, k, sign) - 1.5).abs() < 0.01);
            // Both radii must be present around the fixed screw on the
            // exported panel, one at entry and one after seating.
            if time == 1. || time == 2. {
                let nearest = back
                    .indices
                    .iter()
                    .map(|&i| {
                        let p = back.positions[i as usize].map(|x| f64::from(x) * 1000.);
                        (p[u] - x).hypot(p[1] - 17.)
                    })
                    .fold(f64::INFINITY, f64::min);
                let radius = if time == 1. { r } else { 2. };
                assert!((nearest - radius - 0.2).abs() < 0.05);
            }
        }
    }
}

#[test]
fn animate_both_mounting_planes_with_mixed_heads_and_a_carried_part() {
    for side in [false, true] {
        let mut s = Session::default();
        run(&mut s, "load", json!({"scene":fixture(side)})).unwrap();
        let approved = s.scene();
        let proposal = run(&mut s, TOOL, request()).unwrap();
        assert_eq!(s.scene(), approved);
        let report = &proposal["keyholes"];
        assert_eq!(report["slots"].as_array().unwrap().len(), 2);
        for slot in report["slots"].as_array().unwrap() {
            for source in ["native", "packed"] {
                for gap in ["headGapMm", "shankGapMm"] {
                    assert!((0.2..=0.25).contains(&slot[source][gap].as_f64().unwrap()));
                }
                assert!(slot[source]["overlapMm"].as_f64().unwrap() >= 1.5);
            }
        }
        run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
        replay(&mut s, report, side, 14.);
    }
}

#[test]
fn refit_preserves_approved_parts_and_unrelated_cuts() {
    let mut s = Session::default();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let mut args = request();
    args["scene"] = fixture(false);
    let mut first = run(&mut s, TOOL, args).unwrap();
    run(&mut s, "load", json!({"scene":first["scene"]})).unwrap();
    let approved = s.scene();
    assert!(run(&mut s, TOOL, request()).is_err());
    let mut change = request();
    change["dropMm"] = json!(20);
    change["previous"] = json!({"dropMm":14,"clearanceMm":0.2});
    for key in change.as_object().unwrap().keys() {
        assert!(schema["tool"]["inputSchema"]["properties"]
            .get(key)
            .is_some());
    }
    let mut recipe =
        json!({"lockParts":["Case","Left","Right","Back"],"steps":[{"op":TOOL,"args":change}]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    recipe["lockParts"].as_array_mut().unwrap().pop();
    let job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":recipe}]});
    let mut dry = job.clone();
    dry["dryRun"] = json!(true);
    let preview = run(&mut s, "transaction", dry).unwrap();
    assert_eq!(s.scene(), approved);
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["recipes"], preview["recipes"]);
    assert_eq!(result["changedParts"], json!(["Back"]));
    assert_eq!(s.scene().parts[1..], approved.parts[1..]);
    let panel = serde_json::to_value(&s.scene().parts[0]).unwrap();
    let orig = &first["scene"]["parts"][0];
    assert_eq!(panel["color"], orig["color"]);
    let holes = &panel["shape"]["holes"];
    assert_eq!(holes.as_array().unwrap().len(), 3);
    assert_eq!(holes[0], orig["shape"]["holes"][0]);
    assert!(run(&mut s, "transaction", job).is_err());
    let report = &result["recipes"][0]["steps"][0]["keyholes"];
    replay(&mut s, report, false, 20.);
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), approved);

    // A prior slot was independently revised. Refitting must leave it alone.
    let points = &mut first["scene"]["parts"][0]["shape"]["holes"][1]["points"];
    for p in points.as_array_mut().unwrap() {
        p[0] = json!(p[0].as_f64().unwrap() + 0.001);
    }
    let mut other = Session::default();
    run(&mut other, "load", json!({"scene":first["scene"]})).unwrap();
    change["scene"] = first["scene"].take();
    assert!(run(&mut s, TOOL, change).is_err());
    assert_eq!(s.scene(), approved);
}

#[test]
fn reject_bad_sources_clearances_and_blocked_insertion() {
    let mut s = Session::default();
    for (key, value) in [
        ("fromParts", json!(["Left", "Left"])),
        ("fromParts", json!(["Case"])),
        ("carry", json!(["Left"])),
        ("dropMm", json!(7)),
        ("minOverlapMm", json!(3)),
        ("clearanceMm", json!(-0.1)),
    ] {
        let mut args = request();
        args["scene"] = fixture(false);
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    for (index, key, value) in [
        (2, "axis", json!([1, 0, 0])),
        (2, "origin", json!([40, 17, 11.1])),
        // At rest the case is below the head. Raising it for entry
        // places it directly in the screw path.
        (1, "center", json!([-20, 3, 14.5])),
    ] {
        let mut args = request();
        args["scene"] = fixture(false);
        args["scene"]["parts"][index]["shape"][key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    // An existing bore beside the neck interrupts the left head's retaining lip.
    let mut args = request();
    args["scene"] = fixture(false);
    args["scene"]["parts"][0]["shape"]["holes"][0] =
        json!({"type":"circle","center":[-26.6,12],"radius":0.15});
    assert!(run(&mut s, TOOL, args).is_err());
    assert_eq!(s.revision, 0);
}
