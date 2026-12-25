use super::{super::verify, Bounds, Cut, Layout, Result};
use crate::{
    glb,
    inspect::import,
    model::{math::V, Mesh},
    operations::{spatial, surface_error},
};
use serde_json::{json, Value};

const AXES: [&str; 3] = ["x", "y", "z"];
const TOLERANCE: f64 = 0.00005;

// A locked insert can have different extrema on the Packed position grid.
// Decode them before sizing the joints. Never change the insert's material
// or quantization policy to make it fit.
pub(super) fn delivered(meshes: &[&Mesh], sources: &[usize]) -> Result<Vec<Bounds>> {
    let inserts: Vec<_> = sources.iter().map(|&i| meshes[i]).collect();
    let decoded = import::glb(&glb::packed(&inserts)?)?;
    inserts
        .iter()
        .map(|insert| {
            let mesh = decoded
                .meshes
                .iter()
                .find(|m| m.name == insert.name)
                .ok_or("missing insert in Packed export")?;
            Ok(Bounds::of(
                mesh.indices
                    .iter()
                    .map(|&i| mesh.positions[i as usize].map(f64::from)),
            ))
        })
        .collect()
}

fn sample(layout: &Layout, cut: &Cut) -> Vec<V> {
    let (k, w, r) = (layout.thickness, layout.width, layout.run);
    let bounds = layout.stock;
    let mut points = Vec::new();
    for a in [0.05, 0.5, 0.95] {
        let mut p = [0.; 3];
        p[r] = bounds.low[r] + a * (bounds.high[r] - bounds.low[r]);
        for b in [0.1, 0.5, 0.9] {
            p[k] = cut.floor;
            p[w] = cut.start + b * (cut.end - cut.start);
            points.push(p);
            p[k] = cut.floor + b * (cut.face - cut.floor);
            for cheek in [cut.start, cut.end] {
                p[w] = cheek;
                points.push(p);
            }
        }
    }
    points
}

pub(super) fn measure(
    meshes: &[&Mesh],
    layouts: &[Layout],
    sources: &[usize],
    mm: f64,
) -> Result<Vec<Value>> {
    let mut parts: Vec<_> = layouts.iter().map(|layout| meshes[layout.target]).collect();
    parts.extend(sources.iter().map(|&i| meshes[i]));
    let decoded = import::glb(&glb::packed(&parts)?)?;
    let find = |name: &str| {
        decoded
            .meshes
            .iter()
            .find(|m| m.name == name)
            .ok_or("missing part in Packed export")
    };
    let mut reports = Vec::new();
    for layout in layouts {
        let panel = meshes[layout.target];
        let packed = find(&panel.name)?;
        for mesh in [panel, packed] {
            if !spatial::inspect(mesh)["volumeM3"].is_number() {
                return Err("panel with dados must be a closed oriented solid".into());
            }
        }
        let r = layout.run;
        for cut in &layout.cuts {
            let source = meshes[cut.source];
            let native = verify::gap(panel, source, mm)?;
            let delivered = verify::gap(packed, find(&source.name)?, mm)?;
            let points = sample(layout, cut);
            for mesh in [panel, packed] {
                if surface_error::measure(mesh, &points, TOLERANCE)?["pass"] != true {
                    return Err("dado cheek or floor outside tolerance".into());
                }
            }
            let sign = if cut.high { "+" } else { "-" };
            reports.push(json!({
                "part":panel.name,"fromPart":source.name,
                "face":format!("{sign}{}",AXES[layout.thickness]),"axis":AXES[r],
                "startMm":(cut.start-layout.stock.low[layout.width])*1000.,
                "widthMm":(cut.end-cut.start)*1000.,"depthMm":(cut.face-cut.floor).abs()*1000.,
                "lengthMm":(layout.stock.high[r]-layout.stock.low[r])*1000.,
                "remainingMm":cut.remaining*1000.,"clearanceMm":mm,
                "nativeGapMm":native,"packedGapMm":delivered,
                "check":{"name":panel.name,"points":points,"unit":"m","tolerance":TOLERANCE}
            }));
        }
    }
    Ok(reports)
}
