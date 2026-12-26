use super::{json, run, Session, Value};
const TOOL: &str = "scene_fit_vents";

fn panel() -> Session {
    let mut s = Session::default();
    let scene = json!({"version":1,"name":"Transmitter","unit":"mm","parts":[
        {"name":"Door","shape":{"type":"profile_extrusion","plane":"xz",
            "origin":[35,18,21],"distance":-3,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[140,74],"radius":5},
            "holes":[{"type":"circle","center":[-31,7],"radius":5}]}},
        {"name":"Brace","shape":{"type":"box","size":[14,8,85],"center":[35,32,21]}}
    ]});
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    s
}

fn args(area: u32) -> Value {
    json!({"parts":["Door"],"avoidParts":["Brace"],"minOpenAreaMm2":area,
        "slotWidthMm":3,"minWebMm":2,"maxSlotLengthMm":36})
}

#[test]
fn preserve_existing_cut_and_refit_only_exact_slots() {
    let mut s = panel();
    let approved = s.scene();
    let first = run(&mut s, TOOL, args(1500)).unwrap();
    assert_eq!(s.scene(), approved);
    let mut next = args(2800);
    next["scene"] = first["scene"].clone();
    next["previousSlots"] = first["vents"]["slots"].clone();
    let second = run(&mut s, TOOL, next.clone()).unwrap();
    assert_eq!(second, run(&mut s, TOOL, args(2800)).unwrap());
    let v = &second["vents"];
    for key in ["native", "packed"] {
        assert!(v[format!("{key}OpenAreaMm2")].as_f64().unwrap() >= 2800.);
        assert!(v[format!("{key}WebLowerBoundMm")].as_f64().unwrap() >= 2.);
        assert!(v[format!("{key}OpenRadiusMm")].as_f64().unwrap() >= 1.49);
    }
    let holes = second["scene"]["parts"][0]["shape"]["holes"]
        .as_array()
        .unwrap();
    assert_eq!(holes[0]["type"], "circle");
    assert_eq!(holes[0]["center"], json!([-0.031, 0.007]));
    assert_eq!(&holes[1..], v["slots"].as_array().unwrap());
    for cut in &holes[1..] {
        let length = cut["length"].as_f64().unwrap();
        assert!((0.006..=0.036).contains(&length));
        let width = cut["width"].as_f64().unwrap();
        let dx = if cut["angle_deg"] == 0.0 {
            length
        } else {
            width
        };
        assert!(cut["center"][0].as_f64().unwrap().abs() - dx / 2. >= 0.009);
    }
    next["previousSlots"][0]["width"] = json!(0.002);
    assert!(run(&mut s, TOOL, next).is_err());
    assert_eq!(s.scene(), approved);
}

#[test]
fn reject_blocked_panels_and_invalid_requests_without_modifying_the_session() {
    let mut s = panel();
    let before = s.scene();
    let rev = s.revision;
    let mut blocked = args(20);
    blocked["scene"] = serde_json::to_value(&before).unwrap();
    blocked["scene"]["parts"][1]["shape"]["size"] = json!([0.2, 0.004, 0.2]);
    assert!(run(&mut s, TOOL, blocked).is_err());
    for (key, value) in [
        ("avoidParts", json!(["Door"])),
        ("avoidParts", json!(["Brace", "Brace"])),
        ("avoidParts", json!(["Nothing"])),
        ("minWebMm", json!(0)),
        ("minOpenAreaMm2", json!(50000)),
        ("maxSlotLengthMm", json!(5)),
        ("slotWidthMm", json!(-1)),
        ("parts", json!(["Door", "Brace"])),
    ] {
        let mut a = args(1300);
        a[key] = value;
        assert!(run(&mut s, TOOL, a).is_err(), "{key}");
    }
    let job = json!({"ifRevision":rev,"steps":[{"op":"model_recipe","args":{
        "lockParts":["Door"],"steps":[{"op":TOOL,"args":args(1500)}]}}]});
    let error = run(&mut s, "transaction", job).unwrap_err();
    assert!(error.message.contains("locked part"));
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, rev);
}

#[test]
fn fit_inside_a_hollow_rim_and_keep_a_large_existing_port_clear() {
    let mut s = Session::default();
    let mut a = args(1000);
    a["scene"] = json!({"version":1,"name":"Receiver","unit":"mm","parts":[
        {"name":"Door","shape":{"type":"box","size":[140,74,3]}},
        {"name":"Brace","shape":{"type":"profile_extrusion","plane":"xy",
            "origin":[0,0,2],"distance":4,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[140,74]},
            "holes":[{"type":"rectangle","size":[112,60]}]}}
    ]});
    let proposal = run(&mut s, TOOL, a.clone()).unwrap();
    let slots = proposal["vents"]["slots"].as_array().unwrap();
    assert!(!slots.is_empty());
    for cut in slots {
        let [x, y] = serde_json::from_value::<[f64; 2]>(cut["center"].clone()).unwrap();
        let half = cut["length"].as_f64().unwrap() / 2.;
        let (dx, dy) = if cut["angle_deg"] == 0.0 {
            (half, 0.0015)
        } else {
            (0.0015, half)
        };
        assert!(x.abs() + dx <= 0.054 && y.abs() + dy <= 0.028);
    }
    a["scene"]["parts"][0]["shape"] = json!({"type":"profile_extrusion","plane":"xy",
        "distance":3,"tolerance":0.01,"profile":{"type":"rectangle","size":[140,74]},
        "holes":[{"type":"rectangle","size":[36,30]}]});
    a.as_object_mut().unwrap().remove("avoidParts");
    let proposal = run(&mut s, TOOL, a).unwrap();
    for cut in proposal["vents"]["slots"].as_array().unwrap() {
        let [x, y] = serde_json::from_value::<[f64; 2]>(cut["center"].clone()).unwrap();
        assert!(x.abs() > 0.018 || y.abs() > 0.015);
    }
    assert!(proposal["vents"]["packedOpenAreaMm2"].as_f64().unwrap() >= 1000.);
}
