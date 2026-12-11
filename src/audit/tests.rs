use super::*;
use crate::inspect::PartBounds;
use serde_json::{json, Value};

fn plan(metric: &str, target: Value) -> String {
    json!({"frame":"Y up","checks":[{"label":"support","parts":"*pad*","metric":metric,"axis":"x","target":target,"tolerance":0.0,"basis":"design"}]}).to_string()
}

fn pad(x: f32) -> PartBounds {
    PartBounds {
        name: format!("foot.pad.{x}"),
        min: [x - 0.5, 0., 0.],
        max: [x + 0.5, 1., 1.],
    }
}

#[test]
fn references_each_member_and_distinguishes_centers_from_extents() {
    let parts = [pad(2.), pad(-2.), pad(-2.)];
    for (metric, target) in [
        ("count", json!(3)),
        ("span", json!(5)),
        ("center_span", json!(4)),
        ("size", json!(1)),
        ("center", json!([-2, -2, 2])),
        ("min", json!([-2.5, -2.5, 1.5])),
        ("max", json!([-1.5, -1.5, 2.5])),
    ] {
        let checks = Plan::parse(&plan(metric, target)).unwrap();
        assert!(checks.evaluate(&parts).pass, "{metric}");
        assert!(!checks.evaluate(&[]).pass, "{metric}");
    }
    let checks = Plan::parse(&plan("center", json!([-2, 2]))).unwrap();
    assert!(!checks.evaluate(&parts).pass);
    let checks = Plan::parse(&plan("center", json!([-2, -2, 2]))).unwrap();
    let errors = checks.evaluate(&[pad(-2.), pad(1.), pad(2.)]).issues;
    assert!(errors[0].contains("foot.pad.1"));
    assert!(errors[0].contains("+3.000000"));
}

#[test]
fn a_single_floating_support_fails_and_is_named() {
    let spec = plan("min", json!(0)).replace("\"x\"", "\"y\"");
    let checks = Plan::parse(&spec).unwrap();
    let mut parts = [pad(1.), pad(2.)];
    assert!(checks.evaluate(&parts).pass);
    parts[1].min[1] = 0.1;
    let r = checks.evaluate(&parts);
    assert!(!r.pass);
    assert_eq!(r.supports.len(), 2);
    assert!(r.issues[0].contains("foot.pad.2"));
}

#[test]
fn rejects_malformed_and_vacuous_contracts() {
    for text in [
        plan("span", json!(0)),
        plan("count", json!(1.2)),
        plan("wrong", json!(2)),
        plan("size", json!([])),
        plan("center", json!([2, 1])),
        plan("span", json!([2, 3])),
        plan("min", json!(0)).replace("*pad*", "bar*baz"),
        plan("size", json!(1)).replace("\"tolerance\":0.0", "\"tolerance\":-1"),
        r#"{"frame":"Y up","checks":[]}"#.into(),
    ] {
        assert!(Plan::parse(&text).is_err(), "{text}");
    }
}

#[test]
fn rejects_coincident_supports_even_if_both_axis_lists_match() {
    let checks = Plan::parse(&json!({"frame":"Y up","checks":[
        {"label":"contact","parts":"foot.*","metric":"min","axis":"y","target":[0,0,0,0],"tolerance":0,"basis":"floor"},
        {"label":"width","parts":"foot.*","metric":"center","axis":"x","target":[-2,-2,2,2],"tolerance":0,"basis":"frame"},
        {"label":"depth","parts":"foot.*","metric":"center","axis":"z","target":[-3,-3,3,3],"tolerance":0,"basis":"frame"}
    ]}).to_string()).unwrap();
    let stand = |stations: [f32; 4]| {
        std::array::from_fn::<_, 4, _>(|i| {
            let mut item = pad(if i < 2 { -2. } else { 2. });
            item.name = format!("foot.{i}");
            item.min[2] = stations[i] - 0.5;
            item.max[2] = stations[i] + 0.5;
            item
        })
    };
    let good = checks.evaluate(&stand([-3., 3., -3., 3.]));
    assert!(good.pass);
    assert_eq!(good.supports.len(), 4);
    let stacked = checks.evaluate(&stand([-3., -3., 3., 3.]));
    assert!(!stacked.pass);
    assert_eq!(stacked.issues.len(), 2);
    assert!(stacked.issues[0].contains("identical bounds"));
}

#[test]
fn overall_extrema_measure_the_envelope_and_named_groups_still_test_each_member() {
    let mut top = pad(2.);
    top.min[1] = 4.;
    top.max[1] = 6.;
    let parts = [pad(-2.), top];
    for (metric, target) in [
        ("max", 6),
        ("min", 0),
        ("span", 6),
        ("center", 3),
        ("size", 6),
    ] {
        let group = plan(metric, json!(target)).replace("\"x\"", "\"y\"");
        let full = Plan::parse(&group.replace("*pad*", "*"))
            .unwrap()
            .evaluate(&parts);
        assert!(full.pass, "{metric}");
        assert!(full.supports.is_empty());
        if metric != "span" {
            assert!(
                !Plan::parse(&group).unwrap().evaluate(&parts).pass,
                "{metric}"
            );
        }
    }
    assert!(Plan::parse(&plan("max", json!([1, 6])).replace("*pad*", "*")).is_err());
}
