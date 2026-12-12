use super::*;
use crate::{
    glb,
    inspect::import,
    model::{generate, Part},
};

#[test]
fn rotated_box_remains_sharp_after_recovery() {
    let part = Part {
        name: "fixture".into(),
        color: None,
        material: None,
        shape: Shape::Box {
            center: [0.; 3],
            size: [0.37, 0.12, 0.22],
        },
    };
    let mut m = generate(&part).unwrap();
    for p in m.positions.iter_mut().chain(&mut m.normals) {
        let [x, y, z] = *p;
        *p = [0.8 * x - 0.6 * y, 0.6 * x + 0.8 * y, z];
    }
    for data in [glb::packed(&[&m]), glb::standard(&[&m])] {
        let mut src = import::glb(&data.unwrap()).unwrap().meshes.remove(0);
        src.indices.rotate_left(9);
        let shape = super::super::sections(&src).unwrap();
        assert_eq!(serde_json::to_value(&shape).unwrap()["flat_sides"], true);
        let output = generate(&Part {
            shape,
            ..part.clone()
        })
        .unwrap();
        assert_eq!(output.positions.len(), 24);
        for t in output.indices.chunks_exact(3) {
            let a = output.normals[t[0] as usize].map(f64::from);
            for &i in t {
                assert!(dot(a, output.normals[i as usize].map(f64::from)) > 0.999999);
            }
        }
        assert!(crate::reverse::verify::error(&src, &output, 0.0001).is_some());
    }
}

#[test]
fn concave_oblique_wall_with_disconnected_facets() {
    let row = vec![
        [0., 0., 0.],
        [2., 0., 0.],
        [2., 1., 0.],
        [1., 0.6, 0.],
        [0., 1., 0.],
    ];
    let top = row.iter().map(|&p| add(p, [0.2, 0.15, 0.7])).collect();
    let shape = Shape::SectionLoft(Sections {
        sections: vec![row, top],
        cap_start: true,
        cap_end: true,
        flat_sides: true,
    });
    let part = Part {
        name: "test".into(),
        color: None,
        material: None,
        shape,
    };
    let mut m = generate(&part).unwrap();
    m.positions = m.indices.iter().map(|&i| m.positions[i as usize]).collect();
    m.indices = (0..m.positions.len() as u32).collect();
    let shape = super::super::sections(&m).unwrap();
    let output = generate(&Part { shape, ..part }).unwrap();
    assert!(crate::reverse::verify::error(&m, &output, 0.00001).is_some());
    m.positions[0][0] += 0.12;
    assert!(fit(&m).is_none());
}
