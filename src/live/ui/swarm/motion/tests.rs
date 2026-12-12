use super::*;

#[test]
fn scrubbing_reconstructs_all_and_only_the_real_parts() {
    let nodes: Vec<_> = (0..507)
        .map(|i| LivePart {
            name: format!("part.{i}"),
            center: [i as f32 * 0.01, 0., 0.],
            extent: [0.1; 3],
        })
        .collect();
    let owners = nodes
        .iter()
        .take(498)
        .enumerate()
        .map(|(i, n)| (n.name.clone(), i % 4))
        .collect();
    let plan = Plan::new(&nodes, owners);
    assert_eq!(plan.owners, [0, 1, 2, 3]);
    let start = plan.sample(&nodes, 0.);
    assert!(start.poses.iter().all(|p| *p == [0.; 4]));
    assert!(start.pointers.is_empty());
    let halfway = plan.sample(&nodes, 0.5);
    assert!((1..507).contains(&halfway.installed));
    assert!(halfway.pointers.len() > 4);
    let end = plan.sample(&nodes, 1.);
    assert!(end.poses.iter().all(|p| *p == PLACED));
    assert!(end.pointers.is_empty());
    assert_eq!(end.installed, 507);
    assert_eq!(plan.sample(&nodes, 0.5).poses, halfway.poses);
    let mut n = 0;
    for frame in 0..=299 {
        let sample = plan.sample(&nodes, frame as f32 / 299.);
        assert!(sample.installed >= n);
        n = sample.installed;
        assert!(sample
            .poses
            .iter()
            .all(|p| (0.0..=1.).contains(&p[3]) && p.iter().all(|v| v.is_finite())));
    }
}
