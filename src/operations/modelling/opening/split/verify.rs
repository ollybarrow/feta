//! Check the assembled joints, bed envelope and the original outside dimensions.
use super::{super::verify::gap, Joint, Result, Session};
use crate::{collision::bvh::Bounds, glb, inspect::import, model::Mesh, operations::spatial};
use serde_json::{json, Value};

fn position(mesh: &Mesh) -> impl Iterator<Item = [f64; 3]> + '_ {
    mesh.indices
        .iter()
        .map(|&i| mesh.positions[i as usize].map(f64::from))
}

fn inspect(parts: &[&Mesh], joint: &Joint, axes: [usize; 3], original: Bounds) -> Result<()> {
    let [u, v, k] = axes;
    for m in parts {
        let audit = spatial::inspect(m);
        if audit["watertight"] != true
            || audit["topology"]["components"] != 1
            || audit["volumeM3"].as_f64().is_none_or(|x| x <= 0.)
        {
            return Err(format!("{:?} must be one closed oriented solid", m.name).into());
        }
        let bounds = Bounds::of(position(m));
        let size = |i: usize| bounds.high[i] - bounds.low[i];
        // One micron for float32 coordinates in the native print mesh.
        if size(k) > joint.usable[2] + 1e-6
            || joint
                .capacity(size(v) - 1e-6)
                .is_none_or(|cap| size(u) > cap + 1e-6)
        {
            return Err(format!("{:?} exceeds the flat bed envelope", m.name).into());
        }
    }
    let bounds = Bounds::of(parts.iter().flat_map(|m| position(m)));
    for i in 0..3 {
        if (bounds.high[i] - original.high[i]).abs() > 0.00005
            || (bounds.low[i] - original.low[i]).abs() > 0.00005
        {
            return Err("split changed the outside dimensions by over 0.05 mm".into());
        }
    }
    Ok(())
}

pub(super) fn check(
    session: &Session,
    names: &[String],
    cuts: &[f64],
    mm: f64,
    joint: &Joint,
    axes: [usize; 3],
    original: Bounds,
) -> Result<Vec<Value>> {
    fn select<'a>(pool: Vec<&'a Mesh>, names: &[String]) -> Result<Vec<&'a Mesh>> {
        names
            .iter()
            .map(|name| {
                pool.iter()
                    .copied()
                    .find(|m| &m.name == name)
                    .ok_or_else(|| "missing split section".into())
            })
            .collect()
    }
    let native = select(session.meshes(), names)?;
    let decoded = import::glb(&glb::packed(&native)?)?;
    let packed = select(decoded.meshes.iter().collect(), names)?;
    inspect(&native, joint, axes, original)?;
    inspect(&packed, joint, axes, original)?;
    cuts.iter()
        .enumerate()
        .map(|(i, &x)| {
            Ok(
                json!({"positionMm":x*1000.,"left":names[i],"right":names[i+1],
            "nativeGapMm":gap(native[i],native[i+1],mm)?,
            "packedGapMm":gap(packed[i],packed[i+1],mm)?}),
            )
        })
        .collect()
}
