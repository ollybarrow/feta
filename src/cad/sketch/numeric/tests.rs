use super::*;
use serde_json::{json, Value};

fn run(x: Vec<f64>, constraints: Value) -> Solution {
    let indices = ["A", "B", "C"]
        .into_iter()
        .take(x.len() / 2)
        .enumerate()
        .map(|(i, name)| (name.to_string(), i))
        .collect();
    let rules = Rules::parse(constraints, &indices).unwrap();
    solve(x, &rules).unwrap()
}

#[test]
fn free_translation_is_preserved_and_redundancy_detected() {
    let s = run(
        vec![2., 4., 7., 9.],
        json!([
            {"type":"delta_u","points":["A","B"],"value_mm":15},
            {"type":"delta_u","points":["B","A"],"value_mm":-15},
            {"type":"horizontal","points":["A","B"]}
        ]),
    );
    assert_eq!(s.rank, 2);
    for (v, goal) in s.x.iter().zip([-3., 6.5, 12., 6.5]) {
        assert!((v - goal).abs() < TOLERANCE);
    }
    let free = run(vec![3., -4.], json!([]));
    assert_eq!((free.rank, free.iterations), (0, 0));
    assert_eq!(free.x, [3., -4.]);
}

#[test]
fn angles_solve_at_different_scales_and_across_the_wrap() {
    for radius in [20., 1000.] {
        for degrees in [-170., -90., 0., 30., 90., 170.] {
            let s = run(
                vec![0., 0., 20., 0., -radius, 0.],
                json!([
                    {"type":"fix","points":["A"],"at_mm":[0,0]},
                    {"type":"fix","points":["B"],"at_mm":[20,0]},
                    {"type":"distance","points":["A","C"],"value_mm":radius},
                    {"type":"angle","points":["A","B","A","C"],"value_deg":degrees}
                ]),
            );
            assert_eq!(s.rank, 6);
            assert!(
                s.residuals.iter().all(|r| r.abs() <= TOLERANCE),
                "{:?}",
                s.residuals
            );
        }
    }
}

#[test]
fn coincident_seeds_can_separate_and_conflicts_keep_residuals() {
    let s = run(
        vec![0.; 4],
        json!([
            {"type":"fix","points":["A"],"at_mm":[0,0]},
            {"type":"distance","points":["A","B"],"value_mm":8},
            {"type":"vertical","points":["A","B"]}
        ]),
    );
    assert_eq!(s.rank, 4);
    assert!(s.residuals.iter().all(|r| r.abs() <= TOLERANCE));
    let conflict = run(
        vec![5., 0.],
        json!([
            {"type":"fix","points":["A"],"at_mm":[1,0]},
            {"type":"fix","points":["A"],"at_mm":[3,0]}
        ]),
    );
    assert_eq!(conflict.rank, 2);
    assert!((conflict.x[0] - 2.).abs() < TOLERANCE);
    assert!(conflict.residuals[0].abs() > 0.99);
}

#[test]
fn moving_a_tiny_triangle_away_from_the_origin_preserves_rotation() {
    for x in [0., 1000., 10000.] {
        let s = run(
            vec![x, 0., x + 0.01, 0., x + 0.01, 0.01],
            json!([
                {"type":"fix","points":["A"],"at_mm":[x,0]},
                {"type":"distance","points":["A","B"],"value_mm":0.01},
                {"type":"distance","points":["B","C"],"value_mm":0.01},
                {"type":"distance","points":["A","C"],"value_mm":0.01414213562373095},
                {"type":"perpendicular","points":["A","B","B","C"]}
            ]),
        );
        assert_eq!(s.rank, 5);
    }
}
