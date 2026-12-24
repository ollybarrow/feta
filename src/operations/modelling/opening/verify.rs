//! Check containment in projection and the actual assembled 3D clearance.
//! A minimum surface distance alone can also describe an enclosed component.
use super::{project::triangles, Point, Result};
use crate::{
    collision::{segment_gap2, Collider},
    glb,
    inspect::import,
    model::{caps::turn, Mesh},
    operations::surface_error,
};
use serde_json::{json, Value};

const TOLERANCE_MM: f64 = 0.05;

fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().cycle().skip(1).copied())
}

fn inside(p: Point, ring: &[Point]) -> bool {
    edges(ring)
        .filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && (turn(*a, *b, p) > 0.) == (b[1] > a[1]))
        .count()
        % 2
        == 1
}

pub(super) fn projection(mesh: &Mesh, axes: [usize; 3], ring: &[Point], mm: f64) -> Result<f64> {
    let flat = |[x, y]: Point| [x, y, 0.];
    let mut best = f64::INFINITY;
    // Each projected triangle starts inside the simple opening. No edge
    // may approach or cross the boundary, even on a face viewed edge-on.
    for [a, b, c] in triangles(mesh, axes) {
        if !inside(a, ring) {
            return Err("component outside opening".into());
        }
        for (p, q) in edges(ring) {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                best = best.min(segment_gap2(flat(p), flat(q), flat(x), flat(y)));
            }
        }
    }
    let result = best.sqrt() * 1000.;
    if !(mm..=mm + TOLERANCE_MM).contains(&result) {
        return Err(format!("projected clearance {result:.6} mm outside tolerance").into());
    }
    Ok(result)
}

pub(super) fn gap(panel: &Mesh, source: &Mesh, mm: f64) -> Result<f64> {
    let a = Collider::new(panel);
    let b = Collider::new(source);
    let closest = a
        .posed(|p| p)
        .closest(&b.posed(|p| p), f64::INFINITY)
        .ok_or("cannot measure component gap")?;
    let result = closest.distance * 1000.;
    if !(mm..=mm + TOLERANCE_MM).contains(&result) {
        return Err(format!("assembled clearance {result:.6} mm outside tolerance").into());
    }
    Ok(result)
}

pub(super) fn measure(
    panel: &Mesh,
    source: &Mesh,
    axes: [usize; 3],
    ring: &[Point],
    mid: f64,
    mm: f64,
) -> Result<Value> {
    let projected = projection(source, axes, ring, mm)?;
    let native = gap(panel, source, mm)?;
    let decoded = import::glb(&glb::packed(&[panel, source])?)?;
    let find = |name: &str| {
        decoded
            .meshes
            .iter()
            .find(|m| m.name == name)
            .ok_or("part missing in Packed export")
    };
    let packed = find(&panel.name)?;
    let delivered = gap(packed, find(&source.name)?, mm)?;

    let [u, v, k] = axes;
    let points: Vec<_> = edges(ring)
        .step_by(ring.len().div_ceil(128))
        .map(|(a, b)| {
            let mut p = [0.; 3];
            p[k] = mid;
            p[u] = (a[0] + b[0]) * 0.5;
            p[v] = (a[1] + b[1]) * 0.5;
            p
        })
        .collect();
    let tolerance = TOLERANCE_MM / 1000.;
    for mesh in [panel, packed] {
        if surface_error::measure(mesh, &points, tolerance)?["pass"] != true {
            return Err("opening wall outside tolerance".into());
        }
    }
    Ok(
        json!({"part":panel.name,"fromPart":source.name,"clearanceMm":mm,
      "projectedGapMm":projected,"nativeGapMm":native,"packedGapMm":delivered,
      "vertices":ring.len(),"check":{"name":panel.name,"points":points,"unit":"m","tolerance":tolerance}}),
    )
}
