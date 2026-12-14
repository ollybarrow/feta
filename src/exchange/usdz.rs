//! A single USDA layer packaged uncompressed on a 64-byte boundary.
use crate::model::{AlphaMode, Mesh};
use std::fmt::{Display, Write};

const HEADER: &str = r#"#usda 1.0
(
    defaultPrim = "Model"
    metersPerUnit = 1
    upAxis = "Y"
)

def Xform "Model"
{
"#;

pub(super) fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    let mut layer = String::from(HEADER);
    for (i, mesh) in meshes.iter().enumerate() {
        geometry(&mut layer, mesh, i)?;
    }
    layer.push_str("    def Scope \"Materials\"\n    {\n");
    for (i, mesh) in meshes.iter().enumerate() {
        material(&mut layer, mesh, i);
    }
    layer.push_str("    }\n}\n");
    super::archive::store(&[("model.usda", layer.as_bytes())], true)
}

fn geometry(out: &mut String, mesh: &Mesh, i: usize) -> Result<(), String> {
    // A prefix makes paths unique even if punctuation and Unicode in display
    // names map to the same identifier. Keep the full UTF-8 name in metadata.
    let suffix = mesh.name.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    let label = serde_json::to_string(&mesh.name).unwrap();
    writeln!(
        out,
        r#"    def Mesh "p{i}_{suffix}" (
        displayName = {label}
        prepend apiSchemas = ["MaterialBindingAPI"]
    )
    {{
        rel material:binding = </Model/Materials/m{i}>
        uniform token subdivisionScheme = "none"
        uniform bool doubleSided = {}"#,
        mesh.surface.double_sided
    )
    .unwrap();

    if mesh.indices.iter().any(|&n| n > i32::MAX as u32) {
        return Err(format!("part {:?}: USD index exceeds int32", mesh.name));
    }
    array(
        out,
        "int[] faceVertexCounts",
        false,
        std::iter::repeat_n([3], mesh.indices.len() / 3),
    );
    array(
        out,
        "int[] faceVertexIndices",
        false,
        mesh.indices.iter().map(|&n| [n]),
    );
    array(
        out,
        "point3f[] points",
        false,
        mesh.positions.iter().copied(),
    );
    if !mesh.normals.is_empty() {
        array(
            out,
            "normal3f[] normals",
            true,
            mesh.normals.iter().copied(),
        );
    }
    if !mesh.texcoords.is_empty() {
        // Feta's glTF UVs have their origin in the top left.
        array(
            out,
            "texCoord2f[] primvars:st",
            true,
            mesh.texcoords.iter().map(|&[u, v]| [u, 1. - v]),
        );
    }

    let [r, g, b, a] = mesh.color;
    if mesh.colors.is_empty() {
        writeln!(
            out,
            "        color3f[] primvars:displayColor = [({r}, {g}, {b})]"
        )
        .unwrap();
        writeln!(out, "        float[] primvars:displayOpacity = [{a}]").unwrap();
    } else {
        array(
            out,
            "color3f[] primvars:displayColor",
            true,
            mesh.colors.iter().map(|c| [r * c[0], g * c[1], b * c[2]]),
        );
        array(
            out,
            "float[] primvars:displayOpacity",
            true,
            mesh.colors.iter().map(|c| [a * c[3]]),
        );
    }
    out.push_str("    }\n");
    Ok(())
}

// Write directly to the layer so even large meshes need no array of strings.
fn array<T: Display, const N: usize>(
    out: &mut String,
    name: &str,
    vertex: bool,
    values: impl Iterator<Item = [T; N]>,
) {
    write!(out, "        {name} = [").unwrap();
    for (i, v) in values.enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        if N == 1 {
            write!(out, "{}", v[0]).unwrap();
        } else {
            write!(out, "({}", v[0]).unwrap();
            for x in &v[1..] {
                write!(out, ", {x}").unwrap();
            }
            out.push(')');
        }
    }
    out.push(']');
    if vertex {
        out.push_str(" (interpolation = \"vertex\")");
    }
    out.push('\n');
}

fn material(out: &mut String, mesh: &Mesh, i: usize) {
    let [r, g, b, a] = mesh.color;
    let [metallic, roughness, coat, coat_roughness] = mesh.surface.factors();
    let cutoff = if mesh.surface.alpha_mode == Some(AlphaMode::Mask) {
        mesh.surface.alpha_cutoff.unwrap_or(0.5)
    } else {
        0.
    };
    let path = format!("/Model/Materials/m{i}");
    writeln!(
        out,
        r#"        def Material "m{i}"
        {{
            token outputs:surface.connect = <{path}/Surface.outputs:surface>
            def Shader "Surface"
            {{
                uniform token info:id = "UsdPreviewSurface"
                color3f inputs:diffuseColor = ({r}, {g}, {b})
                float inputs:opacity = {a}
                float inputs:opacityThreshold = {cutoff}
                float inputs:metallic = {metallic}
                float inputs:roughness = {roughness}
                float inputs:clearcoat = {coat}
                float inputs:clearcoatRoughness = {coat_roughness}
                token outputs:surface"#
    )
    .unwrap();
    if mesh.colors.is_empty() {
        out.push_str("            }\n");
    } else {
        writeln!(
            out,
            r#"                color3f inputs:diffuseColor.connect = <{path}/Color.outputs:result>
                float inputs:opacity.connect = <{path}/Alpha.outputs:result>
            }}
            def Shader "Color"
            {{
                uniform token info:id = "UsdPrimvarReader_float3"
                string inputs:varname = "displayColor"
                float3 outputs:result
            }}
            def Shader "Alpha"
            {{
                uniform token info:id = "UsdPrimvarReader_float"
                string inputs:varname = "displayOpacity"
                float outputs:result
            }}"#
        )
        .unwrap();
    }
    out.push_str("        }\n");
}

#[cfg(test)]
mod tests {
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
        assert!(text
            .contains("inputs:diffuseColor.connect = </Model/Materials/m0/Color.outputs:result>"));
        assert!(
            text.contains("inputs:opacity.connect = </Model/Materials/m0/Alpha.outputs:result>")
        );
        assert!(text.contains("inputs:opacityThreshold = 0.5"));
        assert!(text.contains("inputs:metallic = 0.25"));
    }
}
