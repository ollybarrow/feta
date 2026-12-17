use super::*;
use crate::{exchange::Format, model::generate};
use std::f64::consts::TAU;

fn tie() -> Tie {
    Tie {
        name: "T1".into(),
        wires: vec!["signal".into(), "return".into()],
        at: 0.25,
        color: None,
        width_mm: None,
    }
}

#[test]
fn reversed_polarity_stadium_is_closed_and_lengths_follow_arclength() {
    let a = [[0., 0., 0.], [3., 0., 0.], [40., 0., 0.]];
    let b = [[40., 0., 5.], [0., 0., 5.]];
    let (parts, report) = build(&tie(), &[("signal", &a, 1.), ("return", &b, 1.)]).unwrap();
    let center: V = serde_json::from_value(report["center_mm"].clone()).unwrap();
    assert!(length(sub(center, [10., 0., 2.5])) < 1e-9);
    let expected = 10. + TAU * 1.25;
    assert!((report["length_mm"].as_f64().unwrap() - expected).abs() < 0.04);
    assert_eq!(parts.len(), 2);
    let meshes = parts
        .iter()
        .map(|p| generate(p).unwrap())
        .collect::<Vec<_>>();
    Format::Step
        .encode(&meshes.iter().collect::<Vec<_>>())
        .unwrap();
}

#[test]
fn vertical_axis_and_mixed_sizes() {
    let a = [[0., 0., 0.], [0., 40., 0.]];
    let b = [[0., 0., 4.], [0., 10., 4.], [0., 40., 3.]];
    let (parts, report) = build(&tie(), &[("signal", &a, 0.5), ("return", &b, 1.2)]).unwrap();
    assert!(report["center_mm"][2].as_f64().unwrap() > 2.);
    for p in &parts {
        generate(p).unwrap();
    }
}

#[test]
fn requires_distinct_named_wires_and_a_single_parallel_pass() {
    let a = [[0., 0., 0.], [40., 0., 0.]];
    let test = |t: &Tie, b: &[V]| build(t, &[("signal", &a, 1.), ("return", b, 1.)]).unwrap_err();
    for at in [0., 0.01, 1., 2.] {
        test(&Tie { at, ..tie() }, &a);
    }
    let mut t = tie();
    t.wires[1] = "signal".into();
    assert!(test(&t, &a).contains("repeated"));
    t.wires[1] = "unknown".into();
    assert!(test(&t, &a).contains("unknown"));
    test(&tie(), &[[0., 0., 1.], [10., 0., 1.]]);
    test(&tie(), &[[0., 0., 1.], [40., 0., 50.]]);
    test(
        &tie(),
        &[[0., 0., 1.], [40., 0., 1.], [0., 0., 2.], [40., 0., 2.]],
    );
}
