use super::{
    generate,
    math::{dot, sub},
    Mesh, Part, Scene,
};
use serde_json::{json, Value};
use std::collections::HashMap;

fn part(shape: Value) -> Part {
    serde_json::from_value(json!({"name":"Body","shape":shape})).unwrap()
}

fn surface(mesh: &Mesh) {
    assert_eq!(mesh.positions.len(), mesh.normals.len());
    for n in &mesh.normals {
        let n = n.map(f64::from);
        assert!((dot(n, n) - 1.0).abs() < 1e-5);
    }
    let mut edges = HashMap::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        for i in 0..3 {
            let point = |j: usize| {
                mesh.positions[tri[j % 3] as usize].map(|v| if v == 0.0 { 0 } else { v.to_bits() })
            };
            *edges.entry((point(i), point(i + 1))).or_insert(0) += 1;
        }
    }
    for (&(a, b), &n) in &edges {
        assert_eq!(n, 1);
        assert_eq!(edges.get(&(b, a)), Some(&1));
    }
}
#[test]
fn analytic_primitives_have_outward_faces_and_closed_surfaces() {
    for (s, n) in [
        (json!({"type":"box","size":[1,2,3]}), 12),
        (json!({"type":"ellipsoid","radii":[1,2,3],"segments":3}), 6),
        (
            json!({"type":"ellipsoid","radii":[1,2,3],"segments":16}),
            224,
        ),
    ] {
        let mesh = generate(&part(s)).unwrap();
        assert_eq!(mesh.indices.len() / 3, n);
        surface(&mesh);
        for tri in mesh.indices.as_chunks::<3>().0 {
            let p = mesh.positions[tri[0] as usize].map(f64::from);
            assert!(dot(mesh.face_vector(tri), sub(p, [0.; 3])) > 0.0);
        }
    }
}
#[test]
fn curved_loft_twists_locally_and_closes_its_rims() {
    let mut rings = json!([
        {"center":[0,0,0],"radius":[1,0.5]},
        {"center":[0,4,0],"radius":[1,0.5]},
        {"center":[0.25,8,0],"radius":[1,0.5]}
    ]);
    let build = |r: &Value| generate(&part(json!({"type":"loft","segments":8,"rings":r}))).unwrap();
    let a = build(&rings);
    rings[1]["twist"] = json!(27);
    let b = build(&rings);
    surface(&b);
    assert_eq!(b.positions.len(), 42);
    assert_eq!(b.indices.len() / 3, 48);
    assert_eq!(b.normals[24], [0., -1., 0.]);
    for i in 0..24 {
        assert_eq!(a.positions[i] != b.positions[i], (8..16).contains(&i));
    }
}
#[test]
fn rejects_invalid_fields_arrays_and_degenerate_geometry() {
    let sample = r#"{"name":"a","shape":{"type":"box","size":[1,2,3]}}"#;
    for wrong in [
        sample.replace("name", "Name"),
        sample.replace("\"a\"", "null"),
        sample.replace("\"a\"", "\" a\""),
        sample.replace("\"a\"", "\"b\",\"name\":\"c\""),
        sample.replace("\"shape\"", "\"color\":null,\"shape\""),
        sample.replace("\"shape\"", "\"color\":\"\",\"shape\""),
        sample.replace("\"size\"", "\"segments\":4,\"size\""),
        sample.replace("[1,2,3]", "[1,2,null]"),
        sample.replace("[1,2,3]", "[1,0,4]"),
        sample.replace("[1,2,3]", "[1,2,3,4]"),
        sample.replace("\"size\"", "\"size\":[2,3,4],\"size\""),
        r#"["a",null,{"type":"box","size":[1,2,3]}]"#.to_string(),
    ] {
        assert!(
            serde_json::from_str::<Part>(&wrong).is_err(),
            "accepted {wrong}"
        );
    }
    assert!(generate(&part(
        json!({"type":"box","size":[1,1,1],"center":[1e9,1e9,1e9]})
    ))
    .is_err());
    let r = |z| json!({"center":[0,0,z],"radius":[1,1]});
    for rings in [json!([r(0), r(0)]), json!([r(0), r(1), r(0)])] {
        assert!(generate(&part(json!({"type":"loft","rings":rings}))).is_err());
    }
}
#[test]
fn existing_scenes_roundtrip_with_original_triangle_counts() {
    for (source, parts, vertices, triangles) in [
        (
            include_str!("../../examples/submarine.json"),
            38,
            2854,
            4636,
        ),
        (
            include_str!("../../examples/tortoise-observatory.json"),
            471,
            49134,
            72296,
        ),
    ] {
        let scene: Scene = serde_json::from_str(source).unwrap();
        assert_eq!(scene.parts.len(), parts);
        let encoded = serde_json::to_vec(&scene).unwrap();
        assert_eq!(scene, serde_json::from_slice::<Scene>(&encoded).unwrap());
        let mut sizes = (0, 0);
        for p in &scene.parts {
            let m = generate(p).unwrap();
            sizes.0 += m.positions.len();
            sizes.1 += m.indices.len() / 3;
        }
        assert_eq!(sizes, (vertices, triangles));
    }
}

#[test]
fn rejects_duplicate_tag_and_fields_on_file_decode() {
    let ring = r#"{"center":[0,0,0],"radius":[1,1]}"#;
    for shape in [
        r#"{"type":"box","type":"box","size":[1,2,3]}"#.to_string(),
        r#"{"center":[0,0,0],"type":"box","center":[1,1,1],"size":[1,2,3]}"#.to_string(),
        r#"{"radii":[1,2,3],"radii":[2,2,2],"type":"ellipsoid"}"#.to_string(),
        r#"{"type":"ellipsoid","segments":5,"segments":6,"radii":[1,2,3]}"#.to_string(),
        format!(r#"{{"type":"loft","rings":[{ring},{ring}],"rings":[{ring},{ring}]}}"#),
        format!(
            r#"{{"type":"loft","rings":[{ring},{{"center":[0,1,0],"radius":[1,1],"twist":4,"twist":5}}]}}"#
        ),
    ] {
        let document = format!(
            r#"{{"version":1,"name":"sample","parts":[{{"name":"part","shape":{shape}}}]}}"#
        );
        let error = serde_json::from_slice::<Scene>(document.as_bytes()).unwrap_err();
        assert!(error.to_string().contains("duplicate"), "{error}");
    }
}
