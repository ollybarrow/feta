use super::*;
use crate::model::{math::scale, Shape};

fn example() -> (Session, Value) {
    let mut base = Session::default();
    base.load(serde_json::from_str(include_str!("../../examples/assembly/source.json")).unwrap())
        .unwrap();
    (
        base,
        serde_json::from_str(include_str!("../../examples/assembly/mates.json")).unwrap(),
    )
}

fn near(point: V, expected: V) {
    for i in 0..3 {
        assert!(
            (point[i] - expected[i]).abs() < 0.00001,
            "{point:?} vs {expected:?}"
        );
    }
}

fn center(scene: &Scene, i: usize) -> V {
    let part = &scene.parts[i];
    Bounds::of(part, &model::generate(part).unwrap()).center()
}

#[test]
fn dependent_mates_position_the_whole_slider_and_preserve_source() {
    let (base, plan) = example();
    let original = base.scene();
    let (scene, report) = solve(&base, &plan).unwrap();
    assert_eq!(base.scene(), original);
    assert_eq!(report["fixed"], json!(["base"]));
    assert_eq!(report["steps"][0]["target"], "post");
    assert_eq!(report["steps"][1]["parts"], json!(["collar", "arm"]));
    assert_eq!(report["mates"][0]["step"], 3);
    assert!(report["max_residual_mm"].as_f64().unwrap() < 0.001);
    assert_eq!(report["converted_to_mesh"], json!([]));
    near(center(&scene, 1), [0., 16.5, 0.]);
    near(center(&scene, 2), [0., 13.5, 0.]);
    near(center(&scene, 3), [18., 13.5, 0.]);
    near(center(&scene, 4), [0., 35., 0.]);
    let view = exploded(&scene, &report).unwrap().unwrap();
    near(center(&view, 3), [18., 57.5, 0.]);
    near(center(&view, 2), [0., 57.5, 0.]);
    near(center(&scene, 3), [18., 13.5, 0.]);
    assert!(instructions(&report).contains("Place collar, arm relative to post"));
    Session::default().load(scene).unwrap();
}

#[test]
fn face_gap_sign_and_free_axes() {
    let (base, _) = example();
    for (face, against, y) in [("-y", "+y", 5.), ("+y", "-y", -11.)] {
        let (scene,report) = solve(&base,&json!({"version":1,"mates":[
            {"type":"face","target":"arm","reference":"base","face":face,"against":against,"gap_mm":2}
        ]})).unwrap();
        near(center(&scene, 3), [63., y, 0.]);
        assert!(exploded(&scene, &report).unwrap().is_none());
    }
}

#[test]
fn concentric_uses_turn_axis_even_for_odd_facet_counts() {
    let (mut base, _) = example();
    let mut scene = base.scene();
    let Shape::Lathe(spec) = &mut scene.parts[1].shape else {
        panic!()
    };
    spec.segments = 9;
    base.load(scene).unwrap();
    let (scene, _) = solve(
        &base,
        &json!({"version":1,"mates":[
            {"type":"concentric","target":"post","reference":"base","axis":"y"}
        ]}),
    )
    .unwrap();
    let Shape::Lathe(spec) = &scene.parts[1].shape else {
        panic!()
    };
    near(scale(spec.origin, 1000.), [0.; 3]);
}

#[test]
fn snap_uses_the_solved_reference_frame() {
    let (base, _) = example();
    let (scene,_) = solve(&base,&json!({"version":1,"mates":[
        {"type":"snap","target":"post","reference":"arm","reference_at_mm":[9,0,0]},
        {"type":"snap","target":"arm","reference":"base","at_mm":[-9,0,0],"rotation_deg":[0,0,90]}
    ]})).unwrap();
    near(center(&scene, 3), [0., 6., 0.]);
    near(center(&scene, 1), [0., 15., 0.]);
    let Shape::Lathe(spec) = &scene.parts[1].shape else {
        panic!()
    };
    near(spec.axis, [-1., 0., 0.]);
    let Shape::Box { size, .. } = &scene.parts[3].shape else {
        panic!()
    };
    near(scale(*size, 1000.), [6., 18., 7.]);
}

#[test]
fn arbitrary_box_rotation_bakes_only_the_moving_shape() {
    let (base, _) = example();
    let (scene, report) = solve(
        &base,
        &json!({"version":1,"mates":[
            {"type":"snap","target":"arm","reference":"base","rotation_deg":[31,12,45]}
        ]}),
    )
    .unwrap();
    assert_eq!(report["converted_to_mesh"], json!(["arm"]));
    assert!(matches!(scene.parts[3].shape, Shape::Mesh(_)));
    near(center(&scene, 3), [0., -3., 0.]);
    Session::default().load(scene).unwrap();
}

#[test]
fn impossible_precision_is_reported() {
    let (base, _) = example();
    let err = solve(
        &base,
        &json!({"version":1,"tolerance_mm":1e-7,"mates":[
            {"type":"align","target":"arm","reference":"base","axis":"x","offset_mm":10000.0003}
        ]}),
    )
    .unwrap_err();
    assert!(err.contains("residual"), "{err}");
}

#[test]
fn rejects_ambiguous_invalid_or_conflicting_mates() {
    let (base, plan) = example();
    for (field, value, error) in [
        ("groups", json!({"slider":["arm","arm"]}), "twice"),
        ("groups", json!({"base":["arm"]}), "ambiguous"),
        ("groups", json!({"slider":["missing"]}), "unknown"),
        (
            "explode_mm",
            json!({"collar":[1,0,0],"slider":[2,0,0]}),
            "only once",
        ),
    ] {
        let mut copy = plan.clone();
        copy[field] = value;
        assert!(solve(&base, &copy).unwrap_err().contains(error));
    }
    for (i, field, value, error) in [
        (0, "target", json!("arm"), "overconstrains"),
        (0, "reference", json!("top"), "own rigid body"),
        (3, "reference", json!("top"), "cycle"),
        (3, "against", json!("-y"), "opposing"),
        (3, "gap_mm", json!(-1), "nonnegative"),
        (3, "gap", json!(4), "unknown field"),
        (3, "reference", json!("unknown"), "unknown"),
    ] {
        let mut copy = plan.clone();
        copy["mates"][i][field] = value;
        let err = solve(&base, &copy).unwrap_err();
        assert!(err.contains(error), "{err}");
    }
    let err = solve(
        &base,
        &json!({"version":1,"mates":[
            {"type":"concentric","target":"post","reference":"base","axis":"x"}
        ]}),
    )
    .unwrap_err();
    assert!(err.contains("parallel"));
}
