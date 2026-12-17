use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn body(unit: &str) -> Session {
    let mut session = Session::default();
    run(
        &mut session,
        "put",
        json!({"part":{
            "name":"body","unit":unit,"shape":{"type":"box","size":[100,10,60]}
        }}),
    )
    .unwrap();
    session
}

#[test]
fn measures_the_requested_part_or_scene_in_world_coordinates() {
    let mut s = body("mm");
    run(
        &mut s,
        "put",
        json!({"part":{
            "name":"cap","unit":"cm","shape":{"type":"box","size":[10,2,6],"center":[0,1.5,0]}
        }}),
    )
    .unwrap();
    let before = s.scene();
    let all = run(&mut s, "check_scale", json!({"expectedSize":[100,30,60]})).unwrap();
    assert_eq!(all["pass"], true);
    assert_eq!(all["unit"], "mm");
    assert_eq!(all["size"], all["sizeMm"]);
    assert!((all["sizeM"][1].as_f64().unwrap() - 0.03).abs() < 1e-8);

    let cap = run(
        &mut s,
        "check_scale",
        json!({
            "part":"cap","unit":"cm","expectedSize":[10,2,6],"ifRevision":2
        }),
    )
    .unwrap();
    assert_eq!(cap["pass"], true);
    assert!((cap["bounds"][0][1].as_f64().unwrap() - 0.5).abs() < 1e-6);
    assert!((cap["bounds"][1][1].as_f64().unwrap() - 2.5).abs() < 1e-6);
    assert_eq!(cap["revision"], 2);
    assert_eq!(s.revision, 2);
    assert_eq!(s.scene(), before);
}

#[test]
fn detects_common_unit_mistakes_in_both_directions_without_changing_the_mesh() {
    let units = [("mm", 0.001), ("cm", 0.01), ("m", 1.), ("in", 0.0254)];
    for (source, from) in units {
        let mut s = body(source);
        let before = s.scene();
        for (target, to) in units {
            let report = run(
                &mut s,
                "check_scale",
                json!({
                    "unit":target,"expectedSize":[100,10,60]
                }),
            )
            .unwrap();
            assert_eq!(report["pass"], source == target, "{report}");
            if source == target {
                assert_eq!(report["warnings"], json!([]));
                assert!(report.get("suggestedMultiplier").is_none());
            } else {
                assert_eq!(
                    report["possibleUnitMismatch"],
                    json!({"interpretedAs":source,"intended":target})
                );
                assert!((report["suggestedMultiplier"].as_f64().unwrap() - to / from).abs() < 1e-8);
            }
        }
        assert_eq!(s.scene(), before);
        assert_eq!(s.revision, 1);
    }
}

#[test]
fn only_claims_pass_for_supplied_expectations_and_honours_absolute_tolerance() {
    let mut s = body("m");
    let measured = run(&mut s, "check_scale", json!({})).unwrap();
    assert_eq!(measured.get("pass"), Some(&Value::Null));
    assert!(!measured["warnings"].as_array().unwrap().is_empty());
    assert!(measured.get("suggestedMultiplier").is_none());

    for (tolerance, pass) in [(0., false), (1., true)] {
        let result = run(
            &mut s,
            "check_scale",
            json!({
                "unit":"m","expectedSize":[100,11,60],"tolerance":tolerance
            }),
        )
        .unwrap();
        assert_eq!(result["pass"], pass);
        assert_eq!(result["delta"], json!([0., -1., 0.]));
        assert!(result.get("suggestedMultiplier").is_none());
    }
}

#[test]
fn warns_about_tiny_models_only_without_a_reference() {
    let mut s = Session::default();
    run(
        &mut s,
        "put",
        json!({"part":{
            "name":"grain","unit":"mm","shape":{"type":"box","size":[0.08,0.05,0.04]}
        }}),
    )
    .unwrap();
    let measured = run(&mut s, "check_scale", json!({"unit":"inches"})).unwrap();
    assert_eq!(measured["unit"], "in");
    assert!(!measured["warnings"].as_array().unwrap().is_empty());
    let checked = run(
        &mut s,
        "check_scale",
        json!({"expectedSize":[0.08,0.05,0.04]}),
    )
    .unwrap();
    assert_eq!(checked["pass"], true);
    assert_eq!(checked["warnings"], json!([]));
}

#[test]
fn invalid_inputs_never_silently_fall_back() {
    assert!(run(&mut Session::default(), "check_scale", json!({})).is_err());
    let mut s = body("mm");
    for args in [
        json!({"part":"unknown"}),
        json!({"unit":"degrees"}),
        json!({"expectedSize":[100,10]}),
        json!({"expectedSize":[100,0,60]}),
        json!({"expectedSize":[100,10,60],"tolerance":-1}),
        json!({"tolerance":1}),
        json!({"ifRevision":0}),
    ] {
        assert!(run(&mut s, "check_scale", args.clone()).is_err(), "{args}");
    }
    assert_eq!(s.revision, 1);
}
