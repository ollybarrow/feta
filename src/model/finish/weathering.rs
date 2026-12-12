//! Face-aware wear and dirt masks. Positions are welded for adjacency only,
//! so UV seams or split normals alone never make a wear line.
use super::{maps::N, projection::bounds, Mesh};
use crate::model::math::{dot, unit};
use std::collections::HashMap;

pub(super) fn dust(mesh: &mut Mesh, amount: f32) {
    let (lo, hi) = bounds(mesh);
    if mesh.colors.is_empty() {
        mesh.colors.resize(mesh.positions.len(), [1.; 4]);
    }
    for (i, rgba) in mesh.colors.iter_mut().enumerate() {
        let height = (mesh.positions[i][1] - lo[1]) / (hi[1] - lo[1]).max(1e-10);
        // Ground splash and accumulated dust on upward facing surfaces.
        let mask = amount * (0.48 * (1. - height).powi(3) + 0.22 * mesh.normals[i][1].max(0.));
        for (v, tint) in rgba.iter_mut().zip([0.63, 0.8, 1.]) {
            *v *= 1. - mask * tint;
        }
    }
}

pub(super) fn edges(mesh: &Mesh) -> Result<Vec<u8>, String> {
    let mut ids = HashMap::new();
    let weld: Vec<_> = mesh
        .positions
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let key = p.map(|v| if v == 0. { 0 } else { v.to_bits() });
            *ids.entry(key).or_insert(i as u32)
        })
        .collect();
    drop(ids);
    let mut open = HashMap::new();
    let mut mask = vec![0; N * N];
    let mut budget = 16_000_000usize;
    let mut line = |[a, b]: [u32; 2]| -> Result<(), String> {
        let [[u, v], [x, y]] = [a, b].map(|i| mesh.texcoords[i as usize]);
        let steps = (((u - x).abs().max((v - y).abs()) * N as f32).ceil() as usize).max(1);
        budget = budget
            .checked_sub(steps)
            .ok_or("edge wear exceeded UV length budget")?;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let index = |w: f32| ((w.rem_euclid(1.) * N as f32) as usize) % N;
            mask[index(u + (x - u) * t) + N * index(v + (y - v) * t)] = 255;
        }
        Ok(())
    };
    for tri in mesh.indices.as_chunks::<3>().0 {
        let n = unit(mesh.face_vector(tri)).ok_or("invalid face for edge wear")?;
        for j in 0..3 {
            let pair = [tri[j], tri[(j + 1) % 3]];
            let mut key = pair.map(|i| weld[i as usize]);
            key.sort_unstable();
            if let Some((other, adjacent)) = open.remove(&key) {
                if dot(n, adjacent) < 0.866 {
                    line(pair)?;
                    line(other)?;
                }
            } else {
                open.insert(key, (pair, n));
            }
        }
    }
    for (pair, _) in open.into_values() {
        line(pair)?;
    }
    // A narrow, feathered band either side of the edge in texture space.
    for value in [165, 83, 24] {
        let old = mask.clone();
        for (i, p) in mask.iter_mut().enumerate() {
            let x = i % N;
            let y = i / N;
            if [
                y * N + (x + N - 1) % N,
                y * N + (x + 1) % N,
                (i + N) % (N * N),
                (i + N * N - N) % (N * N),
            ]
            .iter()
            .any(|&j| old[j] > 0)
            {
                *p = (*p).max(value);
            }
        }
    }
    Ok(mask)
}
