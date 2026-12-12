//! Box projection. Split only vertices that span multiple charts. Keep
//! authored normals and colours identical across the new UV seams.
use super::super::{indexed::MAX_VERTICES, Mesh};

pub(super) fn bounds(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
    let mut lo = mesh.positions[0];
    let mut hi = lo;
    for point in &mesh.positions {
        for i in 0..3 {
            lo[i] = lo[i].min(point[i]);
            hi[i] = hi[i].max(point[i]);
        }
    }
    (lo, hi)
}

pub(super) fn uv(mesh: &mut Mesh) -> Result<(), String> {
    let (lo, hi) = bounds(mesh);
    let isolated = mesh.surface.detail.and_then(|d| d.edge_wear).unwrap_or(0.) > 0.
        && mesh.surface.textures().iter().all(Option::is_none);
    let mut charts = vec![[u32::MAX; 6]; mesh.positions.len()];
    let mut out = Mesh::default();
    out.indices.reserve(mesh.indices.len());
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let face = mesh.face_vector(triangle);
        let axis = (0..3)
            .max_by(|&a, &b| face[a].abs().total_cmp(&face[b].abs()))
            .unwrap();
        let flip = face[axis] < 0.;
        let chart = axis * 2 + usize::from(flip);
        let [u, v] = [[2, 1], [0, 2], [0, 1]][axis];
        let span = (hi[u] - lo[u]).max(hi[v] - lo[v]);
        for &index in triangle {
            let i = index as usize;
            let slot = &mut charts[i][chart];
            if *slot == u32::MAX {
                if out.positions.len() >= MAX_VERTICES {
                    return Err("automatic UV seams exceed the mesh vertex limit".into());
                }
                *slot = out.positions.len() as u32;
                let p = mesh.positions[i];
                let coord = |k: usize| (p[k] - lo[k] - (hi[k] - lo[k]) * 0.5) / span;
                out.positions.push(p);
                out.normals.push(mesh.normals[i]);
                if !mesh.colors.is_empty() {
                    out.colors.push(mesh.colors[i]);
                }
                // Give each direction its own padded island for edge masks.
                // Otherwise reuse the whole tile for maximum texture density.
                let sign = if flip ^ (axis != 2) { -1. } else { 1. };
                let (cx, cy, scale) = if isolated {
                    (
                        (axis as f32 + 0.5) / 3.,
                        if flip { 0.75 } else { 0.25 },
                        0.29,
                    )
                } else {
                    (0.5, 0.5, 0.96)
                };
                out.texcoords
                    .push([cx + scale * sign * coord(u), cy - scale * coord(v)]);
            }
            out.indices.push(*slot);
        }
    }
    out.name = std::mem::take(&mut mesh.name);
    out.surface = std::mem::take(&mut mesh.surface);
    out.color = mesh.color;
    *mesh = out;
    Ok(())
}
