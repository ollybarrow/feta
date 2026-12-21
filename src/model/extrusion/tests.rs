use super::*;
use crate::model::math::dot;

fn plate() -> ProfileExtrusion {
    ProfileExtrusion {
        origin: [0.; 3],
        plane: Plane::Xy,
        distance: 0.006,
        tolerance: 1e-5,
        profile: Contour::Rectangle {
            center: [0.; 2],
            size: [0.08, 0.06],
            radius: 0.008,
        },
        holes: vec![],
    }
}

fn bore(x: f64, y: f64, radius: f64) -> Contour {
    Contour::Circle {
        center: [x, y],
        radius,
    }
}

#[test]
fn winding_and_wall_normals_match_for_every_plane_and_direction() {
    let mut spec = plate();
    spec.holes = vec![
        bore(-0.01, 0., 0.004),
        Contour::Slot {
            center: [0.01, 0.],
            length: 0.02,
            width: 0.004,
            angle_deg: 31.,
        },
    ];
    for plane in [Plane::Xy, Plane::Xz, Plane::Yz] {
        for distance in [0.006, -0.006] {
            spec.plane = plane;
            spec.distance = distance;
            let mut mesh = Mesh::default();
            build(&mut mesh, &spec).unwrap();
            assert!(mesh.surface.keep_positions);
            let mut volume = 0.;
            for tri in mesh.indices.chunks_exact(3) {
                let n = mesh.face_vector(tri);
                for &i in tri {
                    assert!(dot(n, mesh.normals[i as usize].map(f64::from)) > 0.);
                }
                volume += dot(n, mesh.positions[tri[0] as usize].map(f64::from)) / 6.;
            }
            let pi = std::f64::consts::PI;
            let area_mm2 =
                80. * 60. - (4. - pi) * 8. * 8. - pi * 4. * 4. - (16. * 4. + pi * 2. * 2.);
            let exact = area_mm2 * 6. * 1e-9;
            assert!((volume - exact).abs() < exact * 0.0002, "{volume}");
        }
    }
}

#[test]
fn rejects_nested_cuts_tangencies_and_gaps_lost_to_sampling() {
    let mut spec = plate();
    let r = 0.01;
    for second in [
        bore(0., 0., 0.004),
        bore(0.03, 0., r),
        bore(0.012, 0.016, r),
        bore(0.020001, 0., r),
    ] {
        spec.holes = vec![bore(0., 0., r), second];
        assert!(spec.rings().is_err());
    }
    spec.tolerance = 0.0000002;
    assert!(spec.rings().is_ok());
}

#[test]
fn refuses_collapsed_depth_and_unrepresentable_coordinates() {
    let mut spec = plate();
    spec.origin[2] = 1e7;
    assert!(spec.rings().unwrap_err().contains("depth"));
    spec.origin = [1000., 0., 0.];
    assert!(spec.rings().unwrap_err().contains("precision"));
    // Cancelling large offsets can discard detail before the f32 cast.
    spec.origin = [-5e8, 0., 0.];
    spec.tolerance = 1e-9;
    spec.profile = Contour::Rectangle {
        center: [5e8, 0.],
        size: [0.1, 0.125],
        radius: 0.,
    };
    assert!(spec.rings().unwrap_err().contains("precision"));
    spec = plate();
    spec.tolerance = 1e-12;
    assert!(spec.rings().unwrap_err().contains("4096"));
}

#[test]
fn winding_is_normalized_but_backtracks_and_crossings_are_invalid() {
    let mut spec = plate();
    let [a, b, c, d] = [[0., 0.], [0., 1.], [2., 1.], [2., 0.]];
    for points in [vec![a, b, c, [1., -0.2], d], vec![a, b, c, [1., 1.], d]] {
        spec.profile = Contour::Polygon { points };
        assert!(spec.rings().is_err());
    }
    spec.profile = Contour::Polygon {
        points: vec![a, b, [1., 1.], c, d, a],
    };
    let rings = spec.rings().unwrap();
    assert_eq!(rings[0].len(), 4);
    assert_eq!(topology::area2(&rings[0]), 4.);
}
