use super::*;

fn panel(name: &str) -> Mesh {
    Mesh {
        name: name.into(),
        color: [0.5, 1., 0., 0.75],
        positions: vec![[0.; 3], [0.125, 0., 0.], [1., 1., 0.], [0., 1., 0.]],
        indices: vec![0, 1, 2, 2, 3, 0],
        normals: vec![[0., 0., 1.]; 4],
        ..Mesh::default()
    }
}

#[test]
fn centimetre_geometry_uses_local_indices_and_connected_parts() {
    let text = String::from_utf8(encode(&[&panel("top \"A\""), &panel("base")]).unwrap()).unwrap();
    assert!(text.contains(r#""UnitScaleFactor", "double", "Number", "",1"#));
    assert!(text.contains(r#""UpAxis", "int", "Integer", "",1"#));
    assert!(text.contains(r#"Model: 1, "Model::top &quot;A&quot;""#));
    assert!(text.contains(r#"Geometry: 5, "Geometry::base""#));
    assert_eq!(
        text.matches("a: 0,0,0,12.5,0,0,100,100,0,0,100,0").count(),
        2
    );
    assert_eq!(text.matches("a: 0,1,-3,2,3,-1").count(), 2);
    assert_eq!(text.matches("Normals: *12").count(), 2);
    assert!(!text.contains("LayerElementUV"));
    for link in ["1,0", "2,1", "3,1", "4,0", "5,4", "6,4"] {
        assert!(text.contains(&format!("C: \"OO\",{link}\n")));
    }
}

#[test]
fn uvs_colors_and_lambert_factors() {
    let mut mesh = panel("paint");
    mesh.texcoords = vec![[0., 0.25], [1., 0.], [1., 1.], [0., 1.]];
    mesh.colors = vec![[1., 0., 0., 0.5]; 4];
    let text = String::from_utf8(encode(&[&mesh]).unwrap()).unwrap();
    assert!(text.contains("UV: *8"));
    assert!(text.contains("a: 0,0.75,1,1,1,0,0,0"));
    assert!(text.contains("Colors: *16"));
    assert!(text.contains(r#"Type: "LayerElementColor""#));
    assert!(text.contains(r#"P: "DiffuseColor", "Color", "", "A",0.5,1,0"#));
    assert!(text.contains(r#"P: "TransparencyFactor", "Number", "", "A",0.25"#));
}
