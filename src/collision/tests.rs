use super::*;
use crate::model::math::{dot, sub};

const XY: [[f32; 3]; 3] = [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]];

fn mesh(triangles: impl IntoIterator<Item = [[f32; 3]; 3]>) -> Collider {
    let positions: Vec<_> = triangles.into_iter().flatten().collect();
    Collider::new(&Mesh {
        indices: (0..positions.len() as u32).collect(),
        positions,
        ..Default::default()
    })
}

fn rest(collider: &Collider) -> Posed<'_> {
    collider.posed(std::convert::identity)
}

fn check(hit: Hit, expected: f64) {
    let diff = sub(hit.a, hit.b);
    assert!((dot(diff, diff).sqrt() - expected).abs() < 1e-10, "{hit:?}");
    assert!((hit.distance - expected).abs() < 1e-10, "{hit:?}");
}

#[test]
fn edge_through_face_has_no_shared_vertices_or_touching_edges() {
    let surface = mesh([XY]);
    let needle = mesh([[[0.5, 0.5, -1.], [0.5, 0.5, 1.], [1., 0.5, 1.]]]);
    check(rest(&surface).closest(&rest(&needle), 0.).unwrap(), 0.);
    check(rest(&needle).closest(&rest(&surface), 0.).unwrap(), 0.);
}

#[test]
fn overlapping_boxes_with_separated_triangles() {
    let a = mesh([XY]);
    let b = mesh([[[2., 2., 0.], [1., 2., 0.], [2., 1., 0.]]]);
    assert!(rest(&a).closest(&rest(&b), 0.707).is_none());
    check(rest(&a).closest(&rest(&b), 0.708).unwrap(), 0.5_f64.sqrt());
}

#[test]
fn parallel_face_and_vertex_projection() {
    let a = mesh([XY]);
    let b = mesh([[[0.25, 0.5, 1.], [1., 0.5, 1.], [0.25, 1., 1.]]]);
    let hit = rest(&a).closest(&rest(&b), 1.).unwrap();
    check(hit, 1.);
    assert_eq!(hit.a[2], 0.);
    assert_eq!(hit.b[2], 1.);
    let coplanar = b.posed(|[x, y, _]| [x, y, 0.]);
    check(rest(&a).closest(&coplanar, 0.).unwrap(), 0.);
}

#[test]
fn crossing_edges_with_skew_and_coplanar_poses() {
    let a = mesh([[[-1., 0., 0.], [1., 0., 0.], [1., 0., -1.]]]);
    let b = mesh([[[0., -1., 0.], [0., 1., 0.], [0., 1., 1.]]]);
    for d in [0., 0.25] {
        let hit = rest(&a)
            .closest(&b.posed(|[x, y, z]| [x, y, z + d]), d)
            .unwrap();
        check(hit, d);
        assert_eq!(hit.a, [0.; 3]);
        assert_eq!(hit.b, [0., 0., d]);
    }
    let coplanar = b.posed(|[_, y, z]| [z + 0.25, y, 0.]);
    check(rest(&a).closest(&coplanar, 0.).unwrap(), 0.);
}

#[test]
fn degenerate_and_empty_geometry() {
    let point = mesh([[[0.; 3]; 3]]);
    let line = mesh([[[-2., 1., 0.], [2., 1., 0.], [2., 1., 0.]]]);
    check(rest(&point).closest(&rest(&line), 1.).unwrap(), 1.);
    check(rest(&point).closest(&rest(&point), 0.).unwrap(), 0.);
    assert!(rest(&line)
        .closest(&rest(&mesh([])), f64::INFINITY)
        .is_none());
    for d in [-1., f64::NAN] {
        assert!(rest(&point).closest(&rest(&point), d).is_none());
    }
}

#[test]
fn refitted_bounds_match_exhaustive_distances_after_rotation_and_translation() {
    let a = mesh((0..23).map(|i| XY.map(|[x, y, z]| [x + i as f32 * 3., y, z])));
    let b = mesh((0..18).map(|i| XY.map(|[x, y, z]| [x + i as f32 * 2., y, z])));
    let fixed = rest(&a);
    for angle in [0., 0.1, 0.2, -1., 2., 3.6_f64] {
        let (s, c) = angle.sin_cos();
        let moving = b.posed(|[x, y, z]| [x * c + 11., y + 3., x * s + z - 0.75]);
        let mut brute = Search {
            limit2: f64::INFINITY,
            epsilon2: 0.,
            points: None,
        };
        for i in 0..a.faces.len() {
            for j in 0..b.faces.len() {
                brute.triangles(fixed.face(i), moving.face(j));
            }
        }
        let distance = brute.limit2.sqrt();
        check(fixed.closest(&moving, f64::INFINITY).unwrap(), distance);
        assert!(moving.closest(&fixed, distance - 1e-5).is_none());
    }
}

#[test]
fn touching_vertices_and_inclusive_threshold_after_roundoff() {
    let a = mesh([XY]);
    let b = a.posed(|[x, y, z]| [x + 2., y, z]);
    check(rest(&a).closest(&b, 0.).unwrap(), 0.);
    let c = a.posed(|[x, y, z]| [x + 3., y + 1., z + 1.]);
    let d = 3f64.sqrt();
    check(rest(&a).closest(&c, d).unwrap(), d);
    assert!(rest(&a).closest(&c, d - f64::EPSILON).is_none());
}
