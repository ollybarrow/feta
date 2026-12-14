//! Conservative first-order cost model. Slicer reports supersede these estimates.
use super::Settings;
use crate::model::{
    math::{cross, dot, sub},
    Mesh,
};
use serde_json::{json, Value};
use std::f64::consts::PI;

pub(super) fn estimate(meshes: &[&Mesh], profile: &Settings, valid: bool) -> Value {
    let mut volume = 0.;
    let mut area = 0.;
    let mut used = 0.;
    let mut height = 0_f64;
    let mut bounds: Vec<([f64; 3], [f64; 3])> = vec![];
    let resin = profile.process == "resin";
    let mut overlaps = 0;
    for m in meshes {
        let mut part = 0.;
        let mut shell = 0.;
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let origin = m.positions[m.indices[0] as usize].map(|v| f64::from(v) * 1000.);
        for face in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = face.map(|i| {
                let p = m.positions[i as usize].map(|v| f64::from(v) * 1000.);
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
                p
            });
            let n = cross(sub(b, a), sub(c, a));
            area += dot(n, n).sqrt() * 0.5;
            part += dot(sub(a, origin), n) / 6.;
            // Orthogonal projection of shell depths onto this triangle.
            shell += 0.5
                * (n[1].abs() * profile.layer_mm * profile.solid_layers as f64
                    + n[0].hypot(n[2]) * profile.nozzle_mm * profile.walls as f64);
        }
        height = height.max(hi[1]);
        for &(l, h) in &bounds {
            if (0..3).all(|i| lo[i].max(l[i]) + 1e-4 < hi[i].min(h[i])) {
                overlaps += 1;
            }
        }
        bounds.push((lo, hi));
        let part = part.abs();
        volume += part;
        used += if resin {
            part
        } else {
            shell.min(part) + (part - shell).max(0.) * profile.infill_percent / 100.
        };
    }
    let ratio = height / profile.layer_mm;
    let layers = (ratio - ratio * f64::from(f32::EPSILON)).ceil().max(1.) as u64;
    let grams = used / 1000. * profile.density;
    let mut estimate = json!({"layers":layers,"area_mm2":area,"overlapping_bounds_pairs":overlaps,
      "approximate":true,"solid_volume_mm3":null,"material_ml":null,"mass_g":null,"cost":null,"filament_mm":null,
      "deposition_time_s":null,"exposure_time_s":null});
    if valid {
        estimate["solid_volume_mm3"] = json!(volume);
        estimate["material_ml"] = json!(used / 1000.);
        estimate["mass_g"] = json!(grams);
        estimate["cost"] = json!(grams * profile.price_kg / 1000.);
        if resin {
            estimate["exposure_time_s"] =
                json!(profile.initial_exposure_s + (layers - 1) as f64 * profile.exposure_s);
        } else {
            estimate["filament_mm"] = json!(used / (PI * (profile.filament_mm / 2.).powi(2)));
            estimate["deposition_time_s"] =
                json!(used / (profile.nozzle_mm * profile.layer_mm * profile.speed_mm_s));
        }
    }
    estimate
}
