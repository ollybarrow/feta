use super::patch::length;
use super::*;
use crate::{
    model::{generate, Shape},
    operations::run,
    session::Session,
};
use serde_json::json;

fn saddle() -> SplineSurface {
    SplineSurface {
        grid: vec![
            vec![[0., 0., 0.], [1., 0., 0.]],
            vec![[0., 1., 0.], [1., 1., 0.5]],
        ],
        tolerance: 0.0005,
        u: None,
        v: None,
        flip: false,
    }
}

#[test]
fn twist_needs_subdivision_even_with_four_straight_edges() {
    let s = saddle();
    let mut mesh = Mesh::default();
    build(&mut mesh, &s).unwrap();
    assert!(mesh.surface.keep_positions);
    assert!(mesh.indices.len() > 6);
    let bound = s.bound().unwrap();
    assert!(bound <= s.tolerance);
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| mesh.positions[i as usize].map(f64::from));
        let mid = scale(super::super::math::add(a, c), 0.5);
        for [x, y, z] in [a, b, c, mid] {
            assert!((0.5 * x * y - z).abs() <= bound);
        }
    }
    assert_eq!(mesh.normals[0], [0., 0., 1.]);
    assert_eq!(mesh.texcoords.last(), Some(&[1., 1.]));
    assert!(mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .all(|tri| mesh.face_vector(tri)[2] > 0.));
}

#[test]
fn reproduce_bicubic_on_irregular_stations_and_share_tangents() {
    let f = |x: f64, y: f64| [x, y, (x - x * x * x) * (1. + y * y * y) + x * y];
    let u = vec![0., 0.09, 0.3, 0.7, 1.];
    let v = vec![0., 0.2, 0.76, 1.];
    let s = SplineSurface {
        grid: v
            .iter()
            .map(|&y| u.iter().map(|&x| f(x, y)).collect())
            .collect(),
        u: Some(u.clone()),
        v: Some(v.clone()),
        ..saddle()
    };
    let net = patches(&s, &s.axes().unwrap());
    for (j, row) in net.iter().enumerate() {
        for (i, p) in row.iter().enumerate() {
            let x = u[i] + 0.39 * (u[i + 1] - u[i]);
            let y = v[j] + 0.67 * (v[j + 1] - v[j]);
            assert!(length(sub(point(p, 0.39, 0.67), f(x, y))) < 1e-13);
            if i > 0 {
                let left = normal(&row[i - 1], 1., 0.4).unwrap();
                let right = normal(p, 0., 0.4).unwrap();
                assert!(length(sub(left, right)) < 1e-12);
            }
        }
    }
}

#[test]
fn bilinear_grid_reduces_to_corners_but_mixed_curvature_is_checked() {
    let mut s = saddle();
    let row = |y: f64| (0..33).map(|i| [i as f64, y, y * i as f64]).collect();
    s.grid = (0..21).map(|i| row(i as f64)).collect();
    let fit = s.fit(2, 2).unwrap();
    assert_eq!(fit.iterations, 0);
    assert!(fit.error < 1e-10);
    assert_eq!(fit.rows, [0, 20]);
    assert_eq!(fit.columns, [0, 32]);
    assert!(fit.surface.bound().is_err());
}

#[test]
fn reject_folded_singular_and_unrepresentable_geometry() {
    let mut s = saddle();
    s.grid[1].reverse();
    // Opposing rails can twist in 3D. Making them coplanar here pinches
    // the middle of the patch to one point.
    build(&mut Mesh::default(), &s).unwrap();
    s.grid[1][0][2] = 0.;
    assert!(build(&mut Mesh::default(), &s).is_err());
    s.grid[1] = s.grid[0].clone();
    assert!(build(&mut Mesh::default(), &s).is_err());
    s = saddle();
    s.tolerance = 1e-10;
    assert!(s.bound().unwrap_err().contains("float32"));
    s.u = Some(vec![1., 0.]);
    assert!(s.axes().is_err());
}

#[test]
fn millimetre_patch_and_mirror_retain_parameters_and_outward_normal() {
    let mut s = Session::default();
    let shape = json!({"type":"spline_surface","grid":[
        [[0,0,0],[100,0,0]],[[0,40,0],[100,40,0]]
    ],"u":[2,7],"tolerance":0.1});
    run(
        &mut s,
        "put",
        json!({"part":{"name":"arch","unit":"mm","shape":shape}}),
    )
    .unwrap();
    run(
        &mut s,
        "edit",
        json!({"name":"arch","changes":{"unit":"mm","shape":{"tolerance":0.25}}}),
    )
    .unwrap();
    let result = run(
        &mut s,
        "scene_mirror",
        json!({"axis":"x","plane":0,"copyPrefix":"other_"}),
    )
    .unwrap();
    assert_eq!(result["bakedParts"], json!([]));
    let part: crate::model::Part =
        serde_json::from_value(result["scene"]["parts"][1].clone()).unwrap();
    let Shape::SplineSurface(ref spec) = part.shape else {
        panic!()
    };
    assert_eq!(spec.tolerance, 0.00025);
    assert_eq!(spec.grid[0][1], [-0.1, 0., 0.]);
    assert_eq!(spec.u.as_deref(), Some([2., 7.].as_slice()));
    assert!(spec.flip);
    let mesh = generate(&part).unwrap();
    assert_eq!(mesh.normals[0], [0., 0., 1.]);
    assert_eq!(mesh.indices.len(), 6);
}

#[test]
fn translated_twist_avoids_collapsed_strips_at_float_precision() {
    let s = SplineSurface {
        grid: vec![
            vec![[0., 100., 0.], [0.375, 100., 0.]],
            vec![[0., 100.125, 0.], [0.375, 100.125, 0.140625]],
        ],
        tolerance: 7e-6,
        ..saddle()
    };
    let layout = Layout::new(&patches(&s, &s.axes().unwrap()), s.tolerance).unwrap();
    assert_eq!(layout.u, layout.v);
    assert!(layout.bound <= s.tolerance);
    build(&mut Mesh::default(), &s).unwrap();
}

#[test]
fn preserve_rim_texture_coordinates_across_segments_on_both_sides() {
    for flip in [true, false] {
        let surface = SplineSurface {
            grid: vec![
                vec![[0., 0., 0.], [1., 0., 0.], [2., 0., 0.]],
                vec![[0., 1., 0.], [1., 1., 0.], [2., 1., 0.]],
            ],
            tolerance: 0.001,
            u: None,
            v: None,
            flip,
        };
        let mut mesh = Mesh::default();
        panel::build(&mut mesh, &surface, 0.01).unwrap();
        // The midpoint on the first run occurs twice per skin at the seam.
        let mut hits = 0;
        for (&[x, y, _], &[u, _]) in mesh.positions.iter().zip(&mesh.texcoords).skip(12) {
            if x == 1. && y == 0. {
                assert_eq!(u, 0.5);
                hits += 1;
            }
        }
        assert_eq!(hits, 4);
    }
}
