use super::*;
use std::f64::consts::PI;

fn edges(ring: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

#[test]
fn circle_chord_budget_covers_every_edge_including_closure() {
    let circle = Contour::Circle {
        center: [0.; 2],
        radius: 1.,
    };
    for tolerance in [2., 0.003, 0.000001] {
        let ring = sample(&circle, tolerance).unwrap();
        assert!(ring.len() >= 12 && ring.len().is_multiple_of(4));
        for p in [[1., 0.], [0., 1.], [-1., 0.], [0., -1.]] {
            assert!(ring.contains(&p));
        }
        for ([x, y], [u, v]) in edges(&ring) {
            assert!(x * v - y * u > 0.);
            assert!(1. - (x + u).hypot(y + v) / 2. <= tolerance);
        }
    }
    assert!(sample(&circle, 1e-10).is_err());
    assert!(sample(&circle, 0.).is_err());
}

#[test]
fn rounded_rectangle_matches_area_and_keeps_tangent_points() {
    let rect = |size, radius| Contour::Rectangle {
        center: [0.; 2],
        size,
        radius,
    };
    let tolerance = 1e-5;
    let ring = sample(&rect([8., 6.], 2.), tolerance).unwrap();
    for tangent in [[4., 1.], [2., 3.], [-2., 3.], [-4., 1.]] {
        assert!(ring.contains(&tangent));
    }
    let area = edges(&ring)
        .map(|([x, y], [u, v])| x * v - y * u)
        .sum::<f64>()
        / 2.;
    let exact = 8. * 6. - 4. * (4. - PI);
    assert!((0.0..=4. * PI * tolerance).contains(&(exact - area)));
    for (size, r, expected) in [
        ([8., 6.], 0., 4),
        ([8., 6.], 3., 14),
        ([6., 8.], 3., 14),
        ([6., 6.], 3., 12),
    ] {
        assert_eq!(sample(&rect(size, r), 1.).unwrap().len(), expected);
    }
    for r in [-1., 3.01, f64::NAN] {
        assert!(sample(&rect([8., 6.], r), tolerance).is_err());
    }
}

#[test]
fn slot_rotates_about_center_and_length_includes_both_ends() {
    let slot = |length, angle_deg| Contour::Slot {
        center: [5., 8.],
        length,
        width: 2.,
        angle_deg,
    };
    let ring = sample(&slot(6., -270.), 0.001).unwrap();
    assert_eq!(ring[0], [5., 11.]);
    assert!(ring.contains(&[5., 5.]));
    assert!(ring.contains(&[4., 10.]));
    let angled = sample(&slot(6., 30.), 0.001).unwrap();
    assert!((angled[0][0] - 5. - 1.5 * 3_f64.sqrt()).abs() < 1e-14);
    assert!((angled[0][1] - 9.5).abs() < 1e-14);
    assert!(sample(&slot(1., 0.), 0.001).is_err());
    assert!(sample(&slot(6., f64::INFINITY), 0.001).is_err());
}

#[test]
fn polygon_strips_a_single_closing_point() {
    let polygon = |points| Contour::Polygon { points };
    let [a, b, c] = [[0., 0.], [1., 0.], [0., 1.]];
    assert_eq!(
        sample(&polygon(vec![a, b, c, a]), 0.001).unwrap(),
        [a, b, c]
    );
    assert!(sample(&polygon(vec![a, b, b, c]), 0.001).is_err());
    assert!(sample(&polygon(vec![a, b, a]), 0.001).is_err());
    assert!(sample(&polygon(vec![a, b, [1., 1.1e9]]), 0.001).is_err());
}
