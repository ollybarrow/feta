use super::*;
use std::f64::consts::PI;

const O: V = [0.; 3];
const X: V = [1., 0., 0.];
const Y: V = [0., 1., 0.];
const Z: V = [0., 0., 1.];
const NX: V = [-1., 0., 0.];
const NY: V = [0., -1., 0.];

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-7, "{a} vs {b}");
}

fn verify(route: &Route, start: V, exit: V, end: V, last: V) {
    let p = &route.points;
    assert!((2..=1024).contains(&p.len()));
    assert_eq!(p[0], start);
    assert_eq!(*p.last().unwrap(), end);
    close(dot(unit(sub(p[1], start)).unwrap(), exit), 1.);
    close(dot(unit(sub(p[p.len() - 2], end)).unwrap(), last), 1.);
    for p in p.windows(3) {
        let a = unit(sub(p[1], p[0])).unwrap();
        let b = unit(sub(p[2], p[1])).unwrap();
        assert!(dot(a, b) > 0.95);
    }
    let polyline = p.windows(2).map(|w| norm(sub(w[1], w[0]))).sum::<f64>();
    assert!(polyline <= route.length + EPS && polyline > 0.997 * route.length);
}

#[test]
fn direct_wire_can_be_shorter_than_two_leads() {
    let end = scale(X, 2.);
    let r = build(O, X, end, NX, &[], 4., 4., 1.).unwrap();
    verify(&r, O, X, end, NX);
    assert_eq!(r.points, vec![O, end]);
    assert_eq!(r.min_bend, None);
    close(r.length, 2.);
}

#[test]
fn tangent_quarter_circle_has_exact_radius_and_length() {
    let end = [30., 40., 0.];
    let r = build(O, X, end, NY, &[[30., 0., 0.]], 5., 10., 1.).unwrap();
    verify(&r, O, X, end, NY);
    assert!(r.warnings.is_empty());
    close(r.min_bend.unwrap(), 10.);
    close(r.length, 50. + 5. * PI);
    for &p in &r.points[1..r.points.len() - 1] {
        close(norm(sub(p, [20., 10., 0.])), 10.);
    }
}

#[test]
fn adjacent_fillets_share_the_span_and_warn_once() {
    let end = [6., 0., 0.];
    let r = build(O, Y, end, Y, &[], 5., 4., 1.).unwrap();
    verify(&r, O, Y, end, Y);
    close(r.min_bend.unwrap(), 3.);
    close(r.length, 12. + 3. * PI);
    assert_eq!(r.warnings.len(), 1);
}

#[test]
fn angled_spatial_route_preserves_pin_directions() {
    let end = [80., 40., 60.];
    let guides = [[30., 0., 0.], [60., 30., 0.], [80., 40., 40.]];
    let r = build(O, X, end, scale(Z, -1.), &guides, 5., 4., 1.).unwrap();
    verify(&r, O, X, end, scale(Z, -1.));
    assert!(r.warnings.is_empty());
}

#[test]
fn impossible_folds_and_duplicate_guides_fail() {
    for guides in [
        vec![[1., 0., 0.], [1., 0., 0.]],
        vec![[20., 0., 0.], [5., 0., 0.]],
        vec![[f64::NAN, 0., 0.]],
        vec![[1., 2., 3.]; 65],
    ] {
        assert!(build(O, X, [40., 0., 0.], NX, &guides, 4., 4., 1.).is_err());
    }
    assert!(build(O, X, O, Y, &[], 4., 4., 1.).is_err());
    assert!(build(O, Y, [0.5, 0., 0.], Y, &[], 4., 4., 1.).is_err());
    assert!(build(O, Y, [1., 0., 0.], Y, &[], 4., 4., 1.).is_err());
    assert!(build(O, X, [10., 0., 0.], X, &[], 4., 4., 1.).is_err());
}

#[test]
fn crossing_requires_space_in_the_third_dimension() {
    let guides = |z| [[30., 0., 0.], [30., 30., z], [15., 30., z]];
    assert!(build(O, X, [15., -10., 0.], Y, &guides(0.), 4., 4., 1.).is_err());
    assert!(build(O, X, [15., -10., 3.], Y, &guides(3.), 4., 4., 1.).is_ok());
}

#[test]
fn longest_guide_list_stays_within_loft_budget() {
    let guides: Vec<_> = (0..64)
        .map(|i| [if i % 2 == 0 { 150. } else { 0. }, 7. * i as f64, 0.])
        .collect();
    let end = [0., 460., 0.];
    let r = build(O, X, end, NY, &guides, 5., 3., 1.).unwrap();
    verify(&r, O, X, end, NY);
}
