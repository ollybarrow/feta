use super::*;

#[derive(Default)]
struct Solid {
    points: Vec<V>,
    indices: Vec<u32>,
}

impl Solid {
    // The upper rim can shift laterally to form a sloping prism.
    fn prism(&mut self, [x, y, z]: V, [w, d, h]: V, shift: f64) {
        let start = self.points.len() as u32;
        for (u, v) in [(x, z), (x + shift, z + h)] {
            self.points
                .extend([[u, y, v], [u + w, y, v], [u + w, y + d, v], [u, y + d, v]]);
        }
        for [a, b, c, d] in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ] {
            self.indices.extend([a, b, c, a, c, d].map(|v| start + v));
        }
    }

    fn check(&self, z: f64, area: f64, margin: f64) {
        let s = measure(&self.points, &self.indices, z).unwrap();
        assert!((s.area - area).abs() < 1e-9, "{s:?}");
        assert!((s.margin - margin).abs() < 1e-9, "{s:?}");
    }
}

#[test]
fn pyramid_changes_footprint_but_keeps_projected_volume_center() {
    let p = Solid {
        points: vec![
            [0., 0., 0.],
            [6., 0., 0.],
            [6., 10., 0.],
            [0., 10., 0.],
            [0., 0., 8.],
        ],
        indices: vec![0, 2, 1, 0, 3, 2, 0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4],
    };
    // The projected centroid is (2.25, 3.75) at every height.
    p.check(4., 15., 0.75);
    p.check(6., 3.75, -1.25);
    assert!(measure(&p.points, &p.indices, 8.).is_none());
}

#[test]
fn bed_translation_and_on_plane_vertices_do_not_mask_tipping() {
    let mut s = Solid::default();
    s.prism([4000., 3500., 0.], [2., 10., 8.], 8.);
    s.check(1., 20., -2.);
    s.check(4., 20., 1.);
    s.check(8., 20., -3.);
    assert!(measure(&s.points, &s.indices, 0.).is_none());
    assert!(measure(&s.points, &s.indices, 8.1).is_none());
}

#[test]
fn holes_and_gaps_do_not_contribute_to_layer_area() {
    let mut shell = Solid::default();
    shell.prism([0.; 3], [10.; 3], 0.);
    let inner = shell.indices.len();
    shell.prism([2.; 3], [6.; 3], 0.);
    shell.indices[inner..].reverse();
    shell.check(5., 64., 5.);
    shell.check(2., 100., 5.);
    shell.check(8., 64., 5.);

    let mut feet = Solid::default();
    feet.prism([0.; 3], [2., 10., 4.], 0.);
    feet.prism([8., 0., 0.], [2., 10., 4.], 0.);
    feet.check(1., 40., 5.);
}

#[test]
fn invalid_volume_and_incomplete_triangles_fail() {
    let mut s = Solid::default();
    s.prism([0.; 3], [1.; 3], 0.);
    assert!(measure(&s.points, &s.indices[1..], 0.1).is_none());
    assert!(measure(&s.points, &s.indices, f64::NAN).is_none());
    s.indices.reverse();
    assert!(measure(&s.points, &s.indices, 0.1).is_none());
}

#[test]
fn tangent_ridge_contributes_mass_but_cannot_widen_the_support_polygon() {
    let mut s = Solid::default();
    s.prism([0.; 3], [2.; 3], 0.);
    // This tetrahedron (volume 2/3) ends in a horizontal edge at z = 1.
    s.points
        .extend([[10., 1., 0.], [12., 1., 0.], [11., 0., 1.], [11., 2., 1.]]);
    s.indices.extend([8, 9, 10, 8, 11, 9, 8, 10, 11, 9, 11, 10]);
    // Combined center at x = 23/13. Only the cube supports the slice.
    s.check(1., 4., 3. / 13.);
}

#[test]
fn outline_is_counterclockwise_and_drops_duplicate_and_collinear_points() {
    assert_eq!(
        hull(vec![
            [2., 2.],
            [0., 2.],
            [0., 0.],
            [0., 2.],
            [1., 0.],
            [2., 0.]
        ]),
        [[0., 0.], [2., 0.], [2., 2.], [0., 2.]]
    );
    assert_eq!(hull(vec![[2., 2.], [1., 1.], [0., 0.]]).len(), 2);
}
