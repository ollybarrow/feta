use super::{json, part, run, Session, Value};
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::model::Mesh;

const TOOL: &str = "scene_fit_hatch";

fn request() -> Value {
    json!({"parts":["Back"],"fromParts":["Controller","Socket"],"cover":"Hatch",
        "clearanceMm":1,"flangeMm":10,"thicknessMm":2,"stockLengthsMm":[8,10,12,16]})
}

// Offset the assembly from the origin. Outward is +Y for the extruded
// back and -Z for a box. The combined module projects to [-2,37] × [14,30].
fn fixture(xz: bool) -> Value {
    let back = if xz {
        json!({"type":"profile_extrusion","origin":[15,11,23],"plane":"xz",
            "distance":-3,"tolerance":0.01,"profile":{"type":"rectangle","size":[120,72]},
            "holes":[{"type":"circle","center":[-46,-20],"radius":2}]})
    } else {
        json!({"type":"box","center":[15,23,-9.5],"size":[120,72,3]})
    };
    let module = |name: &str, x: i32, z: i32, w: i32, h: i32| {
        let center = if xz { [x, -5, z] } else { [x, z, 5] };
        let size = if xz { [w, 8, h] } else { [w, h, 8] };
        json!({"name":name,"shape":{"type":"box","center":center,"size":size}})
    };
    json!({"version":1,"unit":"mm","name":"Meter","parts":[
        {"name":"Back","shape":back},module("Controller",14,22,32,16),module("Socket",34,24,6,10)
    ]})
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 0.04, "{actual} vs {expected}");
}

fn range(meshes: &[Mesh], name: &str, axis: usize, sign: f64) -> [f64; 2] {
    let m = meshes.iter().find(|m| m.name == name).unwrap();
    let xs = m
        .indices
        .iter()
        .map(|&i| f64::from(m.positions[i as usize][axis]) * 1000. * sign);
    [
        xs.clone().fold(f64::INFINITY, f64::min),
        xs.fold(f64::NEG_INFINITY, f64::max),
    ]
}

fn replay(s: &mut Session, report: &Value, xz: bool) {
    let plan = &report["motion"];
    let args = json!({"ifRevision":s.revision,"includeModel":true,"plan":plan});
    let result = run(s, "simulate_motion", args).unwrap();
    assert_eq!(result["report"]["pass"], true);
    let bytes = STANDARD
        .decode(result["dataBase64"].as_str().unwrap())
        .unwrap();
    let (v, k, sign) = if xz { (2, 1, 1.) } else { (1, 2, -1.) };
    let pose = |t| {
        let glb = feta::animation::pose(&bytes, t).unwrap();
        feta::inspect::import::glb(&glb).unwrap().meshes
    };
    let start = pose(0.);
    let end = pose(plan["duration"].as_f64().unwrap());
    let front = |name: &str| range(&start, name, k, sign);
    let out = |name: &str| range(&end, name, k, sign);
    for (axis, lo, hi) in [(0, -13.02, 48.02), (v, 2.98, 41.02)] {
        let [a, b] = range(&start, "Hatch", axis, 1.);
        close(a, lo);
        close(b, hi);
    }
    // Isolate the GLB aperture rim in world mm, excluding every bore.
    let back = start.iter().find(|m| m.name == "Back").unwrap();
    let rim = back
        .indices
        .iter()
        .map(|&i| {
            let p = back.positions[i as usize].map(|x| f64::from(x) * 1000.);
            [p[0], p[v]]
        })
        .filter(|p| (p[0] - 17.5).abs() < 22.5 && (p[1] - 22.).abs() < 11.5);
    for (i, lo, hi) in [(0, -3.02, 38.02), (1, 12.98, 31.02)] {
        let xs = rim.clone().map(|p| p[i]);
        close(xs.clone().fold(f64::INFINITY, f64::min), lo);
        close(xs.fold(f64::NEG_INFINITY, f64::max), hi);
    }
    close(front("Back")[1], 11.);
    assert_eq!(front("Back"), out("Back"));
    close(front("Hatch")[0], 11.);
    close(front("Hatch")[1], 13.);
    let reach = report["fasteners"]["lengthMm"].as_f64().unwrap() - 2.;
    for id in 1..=4 {
        let bolt = format!("Hatch {id} Bolt");
        let nut = format!("Hatch {id} Nut");
        close(front(&bolt)[0], 11. - reach);
        close(front(&nut)[0], 5.6);
        close(front(&nut)[1], 8.);
        assert_eq!(front(&nut), out(&nut));
        close(out(&bolt)[0], out("Hatch")[0] - reach);
        assert!(out(&bolt)[0] > 11.);
    }
    for name in ["Controller", "Socket"] {
        close(front(name)[0], -9.);
        assert!(out(name)[0] > 11. && out(name)[1] < out("Hatch")[0]);
    }
    close(out("Controller")[0], out("Socket")[0]);
}

#[test]
fn infer_opposite_exit_faces_and_withdraw_both_parts_in_the_exported_clip() {
    for (xz, length) in [(true, 10.), (false, 10.), (false, 60.)] {
        let mut s = Session::default();
        run(&mut s, "load", json!({"scene":fixture(xz)})).unwrap();
        let original = s.scene();
        let mut args = request();
        if length > 10. {
            args["stockLengthsMm"] = json!([length]);
        }
        let result = run(&mut s, TOOL, args).unwrap();
        assert_eq!(s.scene(), original);
        let report = &result["hatch"];
        assert_eq!(report["panel"], "Back");
        assert_eq!(report["cover"], "Hatch");
        assert_eq!(report["fromParts"], request()["fromParts"]);
        for (key, w, h) in [
            ("openingSizeMm", 41.04, 18.04),
            ("coverSizeMm", 61.04, 38.04),
        ] {
            close(report[key][0].as_f64().unwrap(), w);
            close(report[key][1].as_f64().unwrap(), h);
        }
        for key in ["packedGapMm", "nativeGapMm"] {
            assert!(report[key].as_f64().unwrap() >= 1.);
        }
        assert_eq!(report["fasteners"]["count"], 4);
        close(report["fasteners"]["lengthMm"].as_f64().unwrap(), length);
        if xz {
            let back = part(&result, "Back");
            let old = serde_json::to_value(&original.parts[0]).unwrap();
            assert_eq!(back["shape"]["holes"][0], old["shape"]["holes"][0]);
        }
        run(&mut s, "load", json!({"scene":result["scene"]})).unwrap();
        replay(&mut s, report, xz);
    }
}

#[test]
fn locked_targets_and_stale_revisions_cannot_change_the_assembly() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":fixture(true)})).unwrap();
    let original = s.scene();
    let recipe = json!({"steps":[{"op":TOOL,"args":request()}],
        "lockParts":["Controller","Socket","Back"]});
    let mut job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":recipe}]});
    let locked = run(&mut s, "transaction", job.clone()).unwrap_err();
    assert!(locked.message.contains("locked part"));
    assert_eq!(s.scene(), original);
    job["steps"][0]["args"]["lockParts"] = json!(["Controller", "Socket"]);
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["recipes"][0]["steps"][0]["hatch"]["cover"], "Hatch");
    assert_eq!(s.scene().parts[1..3], original.parts[1..3]);
    let stale = run(&mut s, "transaction", job).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    assert_eq!(s.revision, 2);
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), original);
}

#[test]
fn refuse_bad_inputs_and_blockers_between_clear_endpoints() {
    let mut s = Session::default();
    let mut args = request();
    args["scene"] = fixture(true);
    for (key, value) in [
        ("cover", json!("Back")),
        ("fromParts", json!([])),
        ("fromParts", json!(["Back"])),
        ("fromParts", json!(["Socket", "Socket"])),
        ("stockLengthsMm", json!([8])),
        ("clearanceMm", json!(-1)),
        ("thicknessMm", json!(0)),
    ] {
        let mut bad = args.clone();
        bad[key] = value;
        assert!(run(&mut s, TOOL, bad).is_err(), "{key}");
    }
    // An otherwise valid hole entirely beneath the left flange breaks its seat.
    let mut pierced = args.clone();
    pierced["scene"]["parts"][0]["shape"]["holes"][0]["center"] = json!([-23, -1]);
    assert!(run(&mut s, TOOL, pierced).is_err());
    let mut split = args.clone();
    split["scene"]["parts"][2]["shape"]["center"] = json!([34, 22, 24]);
    assert!(run(&mut s, TOOL, split).is_err());
    // A post in the path of the controller, then in the path of the cover.
    for y in [3, 17] {
        let mut blocked = args.clone();
        let post = json!({"name":"Post","shape":{"type":"box","center":[14,y,22],"size":[3,2,3]}});
        blocked["scene"]["parts"].as_array_mut().unwrap().push(post);
        assert!(run(&mut s, TOOL, blocked).is_err(), "{y}");
    }
    assert_eq!(s.revision, 0);
}
