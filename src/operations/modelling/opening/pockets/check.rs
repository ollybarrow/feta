use super::{super::verify, Pocket, Result};
use crate::{
    glb,
    inspect::import,
    model::{math::V, Mesh},
    operations::{spatial, surface_error},
};
use serde_json::{json, Value};

const CONTACT_MM: f64 = 0.001;

fn contact(panel: &Mesh, source: &Mesh, k: usize, floor: f64, face: f64) -> Result<f64> {
    let direction = (face - floor).signum();
    let offset = source
        .indices
        .iter()
        .map(|&i| (f64::from(source.positions[i as usize][k]) - floor) * direction)
        .fold(f64::INFINITY, f64::min);
    // Check both sides of the requirement. Containment in projection and
    // the depth bound prevent intrusion. Distance rejects floating inserts
    // whose low point hangs over a through hole instead of reaching the seat.
    let distance = verify::gap(panel, source, 0.)?;
    if offset.abs() * 1000. > CONTACT_MM || distance > CONTACT_MM {
        return Err(format!("no verified floor contact for {:?}", source.name).into());
    }
    Ok(distance)
}

pub(super) fn measure(
    parts: &[&Mesh],
    cuts: &[Pocket],
    samples: Vec<Vec<V>>,
    axes: [usize; 3],
    depths: [f64; 2],
    mm: f64,
) -> Result<Vec<Value>> {
    let decoded = import::glb(&glb::packed(parts)?)?;
    let find = |name: &str| {
        decoded
            .meshes
            .iter()
            .find(|m| m.name == name)
            .ok_or("missing part in Packed export")
    };
    let panel = parts[0];
    let packed = find(&panel.name)?;
    for mesh in [panel, packed] {
        if !spatial::inspect(mesh)["volumeM3"].is_number() {
            return Err("pocketed panel must be a closed oriented solid".into());
        }
    }
    let mut reports = Vec::new();
    for ((source, cut), points) in parts[1..].iter().zip(cuts).zip(samples) {
        let face = depths[usize::from(cut.end)];
        let opposite = depths[usize::from(!cut.end)];
        let delivered = find(&source.name)?;
        let native_gap = verify::projection(source, axes, &cut.ring, mm)?;
        let packed_gap = verify::projection(delivered, axes, &cut.ring, mm)?;
        let native = contact(panel, source, axes[2], cut.floor, face)?;
        let exported = contact(packed, delivered, axes[2], cut.floor, face)?;
        let tolerance = 0.00005;
        for mesh in [panel, packed] {
            if surface_error::measure(mesh, &points, tolerance)?["pass"] != true {
                return Err("pocket walls or floor outside tolerance".into());
            }
        }
        reports.push(json!({
            "part":panel.name, "fromPart":source.name, "clearanceMm":mm,
            "face":if cut.end { "end" } else { "start" },
            "depthMm":(face-cut.floor).abs()*1000.,
            "remainingMm":(opposite-cut.floor).abs()*1000.,
            "projectedGapMm":native_gap, "packedProjectedGapMm":packed_gap,
            "nativeContactMm":native, "packedContactMm":exported,
            "check":{"name":panel.name,"points":points,"unit":"m","tolerance":tolerance}
        }));
    }
    Ok(reports)
}
