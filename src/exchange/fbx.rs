//! ASCII FBX 7.4. Each part has one mesh model, optionally driven by a joint.
mod clip;
pub(crate) use clip::animated;

use crate::model::Mesh;
use std::fmt::{Display, Write};

// The FBX unit is a centimetre. Coordinates are converted below, and the
// right-handed axes keep the original triangle winding and normal directions.
const HEADER: &str = r#"; FBX 7.4.0 project file
FBXHeaderExtension:  {
    FBXHeaderVersion: 1003
    FBXVersion: 7400
    Creator: "Feta"
}
GlobalSettings:  {
    Version: 1000
    Properties70:  {
        P: "UpAxis", "int", "Integer", "",1
        P: "UpAxisSign", "int", "Integer", "",1
        P: "FrontAxis", "int", "Integer", "",2
        P: "FrontAxisSign", "int", "Integer", "",1
        P: "CoordAxis", "int", "Integer", "",0
        P: "CoordAxisSign", "int", "Integer", "",1
        P: "UnitScaleFactor", "double", "Number", "",1
        P: "OriginalUnitScaleFactor", "double", "Number", "",1
    }
}
Definitions:  {
    Version: 100
"#;

pub(super) fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    export(meshes, clip::Clip::default())
}

fn export(meshes: &[&Mesh], clip: clip::Clip<'_>) -> Result<Vec<u8>, String> {
    let mut out = String::from(HEADER);
    let n = meshes.len();
    let animated = usize::from(clip.joints > 0);
    let types = [
        ("GlobalSettings", 1),
        ("Model", n + 2 * clip.joints),
        ("Geometry", n),
        ("Material", n),
        ("AnimationStack", animated),
        ("AnimationLayer", animated),
        ("AnimationCurveNode", clip.channels),
        ("AnimationCurve", 3 * clip.channels),
    ];
    let count: usize = types.iter().map(|(_, count)| count).sum();
    writeln!(out, "    Count: {count}").unwrap();
    for (kind, count) in types {
        if count == 0 {
            continue;
        }
        writeln!(
            out,
            "    ObjectType: \"{kind}\" {{\n        Count: {count}\n    }}"
        )
        .unwrap();
    }
    out.push_str("}\nObjects:  {\n");
    out.push_str(&clip.objects);
    drop(clip.objects);
    let mut connections = String::from("Connections:  {\n");
    connections.push_str(&clip.connections);
    for (i, mesh) in meshes.iter().enumerate() {
        let model = 3 * i + 1;
        let geometry = model + 1;
        let material = model + 2;
        let name = mesh.name.replace('"', "&quot;");
        let [r, g, b, a] = mesh.color;
        let transparency = 1. - a;
        writeln!(
            out,
            r#"    Model: {model}, "Model::{name}", "Mesh" {{
        Version: 232
        Shading: T
        Culling: "CullingOff"
    }}
    Material: {material}, "Material::{name}", "" {{
        Version: 102
        ShadingModel: "lambert"
        MultiLayer: 0
        Properties70:  {{
            P: "DiffuseColor", "Color", "", "A",{r},{g},{b}
            P: "DiffuseFactor", "Number", "", "A",1
            P: "TransparentColor", "Color", "", "A",1,1,1
            P: "TransparencyFactor", "Number", "", "A",{transparency}
            P: "Opacity", "double", "Number", "",{a}
        }}
    }}
    Geometry: {geometry}, "Geometry::{name}", "Mesh" {{
        GeometryVersion: 124"#
        )
        .unwrap();
        attributes(&mut out, mesh)?;
        out.push_str("    }\n");
        let parent = clip.parents.get(mesh.name.as_str()).copied().unwrap_or(0);
        for (child, parent) in [(model, parent), (geometry, model), (material, model)] {
            writeln!(connections, "    C: \"OO\",{child},{parent}").unwrap();
        }
    }
    out.push_str("}\n");
    out.push_str(&connections);
    out.push_str("}\n");
    Ok(out.into_bytes())
}

fn attributes(out: &mut String, mesh: &Mesh) -> Result<(), String> {
    if mesh.indices.iter().any(|&n| n > i32::MAX as u32) {
        return Err(format!("part {:?}: FBX index exceeds int32", mesh.name));
    }
    array(
        out,
        "        ",
        "Vertices",
        mesh.positions
            .iter()
            .map(|p| p.map(|x| f64::from(x) * 100.)),
    );
    // FBX marks the last vertex of each polygon by complementing its index.
    array(
        out,
        "        ",
        "PolygonVertexIndex",
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[a, b, c]| [a as i32, b as i32, !(c as i32)]),
    );

    let mut layers = vec!["Material"];
    if !mesh.normals.is_empty() {
        layers.push("Normal");
        attribute(out, "Normal", "Normals", mesh.normals.iter().copied());
    }
    if !mesh.texcoords.is_empty() {
        layers.push("UV");
        attribute(
            out,
            "UV",
            "UV",
            mesh.texcoords.iter().map(|&[u, v]| [u, 1. - v]),
        );
    }
    if !mesh.colors.is_empty() {
        layers.push("Color");
        attribute(out, "Color", "Colors", mesh.colors.iter().copied());
    }

    out.push_str(
        r#"        LayerElementMaterial: 0 {
            Version: 101
            Name: ""
            MappingInformationType: "AllSame"
            ReferenceInformationType: "IndexToDirect"
            Materials: *1 { a: 0 }
        }
        Layer: 0 {
            Version: 100
"#,
    );
    for kind in layers {
        writeln!(out, "            LayerElement:  {{\n                Type: \"LayerElement{kind}\"\n                TypedIndex: 0\n            }}").unwrap();
    }
    out.push_str("        }\n");
    Ok(())
}

fn attribute<const N: usize>(
    out: &mut String,
    kind: &str,
    name: &str,
    values: impl ExactSizeIterator<Item = [f32; N]>,
) {
    writeln!(
        out,
        r#"        LayerElement{kind}: 0 {{
            Version: 101
            Name: "{kind}"
            MappingInformationType: "ByVertice"
            ReferenceInformationType: "Direct""#
    )
    .unwrap();
    array(out, "            ", name, values);
    out.push_str("        }\n");
}

fn array<T: Display, const N: usize>(
    out: &mut String,
    indent: &str,
    name: &str,
    values: impl ExactSizeIterator<Item = [T; N]>,
) {
    // The FBX array header counts scalars, not tuples.
    let count = values.len() * N;
    write!(out, "{indent}{name}: *{count} {{\n{indent}    a: ").unwrap();
    for (i, value) in values.flatten().enumerate() {
        if i > 0 {
            out.push(',');
            if i % 24 == 0 {
                write!(out, "\n{indent}    ").unwrap();
            }
        }
        write!(out, "{value}").unwrap();
    }
    writeln!(out, "\n{indent}}}").unwrap();
}

#[cfg(test)]
mod tests {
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
        let text =
            String::from_utf8(encode(&[&panel("top \"A\""), &panel("base")]).unwrap()).unwrap();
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
}
