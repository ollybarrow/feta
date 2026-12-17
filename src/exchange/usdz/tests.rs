use super::*;

fn triangle(name: &str) -> Mesh {
    Mesh {
        name: name.into(),
        color: [1., 0.5, 0., 0.75],
        positions: vec![[0.; 3], [0.125, 0., 0.], [0., 1., 0.]],
        indices: vec![2, 0, 1],
        normals: vec![[0., 0., 1.]; 3],
        ..Mesh::default()
    }
}

#[test]
fn package_keeps_original_names_and_distinct_mesh_bindings() {
    let a = triangle(r#"2"é\b"#);
    let b = triangle("2___b");
    let zip = encode(&[&a, &b]).unwrap();
    assert_eq!(&zip[30..40], b"model.usda");
    assert_eq!(&zip[8..10], &[0, 0]); // Stored.
    let size = u32::from_le_bytes(zip[18..22].try_into().unwrap()) as usize;
    let text = std::str::from_utf8(&zip[64..64 + size]).unwrap();
    assert!(text.starts_with("#usda 1.0\n"));
    assert!(text.contains("metersPerUnit = 1"));
    assert!(text.contains(r#"upAxis = "Y""#));
    assert!(text.contains(r#"displayName = "2\"é\\b""#));
    for i in 0..2 {
        assert!(text.contains(&format!(r#"def Mesh "p{i}_2___b""#)));
        assert!(text.contains(&format!("rel material:binding = </Model/Materials/m{i}>")));
        assert!(text.contains(&format!("</Model/Materials/m{i}/Surface.outputs:surface>")));
    }
    assert_eq!(text.matches("faceVertexIndices = [2, 0, 1]").count(), 2);
    assert!(text.contains("(0.125, 0, 0)"));
    assert!(text.contains(r#"subdivisionScheme = "none""#));
    assert!(text.contains("inputs:diffuseColor = (1, 0.5, 0)"));
    assert!(!text.contains("primvars:st"));
}

#[test]
fn vertex_primvars_modulate_the_material() {
    let mut mesh = triangle("face");
    mesh.texcoords = vec![[0., 0.25], [1., 0.], [0., 1.]];
    mesh.colors = vec![[0.5; 4]; 3];
    mesh.surface.metallic = Some(0.25);
    mesh.surface.alpha_mode = Some(AlphaMode::Mask);
    let mut text = String::new();
    geometry(&mut text, &mesh, 0).unwrap();
    material(&mut text, &mesh, 0);
    assert_eq!(text.matches(r#"interpolation = "vertex""#).count(), 4);
    assert!(text.contains("primvars:st = [(0, 0.75), (1, 1), (0, 0)]"));
    assert!(text.contains("primvars:displayColor = [(0.5, 0.25, 0)"));
    assert!(text.contains("primvars:displayOpacity = [0.375, 0.375, 0.375]"));
    assert!(
        text.contains("inputs:diffuseColor.connect = </Model/Materials/m0/Color.outputs:result>")
    );
    assert!(text.contains("inputs:opacity.connect = </Model/Materials/m0/Alpha.outputs:result>"));
    assert!(text.contains("inputs:opacityThreshold = 0.5"));
    assert!(text.contains("inputs:metallic = 0.25"));
}
