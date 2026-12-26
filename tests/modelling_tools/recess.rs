use super::{part, run, vector, Session};
use serde_json::{json, Value};

const TOOL: &str = "scene_fit_fasteners";

fn stock() -> Value {
    // The outside faces lie at X=6 and X=-7 mm. Both bore axes pass
    // through Y=5, Z=-3 despite the two different sketch origins.
    json!({"version":1,"name":"Clamp","unit":"mm","parts":[
        {"name":"Front","shape":{"type":"profile_extrusion","plane":"yz",
            "origin":[6,2,1],"distance":-6,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[40,28],"radius":2},
            "holes":[{"type":"circle","center":[3,-4],"radius":2.25},
                     {"type":"rectangle","center":[-8,1],"size":[5,10]}]}},
        {"name":"Back","shape":{"type":"profile_extrusion","plane":"yz",
            "origin":[-7,1,-1],"distance":7,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[40,28]},
            "holes":[{"type":"circle","center":[4,-2],"radius":2.25}]}},
        {"name":"Stop","shape":{"type":"box","size":[2,4,5],"center":[0,32,0]}}
    ]})
}

fn request() -> Value {
    json!({"parts":["Front","Back"],"prefix":"M4","diameterMm":4,
        "headDiameterMm":7,"headHeightMm":4,"nutAcrossFlatsMm":7,"nutHeightMm":3.2,
        "stockLengthsMm":[10,6,8,12],"minProtrusionMm":1,"minClearanceMm":0.15,
        "recess":{"minFloorMm":1.2,"setbackMm":0.25,"clearanceMm":0.2}})
}

fn check_export(s: &Session) {
    let bytes = feta::glb::packed(&s.meshes()).unwrap();
    let meshes = feta::inspect::import::glb(&bytes).unwrap().meshes;
    let find = |name: &str| meshes.iter().find(|m| m.name == name).unwrap();
    for (name, start, end) in [("M4 1 Bolt", -6.25, 5.75), ("M4 1 Nut", -5.25, -2.05)] {
        let m = find(name);
        let xs = m
            .indices
            .iter()
            .map(|&i| f64::from(m.positions[i as usize][0]) * 1000.);
        assert!((xs.clone().fold(f64::INFINITY, f64::min) - start).abs() < 0.005);
        assert!((xs.fold(f64::NEG_INFINITY, f64::max) - end).abs() < 0.005);
    }
    // Check both edges of the seat and the bore behind it. A through cut
    // the size of the head or nut would lose the inner ring at the floor.
    for (name, face, floor, outer) in [
        ("Front", 6., 1.75, 3.7),
        ("Back", -7., -2.05, 7.4 / 3_f64.sqrt()),
    ] {
        let mesh = find(name);
        for (depth, radius) in [(face, outer), (floor, outer), (floor, 2.25), (0., 2.25)] {
            assert!(
                mesh.indices.iter().any(|&i| {
                    let [x, y, z] = mesh.positions[i as usize].map(|v| f64::from(v) * 1000.);
                    (x - depth).abs() < 0.005 && ((y - 5.).hypot(z + 3.) - radius).abs() < 0.01
                }),
                "{name} X={depth}, r={radius}"
            );
        }
    }
}

#[test]
fn retrofit_a_surface_joint_without_moving_the_stop() {
    let mut s = Session::default();
    let hits = run(
        &mut s,
        "discover_tools",
        json!({"query":"flush fasteners","limit":3}),
    )
    .unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    assert_eq!(
        schema["tool"]["inputSchema"]["properties"]["recess"]["type"],
        "object"
    );
    let mut plain = request();
    plain.as_object_mut().unwrap().remove("recess");
    plain["stockLengthsMm"] = json!([16, 20]);
    plain["scene"] = stock();
    let surface = run(&mut s, TOOL, plain).unwrap();
    assert_eq!(surface["bakedParts"], json!([]));
    assert_eq!(surface["fasteners"]["lengthMm"], 20.);
    assert_eq!(
        part(&surface, "Front")["shape"]["type"],
        "profile_extrusion"
    );
    run(&mut s, "load", json!({"scene":surface["scene"]})).unwrap();
    let original = s.scene();
    let mut args = request();
    args["replace"] = json!(true);
    let mut job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":{
        "steps":[{"op":TOOL,"args":args}],"lockParts":["Back"]}}]});
    assert!(run(&mut s, "transaction", job.clone()).is_err());
    job["steps"][0]["args"]["lockParts"] = json!(["Stop"]);
    job["dryRun"] = json!(true);
    let preview = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(preview["committed"], false);
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
    job["dryRun"] = json!(false);
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["recipes"], preview["recipes"]);
    assert_eq!(
        result["changedParts"],
        json!(["Back", "Front", "M4 1 Bolt", "M4 1 Nut"])
    );
    let step = &result["recipes"][0]["steps"][0];
    assert_eq!(step["bakedParts"], json!(["Front", "Back"]));
    let fit = &step["fasteners"];
    vector(&fit["joints"][0]["axis"], [-1., 0., 0.]);
    vector(&fit["joints"][0]["seatM"], [0.00175, 0.005, -0.003]);
    assert_eq!(fit["lengthMm"], 8.);
    assert!((fit["gripMm"].as_f64().unwrap() - 3.8).abs() < 0.005);
    assert!((fit["protrusionMm"].as_f64().unwrap() - 1.).abs() < 0.005);
    assert!(fit["minClearanceMm"].as_f64().unwrap() >= 0.15);
    let cut = &fit["recess"];
    for (key, want) in [
        ("headDepthMm", 4.25),
        ("nutDepthMm", 4.95),
        ("headFloorMm", 1.75),
        ("nutFloorMm", 2.05),
        ("headSetbackMm", 0.25),
        ("tipSetbackMm", 0.75),
        ("nutPocketAcrossFlatsMm", 7.4),
        ("headPocketDiameterMm", 7.4),
    ] {
        assert!((cut[key].as_f64().unwrap() - want).abs() < 0.005, "{key}");
    }
    assert!((0.2..0.205).contains(&cut["minClearanceMm"].as_f64().unwrap()));
    assert_eq!(s.scene().parts[2], original.parts[2]);
    check_export(&s);
    assert_eq!(
        run(&mut s, "transaction", job).unwrap_err().code,
        "revision_conflict"
    );
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), original);
}

#[test]
fn reject_spinning_nuts_infeasible_stock_and_thin_seats() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":stock()})).unwrap();
    let original = s.scene();
    for (key, value) in [
        ("clearanceMm", 0.55), // A 7 mm nut can rotate in an 8.1 mm hex.
        ("clearanceMm", -0.1),
        ("minFloorMm", 0.),
        ("minFloorMm", 2.),
        ("setbackMm", -0.1),
        ("setbackMm", 0.75),
        ("depthMm", 1.),
    ] {
        let mut args = request();
        args["recess"][key] = json!(value);
        assert!(run(&mut s, TOOL, args).is_err(), "{key} {value}");
    }
    let mut short = request();
    short["stockLengthsMm"] = json!([6, 10, 12]);
    assert!(run(&mut s, TOOL, short).is_err());
    let mut narrow = request();
    narrow["scene"] = stock();
    // There is room for the 3.5 mm head radius but not the counterbore.
    narrow["scene"]["parts"][0]["shape"]["profile"]["center"] = json!([-13.4, 0]);
    let mut surface = narrow.clone();
    surface.as_object_mut().unwrap().remove("recess");
    surface["stockLengthsMm"] = json!([20]);
    run(&mut s, TOOL, surface).unwrap();
    assert!(run(&mut s, TOOL, narrow).is_err());
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
}

#[test]
fn leave_a_neighbouring_slot_intact_even_inside_the_counterbore() {
    let mut s = Session::default();
    let mut job = request();
    job["scene"] = stock();
    // A narrow vent entirely between the head rim and a generous recess.
    job["recess"]["clearanceMm"] = json!(0.5);
    job["scene"]["parts"][0]["shape"]["holes"][1] =
        json!({"type":"rectangle","center":[6.75,-4],"size":[0.25,1]});
    let error = run(&mut s, TOOL, job).unwrap_err();
    assert!(error.message.contains("neighbouring opening"), "{error:?}");
}
