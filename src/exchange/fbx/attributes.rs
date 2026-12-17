use crate::model::Mesh;
use std::fmt::{Display, Write};

pub(super) fn attributes(out: &mut String, mesh: &Mesh) -> Result<(), String> {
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

pub(super) fn array<T: Display, const N: usize>(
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
