//! Compare against the old mesh with only the tip-side stations translated.
//! Check the actual projected length as well as distances to the new surface.
use super::{Change, Result, V};
use crate::{
    glb,
    inspect::import,
    model::{
        math::{add, dot, scale, sub},
        Mesh,
    },
    operations::surface_error,
};
use serde_json::{json, Value};

const TOLERANCE: f64 = 0.00005;

fn ends(mesh: &Mesh, direction: V) -> [f64; 2] {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for p in &mesh.positions {
        let s = dot(p.map(f64::from), direction);
        lo = lo.min(s);
        hi = hi.max(s);
    }
    [lo, hi]
}

pub(super) fn measure(old: &Mesh, new: &Mesh, change: &Change, by: f64) -> Result<Value> {
    let n = old.positions.len();
    if n > surface_error::MAX_POINTS || n != new.positions.len() || old.indices != new.indices {
        return Err("extension requires stable topology and at most 16384 vertices".into());
    }
    let d = change.direction;
    let delta = by / 1000.;
    let [lo, hi] = ends(old, d);
    if !(lo < change.cut && change.cut < hi) {
        return Err("cannot resolve fixed and moving ends at mesh precision".into());
    }
    let mut expected = Vec::with_capacity(n);
    let mut peak: f64 = 0.;
    for (&p, &q) in old.positions.iter().zip(&new.positions) {
        let mut target = p.map(f64::from);
        if dot(target, d) > change.cut {
            target = add(target, scale(d, delta));
        }
        let diff = sub(q.map(f64::from), target);
        peak = peak.max(dot(diff, diff).sqrt());
        expected.push(target);
    }
    let decoded = import::glb(&glb::packed(&[new])?)?;
    let packed = decoded
        .meshes
        .first()
        .ok_or("missing extended mesh in GLB")?;
    let original = import::glb(&glb::packed(&[old])?)?;
    let before = original
        .meshes
        .first()
        .ok_or("missing original mesh in GLB")?;
    let [start, end] = ends(before, d);
    let [a, b] = ends(packed, d);
    let [u, v] = ends(new, d);
    let surface = surface_error::measure(packed, &expected, TOLERANCE)?;
    peak = peak.max(surface["maxErrorMm"].as_f64().unwrap() / 1000.);
    // Check packed-to-packed drift too. Quantization can vary with length.
    for ([lo, hi], [a, b]) in [
        ([lo, hi], [u, v]),
        ([lo, hi], [a, b]),
        ([start, end], [a, b]),
    ] {
        let target_span = hi - lo + delta;
        let length_error = (b - a - target_span).abs();
        peak = peak
            .max((a - lo).abs())
            .max((b - hi - delta).abs())
            .max(length_error);
        if length_error >= delta.abs() / 2. {
            return Err("change too small to resolve at delivery precision".into());
        }
    }
    if peak > TOLERANCE {
        return Err(format!("extension error {:.6} mm exceeds 0.05 mm", peak * 1000.).into());
    }
    // Bound recipe response size. Always retain both end witnesses for replay.
    expected.sort_by(|a, b| {
        dot(*a, d)
            .total_cmp(&dot(*b, d))
            .then_with(|| a.partial_cmp(b).unwrap())
    });
    expected.dedup();
    let n_points = expected.len();
    let mut points: Vec<_> = expected.iter().step_by(n_points.div_ceil(32)).collect();
    if points.last().copied() != expected.last() {
        points.push(&expected[n_points - 1]);
    }
    Ok(json!({
        "part":old.name, "kind":change.kind, "direction":d, "byMm":by,
        "beforeMm":(hi-lo)*1000., "afterMm":(v-u)*1000.,
        "packedBeforeMm":(end-start)*1000., "packedAfterMm":(b-a)*1000.,
        "fixedEndDriftMm":(a-start).abs()*1000.,
        "maxErrorMm":peak*1000., "verticesChecked":n,
        "check":{"name":old.name,"points":points,"unit":"m","tolerance":TOLERANCE}
    }))
}
