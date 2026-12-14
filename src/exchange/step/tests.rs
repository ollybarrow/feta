use super::*;
use crate::model::{generate, Part, Shape};

fn block() -> Mesh {
    generate(&Part {
        name: "Cap".into(),
        shape: Shape::Box {
            center: [0.125, 0., 0.],
            size: [0.25, 0.5, 1.],
        },
        color: None,
        material: None,
    })
    .unwrap()
}

#[test]
fn box_seams_make_one_solid_with_outward_faces_in_mm() {
    let mut mesh = block();
    assert_eq!(mesh.positions.len(), 24);
    // Reverse the first face and scramble several neighbors, as in imported meshes.
    for f in mesh.indices.chunks_exact_mut(3).step_by(3) {
        f.swap(1, 2);
    }
    let part = topology::sew(&mesh).unwrap();
    assert_eq!(part.points.len(), 8);
    assert_eq!(part.shells.len(), 1);
    let shell = &part.shells[0];
    assert!(shell.closed);
    assert_eq!(shell.faces.len(), 12);
    for face in &shell.faces {
        let [a, b, c] = face.map(|i| part.points[i as usize]);
        let normal = cross(sub(b, a), sub(c, a));
        assert!(crate::model::math::dot(normal, sub(a, [125., 0., 0.])) > 0.);
        for [x, y, z] in [a, b, c] {
            assert!(x == 0. || x == 250.);
            assert_eq!(y.abs(), 250.);
            assert_eq!(z.abs(), 500.);
        }
    }
}

#[test]
fn touching_islands_remain_separate_solids() {
    let mesh = Mesh {
        name: "two tetrahedra".into(),
        positions: vec![
            [0.; 3],
            [1., 0., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [-0., 0., 0.],
            [1., -0., 0.],
            [0., -1., 0.],
            [0., 0., -1.],
        ],
        indices: vec![
            0, 1, 2, 0, 1, 3, 1, 2, 3, 2, 0, 3, 4, 5, 6, 4, 5, 7, 5, 6, 7, 6, 4, 7,
        ],
        ..Default::default()
    };
    let part = topology::sew(&mesh).unwrap();
    assert_eq!(part.points.len(), 6);
    assert_eq!(part.shells.len(), 2);
    assert!(part.shells.iter().all(|s| s.closed && s.faces.len() == 4));
}

#[test]
fn named_solid_and_sheet_have_self_contained_references() {
    let sheet = Mesh {
        name: "O'Brien \\ é".into(),
        positions: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    let data = String::from_utf8(encode(&[&block(), &sheet]).unwrap()).unwrap();
    assert!(data.starts_with("ISO-10303-21;\nHEADER;"));
    assert!(data.ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));
    assert!(data.contains("SI_UNIT(.MILLI.,.METRE.)"));
    assert!(data.contains(r"PRODUCT('O''Brien \\ \X2\00E9\X0\'"));
    assert_eq!(data.matches("=SHAPE_DEFINITION_REPRESENTATION(").count(), 2);
    assert_eq!(data.matches("=POLY_LOOP(").count(), 13);
    assert_eq!(data.matches("=FACE_SURFACE(").count(), 13);
    assert_eq!(data.matches("=CLOSED_SHELL(").count(), 1);
    assert_eq!(data.matches("=OPEN_SHELL(").count(), 1);
    assert_eq!(data.matches("=SHELL_BASED_SURFACE_MODEL(").count(), 1);
    assert_eq!(data.matches("=FACETED_BREP(").count(), 1);
    // All data entities are numbered sequentially and only refer backwards.
    let mut next = 1;
    for entity in data.split_once("DATA;\n").unwrap().1.split(';') {
        let Some((id, body)) = entity.trim().split_once('=') else {
            break;
        };
        assert_eq!(id, format!("#{next}"));
        for reference in body.split('#').skip(1) {
            let n: usize = reference
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap()
                .parse()
                .unwrap();
            assert!((1..next).contains(&n));
        }
        next += 1;
    }
}

#[test]
fn invalid_shells_fail_with_part_context() {
    let mut mesh = Mesh {
        name: "plate".into(),
        positions: vec![
            [0.; 3],
            [1., 0., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [0., -1., 0.],
        ],
        ..Default::default()
    };
    for (triangles, reason) in [
        (vec![0, 1, 1], "degenerate"),
        (vec![0, 1, 2, 0, 2, 1], "zero volume"),
        (vec![0, 1, 2, 1, 0, 3, 0, 1, 4], "non-manifold"),
    ] {
        mesh.indices = triangles;
        let error = encode(&[&mesh]).unwrap_err();
        assert!(error.contains("plate") && error.contains(reason), "{error}");
    }
}
