use super::{part, run, vector, Session};
use serde_json::{json, Value};

const TOOL: &str = "scene_fit_fasteners";

fn panels() -> Value {
    // The two plates use different local origins, opposite extrusion directions
    // and reversed hole order. World XZ centres are (-8, 35) and (30, 28) mm.
    json!({"version":1,"unit":"mm","name":"Switch housing","parts":[
        {"name":"Back","shape":{"type":"profile_extrusion","plane":"xz",
            "origin":[7,12,29],"distance":3,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[70,32]},
            "holes":[{"type":"circle","center":[23,-1],"radius":2.3},
                     {"type":"circle","center":[-15,6],"radius":2.3}]}},
        {"name":"Bezel","shape":{"type":"profile_extrusion","plane":"xz",
            "origin":[10,-1,31],"distance":-3,"tolerance":0.01,
            "profile":{"type":"rectangle","size":[70,32]},
            "holes":[{"type":"circle","center":[-18,4],"radius":2.2},
                     {"type":"rectangle","size":[14,10]},
                     {"type":"circle","center":[20,-3],"radius":2.2}]}}
    ]})
}

fn request() -> Value {
    json!({"parts":["Bezel","Back"],"prefix":"M4","diameterMm":4,
        "headDiameterMm":7,"headHeightMm":4,"nutAcrossFlatsMm":7,"nutHeightMm":3.2,
        "stockLengthsMm":[20,25,30,35,40],"minProtrusionMm":2,"minClearanceMm":0.15})
}

fn reopen(s: &Session) -> Vec<feta::model::Mesh> {
    let bytes = feta::glb::packed(&s.meshes()).unwrap();
    feta::inspect::import::glb(&bytes).unwrap().meshes
}

fn check_export(s: &Session, tip: f64) {
    // Check the delivered solids independently of the solver's report.
    let meshes = reopen(s);
    for (id, x, z) in [(1, -8., 35.), (2, 30., 28.)] {
        for (kind, start, end, radius) in [
            ("Bolt", -8., tip, 3.5),
            ("Nut", 15., 18.2, 7. / 3_f64.sqrt()),
        ] {
            let name = format!("M4 {id} {kind}");
            let mesh = meshes.iter().find(|m| m.name == name).unwrap();
            let (mut lo, mut hi, mut r) = (f64::INFINITY, f64::NEG_INFINITY, 0_f64);
            for &index in &mesh.indices {
                let [u, y, v] = mesh.positions[index as usize].map(|p| f64::from(p) * 1000.);
                lo = lo.min(y);
                hi = hi.max(y);
                r = r.max((u - x).hypot(v - z));
            }
            assert!(
                (lo - start).abs() < 0.05 && (hi - end).abs() < 0.05,
                "{name}"
            );
            assert!((r - radius).abs() < 0.05, "{name}");
        }
    }
}

#[test]
fn match_world_axes_and_refit_the_shortest_stock_without_moving_panels() {
    let mut s = Session::default();
    let hits = run(
        &mut s,
        "discover_tools",
        json!({"query":"fit bolts","limit":3}),
    )
    .unwrap();
    assert!(hits["ranked"].as_array().unwrap().contains(&json!(TOOL)));
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    for key in request().as_object().unwrap().keys() {
        assert!(schema["tool"]["inputSchema"]["properties"]
            .get(key)
            .is_some());
    }
    run(&mut s, "load", json!({"scene":panels()})).unwrap();
    let original = s.scene();
    let before = reopen(&s);
    let proposal = run(&mut s, TOOL, request()).unwrap();
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
    assert_eq!(proposal["bakedParts"], json!([]));
    let report = &proposal["fasteners"];
    assert_eq!(report["count"], 2);
    for (key, value) in [("gripMm", 19.), ("lengthMm", 25.), ("protrusionMm", 2.8)] {
        assert!(
            (report[key].as_f64().unwrap() - value).abs() < 0.05,
            "{key}"
        );
    }
    assert!(report["minClearanceMm"].as_f64().unwrap() >= 0.15);
    let first = &report["joints"][0];
    assert_eq!(first["bolt"], "M4 1 Bolt");
    assert_eq!(first["nut"], "M4 1 Nut");
    vector(&first["seatM"], [-0.008, -0.004, 0.035]);
    vector(&first["axis"], [0., 1., 0.]);
    assert_eq!(
        part(&proposal, "M4 1 Bolt")["material"]["keep_positions"],
        true
    );
    assert_eq!(part(&proposal, "M4 1 Bolt")["shape"]["type"], "lathe");
    assert_eq!(
        part(&proposal, "M4 1 Nut")["shape"]["type"],
        "profile_extrusion"
    );
    run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
    check_export(&s, 21.);
    assert!(run(&mut s, TOOL, request()).is_err());

    let mut args = request();
    args["replace"] = json!(true);
    args["minProtrusionMm"] = json!(7);
    let mut recipe = json!({"steps":[{"op":TOOL,"args":args}],"lockParts":["M4 1 Bolt"]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    recipe["lockParts"] = json!(["Bezel", "Back", "M4 1 Nut", "M4 2 Nut"]);
    let job = json!({"ifRevision":2,"steps":[{"op":"model_recipe","args":recipe}]});
    let outcome = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(outcome["committed"], true);
    assert_eq!(outcome["changedParts"], json!(["M4 1 Bolt", "M4 2 Bolt"]));
    let fit = &outcome["recipes"][0]["steps"][0]["fasteners"];
    assert!((fit["lengthMm"].as_f64().unwrap() - 30.).abs() < 1e-8);
    assert!(run(&mut s, "transaction", job).is_err());
    assert_eq!(s.scene().parts[..2], original.parts);
    let after = reopen(&s);
    for i in 0..2 {
        assert_eq!(before[i].positions, after[i].positions);
    }
    check_export(&s, 26.);
}

#[test]
fn reject_missing_stock_impossible_seats_and_obstructed_axes_atomically() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":panels()})).unwrap();
    let before = s.scene();
    for (key, value) in [
        ("stockLengthsMm", json!([16, 20, 24])),
        ("replace", json!(true)),
        ("parts", json!(["Back", "Back"])),
        ("minClearanceMm", json!(0.25)),
        ("minProtrusionMm", json!(-1)),
        ("headDiameterMm", json!(4.2)),
        ("nutAcrossFlatsMm", json!(4.3)),
    ] {
        let mut args = request();
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    let mut offset = panels();
    offset["parts"][0]["shape"]["holes"][0]["center"] = json!([22, -1]);
    let mut overhang = panels();
    // The hole fits, but its nut would hang off the edge.
    overhang["parts"][0]["shape"]["profile"]["size"] = json!([52, 32]);
    let mut blocked = panels();
    blocked["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"Cable","shape":{"type":"box",
        "center":[30,6,28],"size":[12,1,12]}}));
    let mut missing = panels();
    missing["parts"][0]["shape"]["holes"]
        .as_array_mut()
        .unwrap()
        .pop();
    let mut overlap = panels();
    overlap["parts"][0]["shape"]["origin"][1] = json!(-2);
    let obstruction = |name: &str, center: [f64; 3]| {
        let mut s = panels();
        s["parts"].as_array_mut().unwrap().push(json!({"name":name,
            "shape":{"type":"box","center":center,"size":[0.4,0.4,0.4]}}));
        s
    };
    let head = obstruction("Trim", [-5., -6., 35.]);
    let nut = obstruction("Cover", [33., 17., 28.]);
    let tip = obstruction("Cell", [30., 20., 28.]);
    let stale = obstruction("M4 3 Bolt", [100., 10., 20.]);
    for scene in [
        offset, overhang, blocked, missing, overlap, head, nut, tip, stale,
    ] {
        let mut args = request();
        args["scene"] = scene;
        assert!(run(&mut s, TOOL, args.clone()).is_err(), "{args}");
    }
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), before);
}
