use super::*;
use crate::{
    glb,
    inspect::import,
    model::{generate, Part},
};

fn sample(count: usize, segments: usize) -> Part {
    let centers = [[0., 0., 3.], [1., 0., 3.], [1.8, 1., 3.1], [2., 1.9, 4.5]];
    let rings = centers[..count]
        .iter()
        .enumerate()
        .map(|(i, &center)| Ring {
            center,
            radius: [0.075 + 0.025 * i as f64, 0.13],
            twist: 23. - 15. * i as f64,
        })
        .collect();
    Part {
        name: "test".into(),
        color: None,
        material: None,
        shape: Shape::Loft {
            rings,
            segments: Some(segments),
        },
    }
}

fn max_vertex_error(source: &Mesh, candidate: &Mesh) -> f64 {
    source
        .positions
        .iter()
        .map(|a| {
            candidate
                .positions
                .iter()
                .map(|b| {
                    let delta = sub(a.map(f64::from), b.map(f64::from));
                    dot(delta, delta)
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0., f64::max)
        .sqrt()
}

#[test]
fn recover_elliptic_tubes_even_with_welds_and_shuffled_triangles() {
    for steps in [2, 4] {
        for segments in [3, 4, 5, 6, 7, 16, 25] {
            let part = sample(steps, segments);
            let mesh = generate(&part).unwrap();
            for packed in [false, true] {
                let data = if packed {
                    glb::packed(&[&mesh])
                } else {
                    glb::standard(&[&mesh])
                }
                .unwrap();
                let mut imported = import::glb(&data).unwrap().meshes.remove(0);
                imported.positions.reverse();
                for i in &mut imported.indices {
                    *i = imported.positions.len() as u32 - 1 - *i;
                }
                imported.indices.rotate_left(9);
                let shape = fit(&imported)
                    .unwrap_or_else(|| panic!("rings={steps} n={segments} packed={packed}"));
                let generated = generate(&Part {
                    shape,
                    ..part.clone()
                })
                .unwrap();
                let error = max_vertex_error(&imported, &generated);
                assert!(
                    error < if packed { 0.0002 } else { 0.000001 },
                    "rings={steps} n={segments} packed={packed} error={error}"
                );
            }
        }
    }
}

#[test]
fn no_guess_on_open_or_indented_hull() {
    let mut mesh = generate(&sample(4, 16)).unwrap();
    mesh.positions[22][2] += 0.05;
    assert!(fit(&mesh).is_none());
    mesh.positions[22][2] -= 0.05;
    mesh.indices.truncate(mesh.indices.len() - 6);
    assert!(fit(&mesh).is_none());
}

#[test]
fn explicit_asymmetric_sections_with_caps_or_open_ends() {
    let perimeter = [[0., 0.], [1., 0.], [1., 0.8], [0.5, 0.5], [0.05, 1.]];
    for (cap_start, cap_end) in [(false, false), (true, false), (false, true), (true, true)] {
        let sections_in = (0..3)
            .map(|i| {
                perimeter
                    .map(|[x, y]| {
                        [
                            x + 0.15 * i as f64,
                            y + 0.12 * i as f64,
                            0.5 * i as f64 + 0.2 * x,
                        ]
                    })
                    .to_vec()
            })
            .collect();
        let part = Part {
            name: "test".into(),
            color: None,
            material: None,
            shape: Shape::SectionLoft(crate::model::Sections {
                sections: sections_in,
                cap_start,
                cap_end,
                flat_sides: false,
            }),
        };
        assert!(serde_json::to_value(&part.shape)
            .unwrap()
            .get("flat_sides")
            .is_none());
        let original = generate(&part).unwrap();
        for data in [glb::packed(&[&original]), glb::standard(&[&original])] {
            let m = import::glb(&data.unwrap()).unwrap().meshes.remove(0);
            let shape = sections(&m).unwrap();
            let out = generate(&Part {
                shape,
                ..part.clone()
            })
            .unwrap();
            assert_eq!(out.indices.len(), m.indices.len());
            assert!(max_vertex_error(&m, &out) < 0.0001);
        }
    }
}

#[test]
fn recover_thin_cable_with_coarse_position_grid() {
    let rings = (0..=16)
        .map(|i| {
            let t = i as f64 / 16.;
            Ring {
                center: [0.18 * t, 0.003 * (t * 3.).sin(), 0.002 * (t * 5.).cos()],
                radius: [0.0012; 2],
                twist: 0.,
            }
        })
        .collect();
    let part = Part {
        name: "cable".into(),
        color: None,
        material: None,
        shape: Shape::Loft {
            rings,
            segments: Some(10),
        },
    };
    let mut mesh = generate(&part).unwrap();
    for point in &mut mesh.positions {
        *point = point.map(|x| (x * 10000.).round() / 10000.);
    }
    let shape = fit(&mesh).unwrap();
    let built = generate(&Part { shape, ..part }).unwrap();
    assert!(max_vertex_error(&mesh, &built) < 0.0001);
}

#[test]
fn leave_poles_with_angular_seams_to_the_lathe_fitter() {
    let part = Part {
        name: "shaft".into(),
        color: None,
        material: None,
        shape: Shape::Lathe(crate::model::Lathe {
            origin: [0.; 3],
            axis: [0., 1., 0.],
            segments: 16,
            closed: false,
            profile: vec![[0., 0.], [0., 0.2], [1., 0.2], [1., 0.]],
        }),
    };
    assert!(fit(&generate(&part).unwrap()).is_none());
}
