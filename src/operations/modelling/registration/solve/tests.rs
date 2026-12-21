use super::*;
use crate::model::math::unit;
use std::f64::consts::{PI, TAU};

const CORNERS: [V; 4] = [
    [-0.05, -0.03, 0.003],
    [0.05, -0.03, 0.003],
    [0.05, 0.03, 0.003],
    [-0.05, 0.03, 0.003],
];

fn map(points: &[V], f: impl Fn(V) -> V) -> Vec<Pair> {
    points
        .iter()
        .map(|&source| Pair {
            source,
            target: f(source),
        })
        .collect()
}

fn error(a: V, b: V) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

fn proper(pose: Pose) {
    let [a, b, c] = pose.rotation;
    assert!((dot(cross(a, b), c) - 1.).abs() < 1e-12);
    for r in pose.rotation {
        assert!((dot(r, r) - 1.).abs() < 1e-12);
    }
    assert!(dot(a, b).abs() < 1e-12);
}

#[test]
fn seeded_rotations_recover_held_out_points_even_for_planes_and_half_turns() {
    let mut state = 1234567_u32;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        state as f64 / u32::MAX as f64 - 0.5
    };
    for i in 0..96 {
        let axis = unit([random(), random(), random()]).unwrap();
        let offset = [random(), random(), random()];
        let angle = if i % 4 < 2 { PI } else { TAU * random() };
        let (s, c) = angle.sin_cos();
        let transform = |p| {
            add(
                offset,
                add(
                    add(scale(p, c), scale(cross(axis, p), s)),
                    scale(axis, dot(axis, p) * (1. - c)),
                ),
            )
        };
        let mut points = CORNERS.to_vec();
        if i % 2 == 1 {
            points.extend([[0.003, 0.052, -0.037], [-0.081, -0.064, -0.015]]);
        }
        let pose = solve(&map(&points, transform)).unwrap();
        proper(pose);
        for p in [[0., 0., 0.], [0.05, 0.03, -0.003], [-0.045, 0.06, 0.02]] {
            assert!(error(pose.point(p), transform(p)) < 1e-12, "{i}: {pose:?}");
        }
    }
}

#[test]
fn fixed_scale_fit_averages_noisy_landmarks() {
    // Equal, opposite errors on each observation leave both centroids
    // and the optimum orientation unchanged. A scale bias must remain.
    let transform = |[x, y, z]: V| [0.01 - y, 0.03 + z, 0.04 - x];
    let mut pairs = map(&CORNERS, transform);
    let centroid = [0., 0., 0.003];
    for pair in &mut pairs {
        pair.target = transform(add(centroid, scale(sub(pair.source, centroid), 1.02)));
    }
    let mut noisy = vec![];
    for Pair { source, target } in pairs {
        for sign in [-1., 1.] {
            noisy.push(Pair {
                source,
                target: add(target, scale([0.0003, -0.0001, 0.0002], sign)),
            });
        }
    }
    let pose = solve(&noisy).unwrap();
    proper(pose);
    assert!(error(pose.point(centroid), transform(centroid)) < 1e-14);
    for p in CORNERS {
        assert!(error(pose.point(p), transform(p)) < 1e-14);
    }
}

#[test]
fn small_triad_at_large_offset_preserves_a_quarter_turn() {
    let a = 1e8;
    let step = 2_f64.powi(-12);
    let points = [[a, a, a], [a + step, a, a], [a, a + step, a]];
    let pairs = map(&points, |[x, y, z]| [-y + 8., x - 16., z]);
    let pose = solve(&pairs).unwrap();
    assert_eq!(pose.rotation, [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]]);
    for p in pairs {
        assert_eq!(pose.point(p.source), p.target);
    }
}

#[test]
fn underconstrained_and_nearly_collinear_clouds_fail_on_either_side() {
    let pairs = map(&CORNERS, |p| p);
    assert!(solve(&pairs[..2]).is_err());
    for dy in [0., 1e-11] {
        let line = [[0.; 3], [1., 0., 0.], [2., dy, 0.], [3., 0., 0.]];
        let mut pairs = map(&line, |p| p);
        for (pair, corner) in pairs.iter_mut().zip(CORNERS) {
            pair.target = corner;
        }
        assert!(solve(&pairs).unwrap_err().contains("source"));
        for p in &mut pairs {
            std::mem::swap(&mut p.source, &mut p.target);
        }
        assert!(solve(&pairs).unwrap_err().contains("target"));
    }
    assert!(solve(&map(&CORNERS, |_| [1.; 3])).is_err());
}

#[test]
fn reflections_cannot_be_fit_and_tied_best_rotations_are_rejected() {
    let mirror = |[x, y, z]: V| [x, y, -z];
    let mut points = [
        [1., 0., 0.],
        [-1., 0., 0.],
        [0., 1., 0.],
        [0., -1., 0.],
        [0., 0., 1.],
        [0., 0., -1.],
    ];
    assert!(solve(&map(&points, mirror)).unwrap_err().contains("unique"));
    points[4][2] = 0.4;
    points[5][2] = -0.4;
    let pose = solve(&map(&points, mirror)).unwrap();
    proper(pose);
    assert!(error(pose.point(points[4]), mirror(points[4])) > 0.79);
}
