//! A few points near a flat cap cannot establish that a hole goes through.
//! Project every triangle onto the sketch and check the open radius too.
use super::super::projection::open_radius;
use super::{Bore, Result};
use crate::{glb, inspect::import, model::Mesh, operations::surface_error};
use serde_json::{json, Value};
use std::f64::consts::TAU;

const TOLERANCE: f64 = 0.00005;

pub(super) fn measure(
    mesh: &Mesh,
    bores: &[Bore],
    axes: [usize; 3],
    depth: f64,
    extra_mm: f64,
) -> Result<Value> {
    let decoded = import::glb(&glb::packed(&[mesh])?)?;
    let packed = decoded
        .meshes
        .first()
        .ok_or("missing plate in Packed GLB")?;
    let [u, v, k] = axes;
    let mut holes = vec![];
    let mut points = vec![];
    let mut replay = vec![];
    let mut peak: f64 = 0.;
    for bore in bores {
        let radius = bore.diameter / 2. + extra_mm / 1000.;
        let native = open_radius(mesh, bore.center, axes);
        let delivered = open_radius(packed, bore.center, axes);
        for r in [native, delivered] {
            if r <= 0. {
                return Err(format!("blocked through hole from {:?}", bore.source).into());
            }
            peak = peak.max((r - radius).abs());
        }
        holes.push(json!({"source":bore.source,"centerM":bore.center,
            "sourceDiameterMm":bore.diameter*1000., "diameterMm":radius*2000.,
            "nativeOpenRadiusMm":native*1000., "packedOpenRadiusMm":delivered*1000.}));
        for i in 0..32 {
            let (sin, cos) = (TAU * i as f64 / 32.).sin_cos();
            for offset in [-0.4, 0., 0.4] {
                let mut p = bore.center;
                p[u] += radius * cos;
                p[v] += radius * sin;
                p[k] += offset * depth;
                points.push(p);
                if i % 2 == 0 && offset == 0. {
                    replay.push(p);
                }
            }
        }
    }
    for surface in [mesh, packed] {
        let stats = surface_error::measure(surface, &points, TOLERANCE)?;
        let mm = stats["maxErrorMm"].as_f64().ok_or("invalid wall error")?;
        peak = peak.max(mm / 1000.);
    }
    if peak > TOLERANCE {
        return Err(format!(
            "transferred hole error {:.6} mm exceeds 0.05 mm",
            peak * 1000.
        )
        .into());
    }
    Ok(json!({
        "part":mesh.name,"holes":holes,"radialClearanceMm":extra_mm,
        "maxErrorMm":peak*1000.,"wallSamples":points.len(),
        "check":{"name":mesh.name,"points":replay,"unit":"m","tolerance":TOLERANCE}
    }))
}
