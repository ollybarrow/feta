use super::math::dot;
use super::{generate, Mesh, Part, Scene};
use serde_json::{json, Value};

fn bake(shape: Value) -> Result<Mesh, String> {
    let part: Part = serde_json::from_value(json!({"name":"sample","shape":shape})).unwrap();
    generate(&part)
}

#[test]
fn custom_mesh_checks_triangles_and_per_vertex_attributes() {
    let mut s = json!({"type":"mesh","positions":[[0,0,0],[1,0,0],[0,1,0]],"indices":[0,1,2],
        "texcoords":[[0,0],[1,0],[0,1]],"colors":[[1,0,0,1],[0,1,0,1],[0,0,1,1]]});
    assert_eq!(bake(s.clone()).unwrap().normals, vec![[0., 0., 1.]; 3]);
    for (field, bad) in [
        ("indices", json!([0, 1, 3])),
        ("indices", json!([0, 1])),
        ("indices", json!([0, 1, 1])),
        ("normals", json!([])),
        ("texcoords", json!([[1, 1]])),
        ("colors", json!([[2, 0, 0, 1], [1, 1, 1, 1], [1, 1, 1, 1]])),
    ] {
        let mut invalid = s.clone();
        invalid[field] = bad;
        assert!(bake(invalid).is_err(), "{field}");
    }
    s["normals"] = json!([[0, 0, 2], [0, 0, 2], [0, 0, 2]]);
    let repeated =
        bake(json!({"type":"radial_pattern","axis":[0,1,0],"count":2,"shape":s})).unwrap();
    assert_eq!(repeated.indices, [0, 1, 2, 3, 4, 5]);
    assert_eq!(repeated.positions[4][0], -1.);
    assert_eq!(repeated.normals[4][2], -1.);
    assert_eq!(repeated.colors[3..6], repeated.colors[0..3]);
    assert_eq!(repeated.texcoords[3..6], repeated.texcoords[0..3]);
}

#[test]
fn concave_section_caps_have_expected_winding_and_area_and_can_be_opened() {
    let contours: Vec<_> = [0., 2.]
        .iter()
        .map(|&z| [[0., 0.], [2., 0.], [2., 2.], [1., 1.], [0., 2.]].map(|[x, y]| [x, y, z]))
        .collect();
    let shape = json!({"type":"section_loft","sections":contours});
    let mesh = bake(shape.clone()).unwrap();
    assert_eq!(mesh.indices.len() / 3, 16);
    for (i, sign) in [(-1.), 1.].iter().enumerate() {
        let cap = &mesh.indices[30 + 9 * i..39 + 9 * i];
        let area: f64 = cap
            .chunks_exact(3)
            .map(|t| mesh.face_vector(t)[2] * sign / 2.)
            .sum();
        assert_eq!(area, 3.);
    }
    let mut open = shape;
    open["cap_start"] = json!(false);
    open["cap_end"] = json!(false);
    assert_eq!(bake(open.clone()).unwrap().indices.len() / 3, 10);
    open["sections"][1].as_array_mut().unwrap().pop();
    assert!(bake(open).is_err());
}

#[test]
fn rolled_lathe_has_outward_shell_inward_duct_and_continuous_seam_normals() {
    let m = bake(
        json!({"type":"lathe","axis":[2,0,0],"segments":16,"closed":true,
        "profile":[[0,2],[1,2],[1,1.5],[0,1.5],[-0.2,1.75]]}),
    )
    .unwrap();
    let stride = 17;
    assert_eq!(m.positions.len(), 6 * stride);
    assert_eq!(m.indices.len() / 3, 160);
    for row in 0..6 {
        let i = row * stride;
        assert_eq!(m.positions[i], m.positions[i + 16]);
        assert_eq!(m.normals[i], m.normals[i + 16]);
        assert_eq!(m.texcoords[i][0], 0.);
        assert_eq!(m.texcoords[i + 16][0], 1.);
    }
    for t in m.indices.chunks_exact(3) {
        let n = m.normals[t[0] as usize].map(f64::from);
        assert!(dot(n, m.face_vector(t)) > 0.);
    }
    let pole = bake(json!({"type":"lathe","axis":[0,0,1],"segments":8,
        "profile":[[-1,0],[0,1],[1,0]]}))
    .unwrap();
    assert_eq!(pole.indices.len() / 3, 16);
    assert_eq!(pole.normals[0], [0., 0., -1.]);
    assert_eq!(*pole.normals.last().unwrap(), [0., 0., 1.]);
    assert!(bake(json!({"type":"lathe","axis":[0,0,0],"profile":[[0,0],[0,1]]})).is_err());
}

#[test]
fn radial_pattern_refuses_excessive_expansion_and_degenerate_children() {
    let child = json!({"type":"ellipsoid","radii":[1,1,1],"segments":128});
    assert!(
        bake(json!({"type":"radial_pattern","axis":[0,0,1],"count":256,"shape":child})).is_err()
    );
    let mut shape = json!({"type":"box","size":[1,1,1]});
    for _ in 0..9 {
        shape = json!({"type":"radial_pattern","axis":[1,0,0],"count":1,"shape":shape});
    }
    assert!(bake(shape).is_err());
}

#[test]
fn native_nacelle_example_rebuilds_from_editable_shapes() {
    let scene: Scene = serde_json::from_str(include_str!("../../examples/nacelle.json")).unwrap();
    assert_eq!(
        scene,
        serde_json::from_slice(&serde_json::to_vec(&scene).unwrap()).unwrap()
    );
    let mut triangles = 0;
    for part in &scene.parts {
        triangles += generate(part).unwrap().indices.len() / 3;
    }
    assert!(triangles > 10000);
}

#[test]
fn buffer_input_units_apply_to_positions_and_pivot_but_preserve_scale_and_normals() {
    let source = bake(
        json!({"type":"mesh","positions":[[0,0,0],[100,0,0],[0,100,0]],
         "texcoords":[[0,0],[1,0],[0,1]],"indices":[0,1,2]}),
    )
    .unwrap();
    let mut buffer = super::MeshBuffer::encode(&source, [50., 0., 0.]).unwrap();
    buffer.scale = [2., 1., 1.];
    buffer.offset = [10., 20., 30.];
    let part: Part = serde_json::from_value(json!({"name":"buffer","unit":"mm",
        "shape":super::Shape::MeshBuffer(buffer)}))
    .unwrap();
    let super::Shape::MeshBuffer(b) = &part.shape else {
        unreachable!()
    };
    assert_eq!(b.origin, [0.05, 0., 0.]);
    assert_eq!(b.offset, [0.01, 0.02, 0.03]);
    assert_eq!(b.scale, [2., 1., 1.]);
    let result = generate(&part).unwrap();
    assert_eq!(result.positions[0], [-0.04, 0.02, 0.03]);
    assert!((result.positions[1][0] - 0.16).abs() < 1e-6);
    assert_eq!(result.texcoords, source.texcoords);
    assert_eq!(result.normals, source.normals);
    assert_eq!(result.indices, source.indices);
    assert_eq!(
        part,
        serde_json::from_value(serde_json::to_value(&part).unwrap()).unwrap()
    );
}
