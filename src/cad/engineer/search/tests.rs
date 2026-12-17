use super::*;
use serde_json::json;

fn search() -> Search {
    Search::new(
        serde_json::from_value(json!({"x":{"min":1,"max":9,"step":2}})).unwrap(),
        &json!({"x":2}),
    )
    .unwrap()
}

#[test]
fn improving_residual_predicts_a_larger_step() {
    let mut s = search();
    for (v, penalty) in [(2., 0.75), (4., 0.5)] {
        let t = s.next().unwrap();
        assert_eq!(t.parameters["x"], v);
        s.record(
            t,
            Score {
                failures: 1,
                penalty,
            },
        );
    }
    let projected = s.next().unwrap();
    assert_eq!(projected.method, "extrapolate");
    assert_eq!(projected.parameters["x"], 8.);
}

#[test]
fn visits_both_bounds_once_on_plateaus() {
    let mut s = search();
    let mut values = Vec::new();
    while let Some(t) = s.next() {
        values.push(t.parameters["x"]);
        s.record(
            t,
            Score {
                failures: 1,
                penalty: 1.,
            },
        );
    }
    assert_eq!(values, [2., 4., 1., 6., 8., 9.]);
}
