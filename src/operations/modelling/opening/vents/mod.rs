//! Fit a removable bank of native slot contours to an existing panel.
mod layout;
mod schema;
mod strips;
mod verify;

use super::{
    super::optional, arg, candidate, index, normal, plate, project::triangles, Edit, Point, Result,
    Session,
};
use crate::{
    glb,
    inspect::import,
    model::{Contour, Mesh, ProfileExtrusion},
};
use layout::Fit;
pub(in super::super) use schema::descriptor;
use serde_json::{json, Value};
use std::collections::HashSet;

fn dimensions(args: &Value) -> Result<Fit> {
    let width: f64 = arg(args, "slotWidthMm")?;
    let web: f64 = arg(args, "minWebMm")?;
    let length: f64 = optional(args, "maxSlotLengthMm", 16. * width)?;
    let target: f64 = arg(args, "minOpenAreaMm2")?;
    if !(0.2..=100.).contains(&width)
        || !(0.1..=100.).contains(&web)
        || length < 2. * width
        || target / 1e6 <= 0.
    {
        return Err("use positive area, 0.2–100 mm width, 0.1–100 mm web, maximum length at least twice the width".into());
    }
    Ok(Fit {
        width: width / 1000.,
        web: web / 1000.,
        length: length / 1000.,
        target: target / 1e6,
    })
}

fn remove_previous(spec: &mut ProfileExtrusion, args: &Value) -> Result<()> {
    if args.get("previousSlots").is_some() {
        let old: Vec<Contour> = arg(args, "previousSlots")?;
        if !(1..=128).contains(&old.len())
            || old.iter().any(|c| !matches!(c, Contour::Slot { .. }))
            || !spec.holes.ends_with(&old)
        {
            return Err("previousSlots must match the trailing slots on the current panel".into());
        }
        spec.holes.truncate(spec.holes.len() - old.len());
    }
    Ok(())
}

pub(in super::super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    if edit.selected.len() != 1 || args.get("parts").is_none() {
        return Err("select one panel for the vents".into());
    }
    let fit = dimensions(args)?;
    let target = edit.selected[0];
    let names: Vec<&str> = optional(args, "avoidParts", vec![])?;
    let mut seen = HashSet::from([target]);
    if names.len() > 32 {
        return Err("at most 32 parts to avoid".into());
    }
    let mut obstacles = vec![];
    for name in &names {
        let i = index(&edit.scene, name)?;
        if !seen.insert(i) {
            return Err("use distinct obstacle names and exclude the vent panel".into());
        }
        obstacles.push(edit.meshes[i]);
    }
    if obstacles.iter().map(|m| m.indices.len() / 3).sum::<usize>() > 8192 {
        return Err("project at most 8192 obstacle triangles".into());
    }

    let shape = &mut edit.scene.parts[target].shape;
    let axis = normal(shape)?;
    let spec = plate(shape, axis)?;
    remove_previous(spec, args)?;
    let axes = spec.plane.axes();
    let rings = spec.rings()?;
    let field = strips::Field {
        edges: rings
            .iter()
            .flat_map(|ring| strips::edges(ring).map(|(a, b)| [a, b]))
            .collect(),
        shadows: obstacles.iter().flat_map(|m| triangles(m, axes)).collect(),
    };
    let cuts = fit.plan(spec, field)?;
    let stock = spec.clone();
    spec.holes.extend_from_slice(&cuts);
    let (scene, checked) = candidate(edit.scene)?;
    let panel = checked.meshes()[target];
    let native = verify::measure(&stock, &rings, &cuts, panel, &obstacles, &fit)?;
    let mut meshes = vec![panel];
    meshes.extend(obstacles);
    let decoded = import::glb(&glb::packed(&meshes)?)?;
    let find = |name: &str| {
        decoded
            .meshes
            .iter()
            .find(|m| m.name == name)
            .ok_or("missing part in Packed GLB")
    };
    let packed_refs = names
        .iter()
        .map(|name| find(name))
        .collect::<std::result::Result<Vec<&Mesh>, _>>()?;
    let packed = verify::measure(
        &stock,
        &rings,
        &cuts,
        find(&panel.name)?,
        &packed_refs,
        &fit,
    )?;
    let report = json!({"part":panel.name,"slotCount":cuts.len(),"slots":cuts,"avoidParts":names,
        "minOpenAreaMm2":fit.target*1e6,"minWebMm":fit.web*1000.,
        "nativeOpenAreaMm2":native.area*1e6,"packedOpenAreaMm2":packed.area*1e6,
        "nativeWebLowerBoundMm":native.web*1000.,"packedWebLowerBoundMm":packed.web*1000.,
        "nativeOpenRadiusMm":native.radius*1000.,"packedOpenRadiusMm":packed.radius*1000.});
    Ok((
        json!({"scene":scene,"bakedParts":[],"vents":report}),
        checked,
    ))
}
