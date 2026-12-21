use super::*;
use crate::{animation::rotate, model::math::unit, motion::transform::spin};

const Z: V = [0., 0., 1.];

fn close(a: V, b: V) {
    for (x, y) in a.into_iter().zip(b) {
        assert!((x - y).abs() <= 1e-12, "{a:?} vs {b:?}");
    }
}

#[test]
fn corner_reaches_its_widest_span_between_both_keyed_poses() {
    let bounds = Bounds {
        lo: [1., -2., -1.],
        hi: [3., -1., 1.],
    };
    let pivot = [1., 0., 3.];
    assert_eq!(radius(bounds, pivot, Z), 8f64.sqrt());
    let rest = swept(bounds, pivot, Z, 0., 0.);
    assert_eq!(rest.lo, bounds.lo);
    assert_eq!(rest.hi, bounds.hi);
    let turned = swept(bounds, pivot, Z, 90., 90.);
    close(turned.lo, [2., 0., -1.]);
    close(turned.hi, [3., 2., 1.]);
    let arc = swept(bounds, pivot, Z, 0., 90.);
    close(arc.lo, [1., -2., -1.]);
    close(arc.hi, [1. + 8f64.sqrt(), 2., 1.]);
    assert!(arc.contains([3.5, 0., 0.]));
    assert!(!rest.contains([3.5, 0., 0.]) && !turned.contains([3.5, 0., 0.]));
}

#[test]
fn signed_degrees_take_the_authored_arc_in_both_directions() {
    let p = [1., 0., 3.];
    let bounds = Bounds { lo: p, hi: p };
    for (from, to) in [(-170., 170.), (170., -170.)] {
        let arc = swept(bounds, [0.; 3], Z, from, to);
        close(arc.lo, [170f64.to_radians().cos(), -1., 3.]);
        close(arc.hi, [1., 1., 3.]);
    }
    let arc = swept(bounds, [0.; 3], Z, -180., 180.);
    close(arc.lo, [-1., -1., 3.]);
    close(arc.hi, [1., 1., 3.]);
    assert_eq!(radius(bounds, p, Z), 0.);
}

#[test]
fn analytic_box_matches_dense_quaternion_poses_for_oblique_pivots() {
    let pivot = [-0.8, 1.3, -2.];
    let bounds = Bounds {
        lo: [-3.2, 0.4, 0.5],
        hi: [0.75, 1.3, 2.4],
    };
    for axis in [[2., -1., 5.], [-1., 3., -2.], [0., -1., 0.]].map(|v| unit(v).unwrap()) {
        for (a, b) in [
            (-171., -52.),
            (179., 18.),
            (63., -146.),
            (19., 19.),
            (349., 422.),
            (-1050., -1125.),
            (1860., 2250.),
        ] {
            let arc = swept(bounds, pivot, axis, a, b);
            let mut sampled = Bounds {
                lo: [f64::INFINITY; 3],
                hi: [f64::NEG_INFINITY; 3],
            };
            // Compare against the rig's quaternion path, including both ends.
            for j in 0..=2048 {
                let q = spin(axis, a + (b - a) * f64::from(j) / 2048.);
                for corner in corners(bounds) {
                    sampled.include(add(pivot, rotate(q, sub(corner, pivot))));
                }
            }
            for i in 0..3 {
                assert!(arc.lo[i] <= sampled.lo[i] + 1e-12);
                assert!(arc.hi[i] >= sampled.hi[i] - 1e-12);
                assert!(sampled.lo[i] - arc.lo[i] < 2e-5);
                assert!(arc.hi[i] - sampled.hi[i] < 2e-5);
            }
        }
    }
}
