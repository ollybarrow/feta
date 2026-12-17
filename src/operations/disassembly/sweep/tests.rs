use super::*;

fn cuboid(min: [f32; 3], max: [f32; 3]) -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..8 {
        mesh.positions.push(std::array::from_fn(|j| {
            if i & (1 << j) == 0 {
                min[j]
            } else {
                max[j]
            }
        }));
    }
    for axis in 0..3 {
        let (x, y, z) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3), 1 << axis);
        mesh.indices.extend([
            0,
            y,
            x + y,
            0,
            x + y,
            x,
            z,
            z + x,
            z + x + y,
            z,
            z + x + y,
            z + y,
        ]);
    }
    mesh
}

#[test]
fn axial_contact_and_transpose_share_a_single_traversal() {
    let part = cuboid([0.; 3], [1.; 3]);
    for axis in 0..3 {
        let mut lo = [0.; 3];
        let mut hi = [1.; 3];
        lo[axis] = 1.;
        hi[axis] = 2.;
        let other = cuboid(lo, hi);
        let mut sweeps = Sweeps::new(vec![&part, &other]).unwrap();
        assert!(sweeps.blocked(0, 1, axis, true).unwrap());
        let count = sweeps.visits;
        assert!(!sweeps.blocked(0, 1, axis, false).unwrap());
        assert!(sweeps.blocked(1, 0, axis, false).unwrap());
        assert!(!sweeps.blocked(1, 0, axis, true).unwrap());
        assert_eq!(count, sweeps.visits);
        for positive in [true, false] {
            assert!(!sweeps.blocked(0, 1, (axis + 1) % 3, positive).unwrap());
        }
    }
}

#[test]
fn concave_projections_do_not_fill_their_bounding_box() {
    let pin = cuboid([-1., -1., -2.], [1., 1., -1.]);
    let mut frame = Mesh::default();
    for (x0, y0, x1, y1) in [
        (-2., -2., -1., 2.),
        (1., -2., 2., 2.),
        (-1., 1., 1., 2.),
        (-1., -2., 1., -1.),
    ] {
        let piece = cuboid([x0, y0, 0.], [x1, y1, 1.]);
        let base = frame.positions.len() as u32;
        frame.positions.extend(piece.positions);
        frame.indices.extend(piece.indices.iter().map(|i| i + base));
    }
    let wide = cuboid([-1., -1., -2.], [1.01, 1., -1.]);
    let mut sweep = Sweeps::new(vec![&pin, &frame, &wide]).unwrap();
    assert!(!sweep.blocked(0, 1, 2, true).unwrap());
    assert!(sweep.blocked(2, 1, 2, true).unwrap());
    assert!(!sweep.blocked(2, 1, 2, false).unwrap());
}

#[test]
fn projected_edges_and_vertices_need_interior_overlap() {
    let a = [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]];
    let tol = [1e-7; 3];
    let edge = [[2., 2., 10.], [2., 0., 10.], [0., 2., 10.]];
    let vertex = [[1., 1., 10.], [2., 2., 10.], [2., 1., 10.]];
    assert_eq!(directions(a, edge, tol), 0);
    assert_eq!(directions(a, vertex, tol), 0);
    let near = edge.map(|[x, y, z]| [x - 1e-8, y, z]);
    assert_eq!(directions(a, near, tol), 0);
    let overlap = edge.map(|[x, y, z]| [x - 1e-4, y, z]);
    assert_eq!(directions(a, overlap, tol), PLUS);
    let parallel = [[0., 2., 4.], [2., 0., 4.], [0., 0., 4.]];
    assert_eq!(directions(a, parallel, tol), PLUS);
    assert_eq!(directions(parallel, a, tol), MINUS);
}

#[test]
fn proper_edge_crossings_and_sloped_coplanar_faces() {
    // Neither projected triangle contains any vertex of the other.
    let a = [[-2., -1., 0.], [2., -1., 0.], [0., 2., 0.]];
    let b = [[-2., 1., 1.], [2., 1., 1.], [0., -2., 1.]];
    let tol = [1e-8; 3];
    assert_eq!(directions(a, b, tol), PLUS);
    assert_eq!(directions(b, a, tol), MINUS);
    let tilted = b.map(|[x, y, _]| [x, y, x]);
    assert_eq!(directions(a, tilted, tol), BOTH);
    assert_eq!(directions(tilted, a.map(|[x, y, _]| [x, y, x]), tol), 0);
}

#[test]
fn containment_and_contact_tolerances_are_scale_relative() {
    for scale in [0.0001, 1., 1000.] {
        let part = cuboid([0.; 3], [scale; 3]);
        let envelope = cuboid([-scale; 3], [2. * scale; 3]);
        let fitted = cuboid([scale * (1. - f32::EPSILON), 0., 0.], [2. * scale; 3]);
        let mut sweeps = Sweeps::new(vec![&part, &envelope, &fitted]).unwrap();
        for axis in 0..3 {
            for sign in [true, false] {
                assert!(sweeps.blocked(0, 1, axis, sign).unwrap());
            }
        }
        assert!(!sweeps.blocked(0, 2, 0, false).unwrap());
        assert!(!sweeps.blocked(0, 2, 1, true).unwrap());
    }
}

#[test]
fn budget_exhaustion_returns_an_error_without_caching_partial_results() {
    let part = cuboid([0.; 3], [1.; 3]);
    let mut sweeps = Sweeps::new(vec![&part, &part]).unwrap();
    sweeps.projections = 0;
    assert!(sweeps.blocked(0, 1, 2, true).is_err());
    assert!(sweeps.results.is_empty());
    sweeps.projections = 100;
    assert!(sweeps.blocked(0, 1, 2, true).unwrap());
    sweeps.visits = 0;
    assert!(sweeps.blocked(0, 1, 1, true).is_err());
}
