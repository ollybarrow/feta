use super::*;

fn cable<'a>(name: &'a str, points: &'a [V]) -> Cable<'a> {
    Cable {
        name,
        points,
        radius: 0.5,
        ignore: &[],
    }
}

#[test]
fn finite_segments_include_interiors_endpoints_and_parallel_cases() {
    let a = [0.; 3];
    let b = [10., 0., 0.];
    for (c, d, squared) in [
        ([5., -5., 0.], [5., 5., 0.], 0.),
        ([5., -5., 2.], [5., 5., 2.], 4.),
        ([12., -4., 0.], [12., 5., 0.], 4.),
        ([7., 3., 0.], [3., 3., 0.], 9.),
        ([7., 0., 0.], [12., 0., 0.], 0.),
        ([13., 1., 0.], [13., 1., 0.], 10.),
        ([0., 1e-9, 0.], [10., -1e-9, 0.], 0.),
    ] {
        assert!((segment_gap2(a, b, c, d) - squared).abs() < 1e-12);
        assert!((segment_gap2(d, c, b, a) - squared).abs() < 1e-12);
    }
}

#[test]
fn checks_route_bends_and_chunk_boundaries_once_per_wire_pair() {
    let points: Vec<_> = (0..18).map(|x| [f64::from(x), 10., 0.]).collect();
    // Cross the first segment of the second block.
    let crossing = [[8.5, 0., 0.], [8.5, 20., 0.]];
    let mut pair = [cable("red", &points), cable("blue", &crossing)];
    pair[0].radius = 0.7;
    let warnings = check(&pair, &[], 0.);
    assert_eq!(warnings.len(), 1);
    for text in ["red", "blue", "overlap", "1.200 mm"] {
        assert!(warnings[0].contains(text));
    }
}

#[test]
fn measured_gap_passes_at_exact_clearance() {
    let pair = [
        cable("a", &[[0.; 3], [5., 0., 0.]]),
        cable("b", &[[2., 1.25, 0.], [8., 1.25, 0.]]),
    ];
    assert!(check(&pair, &[], 0.25).is_empty());
    let warnings = check(&pair, &[], 0.5);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("0.250 mm clearance"));
}

#[test]
fn segment_box_distance_handles_corners_and_flat_obstacles() {
    let bounds = Bounds::of([[0.; 3], [1., 1., 0.]]);
    let close = box_gap2([1., 2., 0.], [2., 1., 0.], bounds);
    assert!((close - 0.5).abs() < 1e-12);
    assert_eq!(box_gap2([0.5, 0.5, -8.], [0.5, 0.5, 8.], bounds), 0.);
    assert_eq!(box_gap2([-1., 2., 1.], [-1., 2., 1.], bounds), 3.);
}

#[test]
fn boxes_are_in_millimetres_and_exclusions_apply_per_wire() {
    let obstacle = Mesh {
        name: "panel".into(),
        positions: vec![[0.012, 0.01, 0.01], [0.018, 0.03, 0.03]],
        ..Mesh::default()
    };
    let ignore = ["panel".to_owned()];
    let mut pair = [
        cable("anchor", &[[0., 11., 12.], [50., 11., 12.]]),
        cable("crossing", &[[0., 22., 12.], [50., 22., 12.]]),
    ];
    pair[0].ignore = &ignore;
    let warnings = check(&pair, &[&obstacle], 0.);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("crossing"));
    assert!(warnings[0].contains("panel"));
    assert!(warnings[0].contains("bounding box"));
}

#[test]
fn bounded_work_and_reports_disclose_truncation() {
    let cables: Vec<_> = (0..12)
        .map(|_| cable("conflict", &[[0.; 3], [3., 0., 0.]]))
        .collect();
    let warnings = check(&cables, &[], 0.);
    assert_eq!(warnings.len(), MAX_WARNINGS + 1);
    assert!(warnings.last().unwrap().contains("stopped"));
    let mut checks = Checks {
        remaining: 1,
        warnings: vec![],
    };
    assert!(checks
        .scan(&cables, &[], 0.)
        .unwrap_err()
        .contains("incomplete"));
}
