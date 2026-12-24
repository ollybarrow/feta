use super::{center, edit, part, run, vector, Session};
use serde_json::{json, Value};

const TOOL: &str = "scene_extend";

fn assembly(shape: Value) -> Value {
    json!({"version":1,"unit":"mm","name":"Display mount","parts":[
        {"name":"target","shape":shape},
        {"name":"bracket","shape":{"type":"box","size":[32,32,4],"center":[0,0,-8]}}
    ]})
}

fn screw() -> Value {
    json!({"type":"lathe","axis":[0,3,4],"origin":[7,11,13],"segments":32,
        "profile":[[-3,0],[-3,3.6],[-2.6,4],[0,4],[0,2],[11.6,2],[12,1.6],[12,0]]})
}

fn check(reply: &Value, direction: [f64; 3], before: f64, by: f64) {
    let r = &reply["extension"];
    assert_eq!(r["part"], "target");
    vector(&r["direction"], direction);
    for (key, mm) in [("beforeMm", before), ("byMm", by), ("afterMm", before + by)] {
        assert!((r[key].as_f64().unwrap() - mm).abs() < 0.001, "{r}");
    }
    assert!((0.0..=0.05).contains(&r["maxErrorMm"].as_f64().unwrap()));
    assert_eq!(reply["bakedParts"], json!([]));
}

fn reopen(s: &Session) -> Vec<feta::model::Mesh> {
    let bytes = feta::glb::packed(&s.meshes()).unwrap();
    feta::inspect::import::glb(&bytes).unwrap().meshes
}

#[test]
fn angled_screw_preserves_head_seat_and_bevel_through_recipe_and_export() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":assembly(screw())})).unwrap();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let keys = &schema["tool"]["inputSchema"]["properties"];
    for key in ["parts", "byMm", "fixedFace"] {
        assert!(keys.get(key).is_some(), "{keys}");
    }
    let before = reopen(&s);
    let original = s.scene();
    let args = json!({"parts":["target"],"byMm":5});
    let proposal = run(&mut s, TOOL, args.clone()).unwrap();
    assert_eq!(s.revision, 1);
    assert_eq!(proposal["revision"], 1);
    assert_eq!(s.scene(), original);
    check(&proposal, [0., 0.6, 0.8], 15., 5.);
    let shape = &part(&proposal, "target")["shape"];
    assert_eq!(shape["type"], "lathe");
    vector(&shape["origin"], [0.007, 0.011, 0.013]);
    let profile: Vec<[f64; 2]> = serde_json::from_value(shape["profile"].clone()).unwrap();
    let expected = [
        [-3., 0.],
        [-3., 3.6],
        [-2.6, 4.],
        [0., 4.],
        [0., 2.],
        [16.6, 2.],
        [17., 1.6],
        [17., 0.],
    ];
    assert_eq!(profile.len(), expected.len());
    for (p, q) in profile.iter().flatten().zip(expected.into_iter().flatten()) {
        assert!((p * 1000. - q).abs() < 1e-6);
    }

    let mut recipe = json!({"steps":[{"op":TOOL,"args":args}],"lockParts":["target"]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    assert_eq!(s.scene(), original);
    recipe["lockParts"] = json!(["bracket"]);
    let job = json!({"steps":[{"op":"model_recipe","args":recipe}],"ifRevision":1});
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["changedParts"], json!(["target"]));
    assert_eq!(
        result["recipes"][0]["steps"][0]["extension"],
        proposal["extension"]
    );
    assert!(run(&mut s, "transaction", job).is_err());
    assert_eq!(s.revision, 2);
    assert_eq!(json!(s.scene()), proposal["scene"]);

    let after = reopen(&s);
    assert_eq!(before[1].positions, after[1].positions);
    // Check the native profile and both reopened ends independently of the AABB.
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for [_, y, z] in &s.meshes()[0].positions {
        let t = (f64::from(*y) * 1000. - 11.) * 0.6 + (f64::from(*z) * 1000. - 13.) * 0.8;
        lo = lo.min(t);
        hi = hi.max(t);
    }
    assert!((lo + 3.).abs() < 0.001 && (hi - 17.).abs() < 0.001);
    let report = &proposal["extension"];
    let ends = after[0]
        .positions
        .iter()
        .map(|[_, y, z]| (f64::from(*y) * 1000. - 11.) * 0.6 + (f64::from(*z) * 1000. - 13.) * 0.8);
    let a = ends.clone().fold(f64::INFINITY, f64::min);
    let b = ends.fold(f64::NEG_INFINITY, f64::max);
    let error = report["maxErrorMm"].as_f64().unwrap();
    assert!((a - lo).abs().max((b - hi).abs()) <= error + 1e-6);
    assert!((b - a - report["packedAfterMm"].as_f64().unwrap()).abs() < 1e-6);
}

#[test]
fn high_station_head_shortens_at_the_low_tip() {
    let mut shape = screw();
    shape["profile"] = json!([[-12, 0], [-12, 2], [0, 2], [0, 4], [3, 4], [3, 0]]);
    let proposal = edit(
        TOOL,
        json!({"scene":assembly(shape),"parts":["target"],"byMm":-4}),
    );
    check(&proposal, [0., -0.6, -0.8], 15., -4.);
    let p = &part(&proposal, "target")["shape"]["profile"];
    assert!((p[1][0].as_f64().unwrap() + 0.008).abs() < 1e-9);
    assert!((p[4][0].as_f64().unwrap() - 0.003).abs() < 1e-9);
}

#[test]
fn negative_extrusion_grows_from_profile_plane_and_keeps_through_cut() {
    let sheet = json!({"type":"profile_extrusion","plane":"xz","origin":[1,2,3],
        "distance":-4,"tolerance":0.02,
        "profile":{"type":"rectangle","center":[0,0],"size":[32,18]},
        "holes":[{"type":"circle","center":[0,0],"radius":3}]});
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":assembly(sheet)})).unwrap();
    let mut before = json!(s.scene());
    let result = run(&mut s, TOOL, json!({"parts":["target"],"byMm":1.5})).unwrap();
    check(&result, [0., -1., 0.], 4., 1.5);
    let depth = &part(&result, "target")["shape"]["distance"];
    assert!((depth.as_f64().unwrap() + 0.0055).abs() < 1e-9);
    before["parts"][0]["shape"]["distance"] = depth.clone();
    assert_eq!(before, result["scene"]);
}

#[test]
fn thickening_shelf_holds_the_selected_top_face() {
    let scene = assembly(json!({"type":"box","center":[0,30,0],"size":[80,18,25]}));
    let args = json!({"scene":scene,"parts":["target"],"byMm":6,"fixedFace":"+y"});
    let result = edit(TOOL, args);
    check(&result, [0., -1., 0.], 18., 6.);
    center(&result, "target", [0., 0.027, 0.]);
    vector(
        &part(&result, "target")["shape"]["size"],
        [0.08, 0.024, 0.025],
    );
}

#[test]
fn reject_ambiguous_directions_and_shank_collapse_without_mutation() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":assembly(screw())})).unwrap();
    let before = s.scene();
    let mut ambiguous = screw();
    ambiguous["profile"] = json!([
        [-3, 0],
        [-3, 4],
        [0, 4],
        [0, 2],
        [12, 2],
        [12, 4],
        [15, 4],
        [15, 0]
    ]);
    let double_head = assembly(ambiguous);
    Session::default()
        .load(serde_json::from_value(double_head.clone()).unwrap())
        .unwrap();
    for args in [
        json!({"byMm":1}),
        json!({"parts":["target"],"byMm":1,"ifRevision":9}),
        json!({"parts":["target"],"byMm":0}),
        json!({"parts":["missing"],"byMm":1}),
        json!({"parts":["target","bracket"],"byMm":1}),
        json!({"parts":["bracket"],"byMm":1}),
        json!({"parts":["bracket"],"fixedFace":"x","byMm":1}),
        json!({"parts":["target"],"fixedFace":"+z","byMm":1}),
        json!({"parts":["target"],"byMm":-11.7}),
        json!({"parts":["target"],"byMm":1,"scene":double_head}),
    ] {
        assert!(run(&mut s, TOOL, args.clone()).is_err(), "{args}");
        assert_eq!(s.revision, 1);
        assert_eq!(s.scene(), before);
    }
}
