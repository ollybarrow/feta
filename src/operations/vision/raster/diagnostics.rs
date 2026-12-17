use super::{
    charge, samples, trace, triangles::Hit, Camera, Diagnostics, Frame, Mesh, Result, EMPTY, V,
};
use crate::model::math::unit;
use std::cmp::Reverse;

impl Diagnostics {
    pub fn world(&self, x: usize, y: usize) -> Option<V> {
        let size = self.raster.size;
        if x >= size || y >= size || self.raster.pixels[y * size + x] == EMPTY {
            return None;
        }
        Some(self.camera.world(x, y, self.depths[y * size + x]))
    }
}

fn srgb(linear: f64) -> u8 {
    let channel = if linear <= 0.0031308 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1. / 2.4) - 0.055
    };
    (255. * channel).round() as u8
}

fn interpolate<const N: usize>(face: [u32; 3], hit: &Hit, values: &[[f32; N]]) -> V {
    let [a, b, c] = face.map(|i| values[i as usize].map(f64::from));
    std::array::from_fn(|k| a[k] + hit.s * (b[k] - a[k]) + hit.t * (c[k] - a[k]))
}

// Shade only the winning sample. Alpha and texture maps are intentionally
// ignored to keep the visible geometry in exact agreement with inspect_views.
fn shade(mesh: &Mesh, camera: &Camera, face: [u32; 3], hit: &Hit) -> [u8; 4] {
    let normal = interpolate(face, hit, &mesh.normals);
    let light = unit(normal).map_or(0.42, |n| camera.illumination(n));
    let colour = if mesh.colors.is_empty() {
        [1.; 3]
    } else {
        interpolate(face, hit, &mesh.colors)
    };
    let [r, g, b] = std::array::from_fn(|k| srgb(mesh.color[k] as f64 * colour[k] * light));
    [r, g, b, 255]
}

pub(in crate::operations::vision) fn diagnose(
    meshes: &[&Mesh],
    view: &str,
    size: usize,
    frame: Frame,
    budget: &mut usize,
) -> Result<Diagnostics> {
    let (mut raster, camera, depths) = trace(meshes, view, size, 1, frame, budget)?;
    // Revisit the samples now that the final owner is known. This keeps only
    // one stamp per pixel, even for a stack of hundreds of overlapping parts.
    charge(budget, size * size + meshes.len() * meshes.len())?;
    let mut shaded = vec![[0; 4]; size * size];
    let mut seen = vec![EMPTY; size * size];
    let mut projected_bounds = Vec::with_capacity(meshes.len());
    let mut blockers = Vec::with_capacity(meshes.len());
    let mut clipped = Vec::with_capacity(meshes.len());
    for (id, mesh) in meshes.iter().enumerate() {
        charge(budget, mesh.indices.len() + mesh.positions.len())?;
        clipped.push(camera.clips(mesh));
        let mut counts = vec![0; meshes.len()];
        let (mut left, mut top, mut right, mut bottom) = (size, size, 0, 0);
        samples(mesh, &camera, size, budget, |face, hit| {
            let i = hit.pixel;
            let owner = raster.pixels[i];
            if seen[i] != id {
                seen[i] = id;
                left = left.min(i % size);
                top = top.min(i / size);
                right = right.max(i % size + 1);
                bottom = bottom.max(i / size + 1);
                if owner != id && owner != EMPTY {
                    counts[owner] += 1;
                }
            }
            if owner == id && hit.depth == depths[i] && shaded[i][3] == 0 {
                shaded[i] = shade(mesh, &camera, face, &hit);
            }
        })?;
        projected_bounds.push((left < right).then(|| [left, top, right - left, bottom - top]));
        let mut ranked: Vec<_> = counts
            .into_iter()
            .enumerate()
            .filter(|&(_, n)| n > 0)
            .collect();
        ranked.sort_unstable_by_key(|&(id, n)| (Reverse(n), id));
        blockers.push(ranked);
    }
    raster.clipped = clipped.contains(&true);
    Ok(Diagnostics {
        raster,
        shaded,
        projected_bounds,
        clipped,
        blockers,
        camera,
        depths,
    })
}
