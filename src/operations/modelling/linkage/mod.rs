//! Turn a requested swing into five editable solids and a rigid motion plan.
mod cycle;
pub(super) mod layout;
mod schema;
use super::{arg, candidate, optional, valid_name, Edit, Part, Result, Session};
use crate::{collision::Collider, glb, inspect::import, model::Mesh, operations::spatial};
use cycle::Cycle;
pub(super) use schema::descriptor;
use serde_json::{json, Value};

pub(super) fn measure(meshes: [&Mesh; 7], clearance: f64) -> Result<Value> {
    let packed = import::glb(&glb::packed(&meshes)?)?;
    let mut decoded = meshes;
    for mesh in &mut decoded {
        *mesh = packed
            .meshes
            .iter()
            .find(|m| m.name == mesh.name)
            .ok_or("missing linkage part in Packed export")?;
    }
    for set in [meshes, decoded] {
        for link in &set[2..] {
            if !spatial::inspect(link)["volumeM3"].is_number() {
                return Err(format!("expected closed linkage solid {:?}", link.name).into());
            }
        }
    }
    let native = meshes.map(Collider::new);
    let packed = decoded.map(Collider::new);
    let mut report = Vec::new();
    // Fixed pins, arms, rod, moving studs. Check every mating pair at rest.
    for (bar, pin) in [(2, 0), (3, 1), (2, 5), (3, 6), (4, 5), (4, 6)] {
        let check = |set: &[Collider; 7]| -> Result<f64> {
            let gap = set[bar]
                .posed(|p| p)
                .closest(&set[pin].posed(|p| p), f64::INFINITY)
                .ok_or("cannot measure linkage gap")?
                .distance;
            if !(clearance..=clearance + 0.00005).contains(&gap) {
                return Err(format!(
                    "bore clearance {:.6} mm outside tolerance between {:?} and {:?}",
                    gap * 1000.,
                    meshes[bar].name,
                    meshes[pin].name
                )
                .into());
            }
            Ok(gap * 1000.)
        };
        report.push(json!({"part":meshes[bar].name,"pin":meshes[pin].name,
            "nativeGapMm":check(&native)?,"packedGapMm":check(&packed)?}));
    }
    Ok(Value::Array(report))
}

pub(super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    let names: [String; 5] = arg(args, "names")?;
    let replace = optional(args, "replace", false)?;
    if args.get("parts").is_none() || edit.selected.len() != 2 {
        return Err("select the input and output pins in order".into());
    }
    let pins = [edit.selected[0], edit.selected[1]];
    let parts = &mut edit.scene.parts;
    for (i, name) in names.iter().enumerate() {
        if !valid_name(name)
            || names[..i].contains(name)
            || pins.iter().any(|&p| parts[p].name == *name)
        {
            return Err("use five distinct part names different from the pins".into());
        }
    }
    let layout::Layout {
        shapes,
        mut report,
        clearance,
        ..
    } = layout::design(pins.map(|i| &parts[i]), &names, args, None)?;
    let colors = ["#D88841", "#168B89", "#5577AA", "#E2BD77", "#E2BD77"];
    let mut indices = [pins[0], pins[1], 0, 0, 0, 0, 0];
    for (i, (name, shape)) in names.into_iter().zip(shapes).enumerate() {
        indices[i + 2] = match (replace, parts.iter().position(|p| p.name == name)) {
            (true, Some(index)) => {
                parts[index].shape = shape;
                index
            }
            (false, None) => {
                parts.push(Part {
                    name,
                    shape,
                    color: Some(colors[i].into()),
                    material: None,
                });
                parts.len() - 1
            }
            (true, None) => return Err(format!("missing linkage part to replace {name:?}").into()),
            (false, Some(_)) => return Err(format!("part {name:?} already exists").into()),
        };
    }
    let (scene, checked) = candidate(edit.scene)?;
    let meshes = checked.meshes();
    report["bores"] = measure(indices.map(|i| meshes[i]), clearance)?;
    Ok((
        json!({"scene":scene,"bakedParts":[],"linkage":report}),
        checked,
    ))
}
