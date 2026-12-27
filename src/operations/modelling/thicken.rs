//! Grow a wall behind the measured face without replacing the spline by a mesh.
use super::{arg, candidate, optional, positive, Edit, Mesh, Result, Session};
use crate::{
    collision::check_panel,
    glb,
    inspect::import,
    manufacture,
    model::{self, Shape},
    operations::tool,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(super) fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut d = tool("scene_thicken",
        "Thicken spline surfaces into closed editable panels, or revise wall thickness. Preserve the reference face. Check native and Packed topology and sampled walls. Check assembly clearances and print orientation separately. Read-only. Use in model_recipe to commit.",
        json!({"scene":scene,
            "parts":{"type":"array","minItems":1,"maxItems":32,"uniqueItems":true,"items":name,
                "description":"Exact spline_surface or spline_panel names. Up to 100000 output triangles across the selection."},
            "thicknessMm":{"type":"number","exclusiveMinimum":0,
                "description":"Nominal distance behind the reference face, along the inward normals, in mm."},
            "minWallMm":{"type":"number","exclusiveMinimum":0,
                "description":"Reject if sampled wall is thinner. Defaults to 90% of nominal."},
            "reverse":{"type":"boolean","default":false,
                "description":"Toggle the reference winding before building. Offsets on the opposite side of the input surface."}
        }), &["parts","thicknessMm"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Canopy","unit":"mm","parts":[
            {"name":"Visor","shape":{"type":"spline_surface","tolerance":0.05,
                "grid":[[[0,0,0],[40,0,8],[80,0,0]],[[0,25,0],[40,25,8],[80,25,0]]]}}
        ]},"parts":["Visor"],"thicknessMm":2,"minWallMm":1.8
    }]);
    d
}

// Packed may reorder vertices and triangles. Compare exact oriented faces,
// allowing cyclic permutations and normal/UV splits at a hard crease.
type Face = [[u32; 3]; 3];

fn faces(mesh: &Mesh) -> BTreeSet<Face> {
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let mut face = tri
                .map(|i| mesh.positions[i as usize].map(|x| if x == 0. { 0 } else { x.to_bits() }));
            let first = (0..3).min_by_key(|&i| face[i]).unwrap();
            face.rotate_left(first);
            face
        })
        .collect()
}

pub(in crate::operations) fn screen(mesh: &Mesh, wall: f64) -> Result<Value> {
    // Overhang is a separate, orientation-dependent print decision.
    let mut info = manufacture::inspect_meshes(&[mesh], wall, 90.)?;
    let p = &mut info["parts"][0];
    if p["pass"] != true || p["components"] != 1 {
        return Err(format!(
            "panel {:?} failed solid checks {:?}, minimum sampled wall {} mm",
            mesh.name, p["issues"], p["min_wall_mm"]
        )
        .into());
    }
    Ok(
        json!({"watertight":true,"orientationOk":true,"minWallMm":p["min_wall_mm"],
        "samples":p["samples"],"opposingHits":p["opposing_hits"]}),
    )
}

pub(super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    let thickness = positive(arg(args, "thicknessMm")?)?;
    let wall = positive(optional(args, "minWallMm", 0.9 * thickness)?)?;
    let reverse = optional(args, "reverse", false)?;
    if wall > thickness || edit.selected.len() > 32 || args.get("parts").is_none() {
        return Err(
            "select 1..32 spline parts and a minimum wall no greater than thicknessMm".into(),
        );
    }
    for &i in &edit.selected {
        let part = &mut edit.scene.parts[i];
        let mut surface = match &part.shape {
            Shape::SplineSurface(s) | Shape::SplinePanel { surface: s, .. } => s.clone(),
            _ => {
                return Err(
                    format!("expected a spline surface or panel for {:?}", part.name).into(),
                )
            }
        };
        surface.flip ^= reverse;
        part.shape = Shape::SplinePanel {
            surface,
            thickness: thickness / 1000.,
        };
    }
    let (scene, checked) = candidate(edit.scene)?;
    let meshes = checked.meshes();
    let size: usize = edit
        .selected
        .iter()
        .map(|&i| meshes[i].indices.len() / 3)
        .sum();
    if size > 100_000 {
        return Err("panel checks support up to 100000 triangles across the selection".into());
    }
    let mut panels = vec![];
    for i in edit.selected {
        let mesh = meshes[i];
        let mut part = checked.part(&mesh.name).unwrap().clone();
        let Shape::SplinePanel { surface, .. } = part.shape else {
            unreachable!()
        };
        part.shape = Shape::SplineSurface(surface);
        let face = model::generate(&part)?;
        let native = screen(mesh, wall)?;
        check_panel(mesh).map_err(|e| format!("part {:?}: {e}", mesh.name))?;
        let packed = import::glb(&glb::packed(&[mesh])?)?;
        let delivered = packed.meshes.first().ok_or("missing delivered panel")?;
        let actual = faces(delivered);
        if actual != faces(mesh) || !faces(&face).is_subset(&actual) {
            return Err("panel or reference triangles changed in Packed export".into());
        }
        let report = screen(delivered, wall)?;
        panels.push(
            json!({"name":mesh.name,"thicknessMm":thickness,"minWallMm":wall,
            "referenceTriangles":face.indices.len()/3,"triangles":mesh.indices.len()/3,
            "native":native,"packed":report}),
        );
    }
    Ok((
        json!({"scene":scene,"bakedParts":[],"panels":panels}),
        checked,
    ))
}
