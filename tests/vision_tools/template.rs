use super::{call, example, json, png, run, Session, Value};

const TOOL: &str = "scene_fit_template";

// Inverse sample an ideal pinhole view. A width-only calibration cannot
// recover either the post or the window when the depth varies with X.
fn reference(tilt: f64, offset: f64) -> String {
    png(720, 480, |u, v| {
        let a = (u as f64 + 0.5 - 360.) / 8.;
        let b = (240. - v as f64 - 0.5) / 8.;
        let x = a / (1. - tilt * a);
        let y = b / (1. - tilt * a);
        x.abs() <= 32.
            && y.abs() <= 20.
            && (x + 21.).hypot(y - 9.) > 3.
            && ((x - offset).abs() > 10. || (y + 2.).abs() > 5.)
    })
}

fn args(tilt: f64, offset: f64) -> Value {
    json!({"parts":["Face"],"imageBase64":reference(tilt,offset),"toleranceMm":0.15})
}

fn stock() -> Value {
    json!({"version":1,"name":"Panel","unit":"mm","parts":[
        {"name":"Face","shape":{"type":"profile_extrusion","plane":"xz",
          "origin":[30,9,-10],"distance":-2,"tolerance":0.01,
          "profile":{"type":"rectangle","center":[3,2],"size":[64,40],"radius":3},
          "holes":[{"type":"circle","radius":3,"center":[-18,11]}]}},
        {"name":"Base","shape":{"type":"box","size":[70,3,46]}}
    ]})
}

#[test]
fn recover_a_window_and_keep_the_nominal_post_on_a_reversed_sketch() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":stock()})).unwrap();
    let initial = s.scene();
    let proposal = run(&mut s, TOOL, args(0.004, 6.)).unwrap();
    let report = &proposal["template"];
    assert_eq!(report["preserved"], 1);
    assert_eq!(report["added"], 1);
    assert!(report["packedMaxMm"].as_f64().unwrap() <= 0.15);
    assert_eq!(s.scene(), initial);
    assert_eq!(s.revision, 1);
    run(
        &mut s,
        "load",
        json!({"scene":proposal["scene"],"ifRevision":1}),
    )
    .unwrap();
    let loaded = s.scene();
    let mut update = args(-0.004, 9.);
    update["maxChangeMm"] = json!(4);
    let job = json!({"ifRevision":2,"steps":[{"op":"model_recipe",
        "args":{"lockParts":["Base"],"steps":[{"op":TOOL,"args":update}]}}]});
    let mut short = job.clone();
    short["steps"][0]["args"]["steps"][0]["args"]["maxChangeMm"] = json!(2);
    assert!(run(&mut s, "transaction", short).is_err());
    assert_eq!(s.scene(), loaded);
    let changed = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(changed["changedParts"], json!(["Face"]));
    let fitted = &changed["recipes"][0]["steps"][0]["template"];
    assert_eq!(fitted["revised"], 1);
    assert_eq!(fitted["preserved"], 1);
    assert_eq!(s.scene().parts[1], initial.parts[1]);
    assert_eq!(
        run(&mut s, "transaction", job).unwrap_err().code,
        "revision_conflict"
    );
    // Compare *actual* Packed wall vertices with a drawing in world mm.
    let packed = feta::glb::packed(&s.meshes()).unwrap();
    let mesh = &feta::inspect::import::glb(&packed).unwrap().meshes[0];
    for x in [32., 52.] {
        for z in [-15., -5.] {
            for y in [7., 9.] {
                assert!(mesh.positions.iter().any(|p| {
                    let [a, b, c] = p.map(|v| f64::from(v) * 1000.);
                    (a - x).hypot(b - y).hypot(c - z) < 0.05
                }));
            }
        }
    }
    run(&mut s, "undo", json!({"ifRevision":3})).unwrap();
    assert_eq!(s.scene(), loaded);
}

#[test]
fn require_unclipped_straight_stock_and_resolved_analytic_cutouts() {
    let mut request = example(TOOL);
    let valid = request["imageBase64"].clone();
    let fitted = call(TOOL, request.clone());
    assert_eq!(fitted["template"]["added"], 1);
    let shape = &fitted["scene"]["parts"][0]["shape"];
    assert_eq!(shape["holes"][0]["type"], "rectangle");
    for variant in 0..6 {
        request["imageBase64"] = json!(png(128, 96, |x, y| {
            let inside = (16..112).contains(&x) && (16..80).contains(&y);
            let rect = (48..80).contains(&x) && (38..58).contains(&y);
            match variant {
                0 => inside,
                1 => (inside || x == 0) && !rect,
                2 => inside && !rect && !(x == 28 && y < 27),
                3 => inside && x.abs_diff(64) + y.abs_diff(48) > 14,
                4 => inside && !(x == 60 && y == 40),
                _ => inside && (!rect || (x == 61 && y == 46)),
            }
        }));
        assert!(
            run(&mut Session::default(), TOOL, request.clone()).is_err(),
            "{variant}"
        );
    }
    request["imageBase64"] = valid;
    for (key, v) in [
        ("maxChangeMm", json!(1)),
        ("toleranceMm", json!(0.05)),
        ("crop", json!([16, 16, 96, 64])),
        ("parts", json!([])),
    ] {
        let mut wrong = request.clone();
        wrong[key] = v;
        assert!(run(&mut Session::default(), TOOL, wrong).is_err(), "{key}");
    }
}

#[test]
fn competing_correspondences_cannot_overwrite_approved_cuts() {
    let mut scene = stock();
    scene["parts"][0]["shape"]["holes"] = json!([
        {"type":"circle","radius":3,"center":[-18,11]},
        {"type":"circle","radius":3,"center":[-11,11]},
        {"type":"rectangle","center":[9,0],"size":[20,10]}
    ]);
    let mut request = args(0.004, 6.);
    request["scene"] = scene;
    request["maxChangeMm"] = json!(8);
    let err = run(&mut Session::default(), TOOL, request).unwrap_err();
    assert!(err.message.contains("ambiguous aperture"), "{err:?}");
}

#[test]
fn thin_stock_measures_the_wall_even_when_the_cap_is_closer() {
    let mut args = example(TOOL);
    // Exactly half the corner pitch, at the resolution limit.
    args["toleranceMm"] = json!(0.25);
    args["scene"]["parts"][0]["shape"] = json!({
        "type":"profile_extrusion","plane":"xy","distance":0.2,"tolerance":0.01,
        "profile":{"type":"rectangle","size":[48,32]},
        "holes":[{"type":"rectangle","size":[15.6,10]}]
    });
    let report = call(TOOL, args);
    assert_eq!(report["template"]["preserved"], 1);
    for key in ["nativeMaxMm", "packedMaxMm"] {
        let error = report["template"][key].as_f64().unwrap();
        assert!((error - 0.2).abs() < 0.001, "{key}: {error}");
    }
}
