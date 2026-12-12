//! Compare both surfaces, including triangle interiors. Area and winding
//! reject hollow or doubled bodies whose silhouettes would match a solid.
use crate::{
    collision::Collider,
    model::{math::*, Mesh},
};

pub(super) fn triangle(m: &Mesh, i: &[u32]) -> [V; 3] {
    [0, 1, 2].map(|k| m.positions[i[k] as usize].map(f64::from))
}
fn area(m: &Mesh) -> f64 {
    m.indices
        .chunks_exact(3)
        .map(|i| {
            let [a, b, c] = triangle(m, i);
            let v = cross(sub(b, a), sub(c, a));
            dot(v, v).sqrt()
        })
        .sum()
}
fn directed(source: &Mesh, target: &Mesh, tolerance: f64, orientation: bool) -> Option<f64> {
    let mut peak = 0f64;
    let collider = Collider::new(target);
    let shape = collider.posed(|x| x);
    for p in &source.positions {
        peak = peak.max(shape.point_distance(p.map(f64::from), tolerance)?.0);
    }
    for tri in source.indices.chunks_exact(3) {
        let [a, b, c] = triangle(source, tri);
        let face = unit(cross(sub(b, a), sub(c, a)))?;
        let p = scale(add(add(a, b), c), 1. / 3.);
        let (distance, normal) = shape.point_distance(p, tolerance)?;
        if orientation && dot(face, normal) < 0.8 {
            return None;
        }
        peak = peak.max(distance);
    }
    Some(peak)
}
/// The maximum sampled gap is an estimate, not a bound over the full surface.
pub(super) fn error(a: &Mesh, b: &Mesh, tolerance: f64) -> Option<f64> {
    let (x, y) = (area(a), area(b));
    if x == 0. || (x - y).abs() > x * 0.005 {
        return None;
    }
    Some(directed(a, b, tolerance, true)?.max(directed(b, a, tolerance, true)?))
}

/// Separate the error of the editable fit from additional Packed quantization.
pub(super) fn packed(
    input: &[Mesh],
    output: &[u8],
    parts: &mut [serde_json::Value],
) -> Result<f64, String> {
    let actual = crate::inspect::import::glb(output)?;
    if actual.meshes.len() != input.len() {
        return Err("reconstruction lost a mesh".into());
    }
    let pairs = input.iter().zip(actual.meshes.iter()).collect();
    let errors = super::batch::map(pairs, |(a, b)| {
        if a.name != b.name {
            return Err("reconstruction changed part order".into());
        }
        let gap = |u, v| {
            directed(u, v, f64::INFINITY, false)
                .ok_or_else(|| format!("could not verify packed surface {:?}", a.name))
        };
        Ok(1000. * gap(a, b)?.max(gap(b, a)?))
    })?;
    let mut max = 0f64;
    for (p, v) in parts.iter_mut().zip(errors) {
        p["packedGapMm"] = serde_json::json!(v);
        max = max.max(v);
    }
    Ok(max)
}
