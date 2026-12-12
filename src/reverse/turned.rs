//! A turned part collapses to a single chain or cycle in the meridian plane.
//! Work on welded positions so UV seams, split normals and triangle ordering
//! cannot bias the principal axes or increase the recovered segment count.
mod meridian;
mod profile;
mod uv;
pub(super) use uv::aligned;
#[cfg(test)]
mod tests;
use crate::{
    mechanics::rolling::axes,
    model::{math::*, Lathe, Mesh, Shape},
};
use std::collections::BTreeMap;

pub(super) fn fit(mesh: &Mesh) -> Option<Shape> {
    // Native profiles allow at most 1024 stations by 256 segments.
    const MAX_SAMPLES: usize = 1024 * 256;
    if mesh.indices.len() > MAX_SAMPLES * 6
        || !mesh.indices.len().is_multiple_of(3)
        || mesh
            .indices
            .iter()
            .any(|&i| i as usize >= mesh.positions.len())
    {
        return None;
    }
    let mut unique = BTreeMap::new();
    let mut points = Vec::new();
    let mut welded = Vec::with_capacity(mesh.positions.len());
    for &p in &mesh.positions {
        let key = p.map(|x| if x == 0. { 0 } else { x.to_bits() });
        let index = *unique.entry(key).or_insert_with(|| {
            points.push(p);
            points.len() - 1
        });
        if index >= MAX_SAMPLES {
            return None;
        }
        welded.push(index);
    }
    if points.len() < 7 {
        return None;
    }
    let frame = axes(&points);
    let origin = scale(
        points.iter().fold([0.; 3], |s, p| add(s, p.map(f64::from))),
        1. / points.len() as f64,
    );
    let offsets: Vec<_> = points
        .iter()
        .map(|p| sub(p.map(f64::from), origin))
        .collect();
    let energy = frame.map(|u| offsets.iter().map(|&p| dot(p, u).powi(2)).sum::<f64>());
    let size = offsets.iter().map(|&p| dot(p, p)).fold(0., f64::max).sqrt();
    if !size.is_finite() || size == 0. {
        return None;
    }
    let mut candidates = Vec::new();
    for (i, axis) in frame.into_iter().enumerate() {
        // Rotation about an axis gives equal spread in both transverse directions.
        let a = energy[(i + 1) % 3];
        let b = energy[(i + 2) % 3];
        if (a - b).abs() < 0.03 * (a + b) {
            candidates.push(axis);
        }
    }
    // Equal moments leave the axis underdetermined. A cylinder can have
    // isotropic vertex spread but a strongly directional normal distribution.
    let ambiguous = candidates.len() > 1;
    let fallback = std::iter::once_with(|| normal_axes(mesh))
        .take(usize::from(ambiguous))
        .flatten();
    for axis in candidates.into_iter().chain(fallback) {
        // Start above the quantization noise floor. Tighter passes resolve
        // neighboring grooves that collapsed into a single candidate row.
        for epsilon in [
            size * 0.0024,
            size * 0.0006,
            size * 0.00016,
            size * 0.000004,
        ] {
            let Some(rows) = meridian::project(&offsets, axis, epsilon) else {
                continue;
            };
            let Some((profile, closed)) = profile::trace(mesh, &welded, &offsets, &rows, axis)
            else {
                continue;
            };
            let segments = rows.segments;
            return Some(Shape::Lathe(Lathe {
                origin,
                axis,
                segments,
                profile,
                closed,
            }));
        }
    }
    None
}

// Weight each face by area and include its opposite to remove any bias
// due to open ends. This also works on unoriented or duplicated cap normals.
fn normal_axes(mesh: &Mesh) -> [V; 3] {
    let mut directions = Vec::new();
    for &[i, j, k] in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = [i, j, k].map(|id| mesh.positions[id as usize].map(f64::from));
        let n = cross(sub(b, a), sub(c, a));
        if let Some(u) = unit(n) {
            let weighted = scale(u, dot(n, n).sqrt().sqrt());
            directions.push(weighted.map(|x| x as f32));
            directions.push(weighted.map(|x| -x as f32));
        }
    }
    axes(&directions)
}
