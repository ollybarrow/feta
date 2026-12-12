use super::*;
use crate::{
    glb,
    inspect::import,
    model::{generate, Part},
};

fn sample(profile: Vec<[f64; 2]>, closed: bool, axis: V, segments: usize) -> Mesh {
    generate(&Part {
        name: "unknown".into(),
        color: None,
        material: None,
        shape: Shape::Lathe(Lathe {
            origin: [1.2, -0.35, 2.8],
            axis,
            segments,
            profile,
            closed,
        }),
    })
    .unwrap()
}
#[test]
fn hollow_bevels_survive_packing_and_triangle_reordering() {
    let profile = vec![
        [-0.07, 0.13],
        [-0.04, 0.24],
        [0.07, 0.24],
        [0.07, 0.06],
        [-0.07, 0.06],
    ];
    for axis in [[-1., 2., 3.], [0., 0., 1.], [1., 0., 0.]] {
        let original = sample(profile.clone(), true, axis, 45);
        for data in [
            glb::packed(&[&original]).unwrap(),
            glb::standard(&[&original]).unwrap(),
        ] {
            let mut m = import::glb(&data).unwrap().meshes.remove(0);
            m.indices.rotate_left(6 * 13);
            let Some(Shape::Lathe(t)) = fit(&m) else {
                panic!("missed axis {axis:?}")
            };
            assert!(t.closed);
            assert_eq!(t.segments, 45);
            assert_eq!(t.profile.len(), 5);
            assert!(dot(t.axis, unit(axis).unwrap()) > 0.99999);
            assert!(t.profile.iter().all(|p| p[1] > 0.0599));
            let rebuilt = sample(t.profile.clone(), true, t.axis, t.segments);
            assert_eq!(rebuilt.indices.len(), original.indices.len());
        }
    }
}
#[test]
fn capped_cylinder_and_missing_wedge() {
    let mut mesh = sample(
        vec![[-1., 0.], [-1., 0.21], [1., 0.21], [1., 0.]],
        false,
        [-2., 0., 1.],
        12,
    );
    let Some(Shape::Lathe(t)) = fit(&mesh) else {
        panic!("capped cylinder")
    };
    assert!(!t.closed);
    assert_eq!(t.profile.len(), 4);
    assert_eq!(t.profile[0][1], 0.);
    assert_eq!(t.profile[3][1], 0.);
    assert!((t.profile[2][1] - 0.21).abs() < 1e-6);
    mesh.indices.truncate(mesh.indices.len() - 3);
    assert!(fit(&mesh).is_none());
}
#[test]
fn densely_sampled_profile_retains_tiny_steps() {
    let p = vec![
        [-0.04, 0.245],
        [-0.04, 0.303],
        [-0.03, 0.304],
        [-0.0296, 0.3044],
        [-0.029, 0.305],
        [-0.024, 0.330],
        [0.005, 0.335],
        [0.04, 0.319],
        [0.04, 0.245],
    ];
    let original = sample(p.clone(), true, [1., 0., 0.], 160);
    let m = import::glb(&glb::packed(&[&original]).unwrap())
        .unwrap()
        .meshes
        .remove(0);
    let Some(Shape::Lathe(t)) = fit(&m) else {
        panic!("small bevels")
    };
    assert_eq!(t.profile.len(), p.len());
    assert_eq!(t.segments, 160);
    for [z, r] in p {
        assert!(t
            .profile
            .iter()
            .any(|&[a, b]| (t.origin[0] + a - 1.2 - z).hypot(b - r) < 0.0001));
    }
}

#[test]
fn triangulated_caps_without_center_vertices() {
    let axis = [-1., 3., 2.];
    let n = 30;
    // Half span = radius / sqrt(2) gives equal covariance eigenvalues.
    let half = 0.3 / std::f64::consts::SQRT_2;
    let mut m = sample(vec![[-half, 0.3], [half, 0.3]], false, axis, n);
    for i in 1..n as u32 - 1 {
        let j = n as u32 + 1;
        m.indices.extend([0, i + 1, i, j, j + i, j + i + 1]);
    }
    let Some(Shape::Lathe(t)) = fit(&m) else {
        panic!("polygon caps")
    };
    assert!(!t.closed);
    assert_eq!(t.profile.len(), 4);
    assert_eq!(t.profile[0][1], 0.);
    assert_eq!(t.profile[3][1], 0.);
    assert!(dot(t.axis, unit(axis).unwrap()).abs() > 0.99999);
}

#[test]
fn packed_texture_recovers_negative_axis_and_seam() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut png = Vec::new();
    let mut enc = png::Encoder::new(&mut png, 2, 1);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header()
        .unwrap()
        .write_image_data(&[255, 0, 0, 0, 0, 255])
        .unwrap();
    let mut m = sample(
        vec![[0.031, 0.2], [0.031, 0.1], [-0.031, 0.1], [-0.031, 0.2]],
        true,
        [-1., 0., 0.],
        48,
    );
    m.surface.base_color_png = Some(STANDARD.encode(png));
    let input = import::glb(&glb::packed(&[&m]).unwrap()).unwrap();
    let part = crate::inspect::recover::parts(&input).unwrap().remove(0);
    let mesh = generate(&part).unwrap();
    let Some(Shape::Lathe(t)) = aligned(&mesh, 0.0001) else {
        panic!("lost UV mapping")
    };
    assert!(t.axis[0] < -0.9999);
    assert!((t.profile[0][1] - 0.2).abs() < 0.0001);
    assert!((t.profile[1][1] - 0.1).abs() < 0.0001);
    assert!(aligned(&mesh, 0.0000001).is_none());
}

#[test]
fn reject_misaligned_or_modified_uvs_and_reversed_faces() {
    let m = sample(
        vec![[-0.2, 0.], [-0.2, 0.15], [0.2, 0.15], [0.2, 0.]],
        false,
        [0., -1., 0.],
        24,
    );
    assert!(aligned(&m, 0.0001).is_some());
    let mut shifted = m.clone();
    for p in &mut shifted.texcoords {
        p[0] = 1. - p[0];
    }
    assert!(aligned(&shifted, 0.0001).is_none());
    let mut changed = m.clone();
    changed.texcoords[5][1] += 0.005;
    assert!(aligned(&changed, 0.0001).is_none());
    let mut flipped = m;
    flipped.indices.swap(0, 1);
    assert!(aligned(&flipped, 0.0001).is_none());
}
