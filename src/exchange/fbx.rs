//! ASCII FBX 7.4. Each part has one mesh model, optionally driven by a joint.
mod attributes;
mod clip;
use attributes::{array, attributes};
pub(crate) use clip::animated;

use crate::model::Mesh;
use std::fmt::Write;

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

#[cfg(test)]
mod tests;
