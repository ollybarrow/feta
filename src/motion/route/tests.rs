use super::*;
use space::Wall;

#[test]
fn slab_intersection_handles_parallel_tangent_reverse_and_near_miss_segments() {
    let wall = Bounds {
        lo: [1.; 3],
        hi: [2.; 3],
    };
    assert_eq!(wall.entry([0., 1., 1.], [4., 1., 1.]), Some(0.25));
    assert_eq!(wall.entry([4., 1., 1.], [0., 1., 1.]), Some(0.5));
    assert_eq!(wall.entry([0., 2., 1.], [2., 0., 1.]), Some(0.5));
    assert_eq!(wall.entry([0., 1., 1.], [1.; 3]), Some(1.));
    assert_eq!(wall.entry([1.; 3], [1.; 3]), Some(0.));
    assert_eq!(wall.entry([0., 2.001, 1.], [4., 2.001, 1.]), None);
    assert_eq!(wall.entry([0., 1.99, 1.], [1.99, 0., 1.]), None);
    assert_eq!(wall.entry([0., 1., 1.], [0.999, 1., 1.]), None);
}

#[test]
fn configuration_space_uses_the_reflected_asymmetric_payload() {
    let payload = Bounds {
        lo: [-4., 0., 1.],
        hi: [-1., 2., 5.],
    };
    let fixed = Bounds {
        lo: [1., 1., 2.],
        hi: [3., 2., 3.],
    };
    let blocked = fixed.forbidden(payload, 0.25);
    assert_eq!(blocked.lo, [1.75, -1.25, -3.25]);
    assert_eq!(blocked.hi, [7.25, 2.25, 2.25]);
    assert!(!blocked.contains([0.; 3]));
    assert!(blocked.contains([7., 0., 0.]));
}

#[test]
fn a_detour_can_encounter_a_second_wall_that_the_original_leg_missed() {
    let wall = |lo, hi| Wall {
        moving: "tray",
        fixed: "post",
        bounds: Bounds { lo, hi },
    };
    let walls = [
        wall([2., -1., -1.], [3., 2., 2.5]),
        wall([1., 1., -1.], [1.6, 3., 2.]),
    ];
    let limits = Bounds {
        lo: [0.; 3],
        hi: [4., 4., 3.],
    };
    let start = [0.; 3];
    let end = [4., 0., 0.];
    assert!(walls[1].bounds.entry(start, end).is_none());
    let mut budget = Budget {
        probes: 0,
        expanded: 0,
    };
    let solve = |walls: &[Wall], budget: &mut Budget| {
        let layers = Layers {
            slides: vec![walls.to_vec()],
            angles: vec![0.],
            turns: vec![],
            limits,
            pad: 0.01,
            max_guard: 0.,
            radius: 0.,
        };
        search::leg(
            layers.node(start, 0.),
            layers.node(end, 0.),
            &layers,
            budget,
        )
        .unwrap()
        .path
        .iter()
        .map(|n| n.offset)
        .collect::<Vec<_>>()
    };
    let attempted = solve(&walls[..1], &mut budget);
    assert!(attempted
        .windows(2)
        .any(|p| walls[1].bounds.entry(p[0], p[1]).is_some()));
    let path = solve(&walls, &mut budget);
    assert_eq!(path[0], start);
    assert_eq!(path.last(), Some(&end));
    assert!(path.len() >= 4);
    for segment in path.windows(2) {
        assert!(limits.contains(segment[0]));
        for w in &walls {
            assert!(w.bounds.entry(segment[0], segment[1]).is_none());
        }
    }
    assert_eq!(path, solve(&walls, &mut budget));
}

#[test]
fn a_route_through_a_gap_between_two_moving_parts_stays_direct() {
    let bounds = |z| Bounds {
        lo: [0., 0., z],
        hi: [0.2, 0.2, z + 0.2],
    };
    let mut boxes = BTreeMap::from([
        ("A".to_string(), bounds(-1.)),
        ("B".to_string(), bounds(1.)),
    ]);
    boxes.insert(
        "Post".into(),
        Bounds {
            lo: [1., 0., -0.2],
            hi: [1.2, 0.2, 0.2],
        },
    );
    let mesh = crate::model::Mesh::default();
    let targets = Targets::Imported(boxes.keys().map(|n| (n.as_str(), &mesh)).collect());
    let input = json!({"parts":["A","B"],"waypoints":[[2,0,0],[0,0,0]],"clearance":0.01});
    let route = solve(Request::parse(&input).unwrap(), targets, boxes.clone()).unwrap();
    assert_eq!(route.report["direct"], true);
    assert_eq!(route.report["length"], 4.);
    assert_eq!(route.report["waypointIndices"], json!([1, 2]));
    assert_eq!(route.motion["joints"][0]["keys"][1], json!([1.5, 2.]));
}

#[test]
fn transfer_demo_finds_a_clear_route_where_a_direct_slide_fails() {
    let scene =
        serde_json::from_str(include_str!("../../../examples/motion/transfer.json")).unwrap();
    let source = Snapshot {
        scene,
        groups: Default::default(),
    };
    let request =
        serde_json::from_str(include_str!("../../../examples/motion/transfer-route.json")).unwrap();
    let proposal = native(&source, &request).unwrap();
    assert_eq!(proposal.report["direct"], false);
    assert!(proposal.report["length"].as_f64().unwrap() > 0.732);
    assert!(proposal.report["path"].as_array().unwrap().len() >= 6);
    let bake = |motion: &Value| {
        crate::motion::animate(&source, motion, &Default::default(), false, false).unwrap()
    };
    let result = bake(&proposal.motion);
    assert!(result.model.is_some());
    assert_eq!(result.report["attempts"][0]["checks"][0]["pass"], true);
    let mut straight = proposal.motion;
    for joint in straight["joints"].as_array_mut().unwrap() {
        let keys = joint["keys"].as_array_mut().unwrap();
        keys.drain(1..keys.len() - 1);
    }
    let blocked = bake(&straight);
    assert!(blocked.model.is_none());
    assert_eq!(
        blocked.report["attempts"][0]["checks"][0]["nearest"]["distance"],
        0.
    );
}

#[test]
fn a_far_station_does_not_inflate_the_guard_for_nearby_parts() {
    let cube = |z| Bounds {
        lo: [0., 0., z],
        hi: [0.04, 0.04, z + 0.04],
    };
    let boxes = BTreeMap::from([
        ("Pod".into(), cube(0.)),
        ("Rail".into(), cube(0.0425)),
        ("Far".into(), cube(1000.)),
    ]);
    let mesh = crate::model::Mesh::default();
    let targets = Targets::Imported(["Pod", "Rail", "Far"].map(|k| (k, &mesh)).into());
    let input = json!({"parts":["Pod"],"waypoints":[[0.2,0,0]],"clearance":0.002});
    let route = solve(Request::parse(&input).unwrap(), targets, boxes).unwrap();
    assert_eq!(route.report["direct"], true);
}

#[test]
fn orientation_controls_must_be_named() {
    for value in [Value::Null, json!([[0, 0, 0], [0, 1, 0], [90], null])] {
        let input = json!({"parts":["part"],"waypoints":[[1,0,0]],"turn":value,"clearance":0.});
        assert!(Request::parse(&input).is_err());
    }
}
