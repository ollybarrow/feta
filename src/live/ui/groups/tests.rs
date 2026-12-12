use super::*;

fn node(name: &str, x: f32, width: f32) -> LivePart {
    LivePart {
        name: name.into(),
        center: [x, 0., 0.],
        extent: [width; 3],
    }
}

fn verify_partition(nodes: &[LivePart], owners: &HashMap<String, usize>) -> Vec<Group> {
    let bundles = groups(nodes, owners);
    assert_eq!(bundles, groups(nodes, owners));
    let mut seen = vec![false; nodes.len()];
    for g in &bundles {
        assert!(!g.indices.is_empty());
        for &id in &g.indices {
            assert!(!std::mem::replace(&mut seen[id], true));
            assert_eq!(g.owner, owners.get(&nodes[id].name).copied());
            for k in 0..3 {
                let radius = (nodes[id].center[k] - g.center[k]).abs() + 0.5 * nodes[id].extent[k];
                assert!(radius <= 0.5 * g.extent[k] + 1e-4);
            }
        }
    }
    assert!(seen.into_iter().all(|hit| hit));
    bundles
}

#[test]
fn keeps_instances_distinct_and_leaves_repairs_unassigned() {
    let owners = HashMap::from([("前輪.01".into(), 2), ("body".into(), 0)]);
    let nodes = [
        node("前輪.01", 0., 1.),
        node("前輪.01", 4., 1.),
        node("前輪.fix", 4., 1.),
        node("body", 4., 1.),
    ];
    assert!(verify_partition(&[], &owners).is_empty());
    let g = verify_partition(&nodes, &owners);
    assert!(g.iter().any(|b| b.owner.is_none() && b.indices == [2]));
}

#[test]
fn orders_large_separated_assemblies_before_small_detail() {
    let owners = HashMap::new();
    let mut nodes = vec![
        node("shell", 0., 2.),
        node("trim", 0., 1.),
        node("panel", 6., 3.),
    ];
    nodes.extend((0..12).map(|i| node(&format!("pin.{i}"), i as f32 * 0.01, 0.01)));
    let g = verify_partition(&nodes, &owners);
    assert!(g[0].indices.contains(&2));
    assert!(g[1].indices.contains(&0));
    assert!(g.iter().any(|b| b.indices.len() > 1));
}

#[test]
fn scales_bundles_with_detail_and_preserves_complete_coverage() {
    for (n, range) in [
        (24, 16..=20),
        (50, 29..=34),
        (507, 105..=150),
        (2048, 150..=300),
    ] {
        let nodes: Vec<_> = (0..n)
            .map(|i| node(&format!("spot.{i}"), (i % 35) as f32, 1.))
            .collect();
        let bundles = verify_partition(&nodes, &HashMap::new());
        assert!(range.contains(&bundles.len()));
    }
}

#[test]
fn neighboring_numbered_parts_keep_their_stem_and_full_bounds() {
    let mut nodes = vec![
        node("spoke.01", 0., 2.),
        node("spoke.02", 1., 2.),
        node("trim", 0.4, 0.1),
    ];
    nodes.extend((0..5).map(|n| node("plate", 8. + 10. * n as f32, 1.)));
    let bundles = verify_partition(&nodes, &HashMap::new());
    let pair = bundles.iter().find(|g| g.indices == [0, 1]).unwrap();
    assert_eq!(pair.extent, [3., 2., 2.]);
    assert_eq!(pair.center, [0.5, 0., 0.]);
}
