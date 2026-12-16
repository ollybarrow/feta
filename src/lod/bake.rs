//! Transfer smooth high-resolution normals into a reduced mesh's UV chart.
//! Both meshes must use the same parametrization in the same coordinate frame.
mod raster;
#[cfg(test)]
mod tests;

use crate::model::{tangents, Mesh};
use base64::{engine::general_purpose::STANDARD, Engine};
use raster::Hit;

type V = [f32; 3];
fn dot(a: V, b: V) -> f32 {
    (0..3).map(|k| a[k] * b[k]).sum()
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(v: V) -> Option<V> {
    let len = dot(v, v).sqrt();
    (len.is_finite() && len > 1e-8).then(|| v.map(|x| x / len))
}

fn project(h: Hit, l: Hit, high: &Mesh, low: &Mesh, basis: &[[f32; 4]]) -> Option<V> {
    let target = unit(h.sample(&high.normals))?;
    let n = unit(l.sample(&low.normals))?;
    let raw = l.sample(basis);
    let along = dot(raw, n);
    let t = unit(std::array::from_fn(|k| raw[k] - along * n[k]))?;
    let sign = basis[l.vertices[0]][3];
    let z = dot(n, target);
    // Keep reversed normals from painting the back of a folded surface.
    if z < 0. {
        return None;
    }
    Some([dot(target, t), dot(target, cross(n, t)) * sign, z])
}

fn png(n: usize, pixels: &[u8]) -> Option<String> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, n as u32, n as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_compression(png::Compression::Best);
        enc.set_filter(png::FilterType::Up);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(pixels).ok()?;
        writer.finish().ok()?;
    }
    (bytes.len() <= 1 << 20).then(|| STANDARD.encode(bytes))
}

// Test decoded, bilinearly filtered texels against the high surface before
// committing the new map. Reject unresolved frequencies and quantization noise.
fn improves(pixels: &[u8], n: usize, targets: &[(usize, V)]) -> bool {
    let mut before = 0.;
    let mut after = 0.;
    for &(i, expected) in targets {
        let neighbors = |q: usize| {
            let k = q / 2;
            [
                k,
                if q % 2 == 0 {
                    (k + n - 1) % n
                } else {
                    (k + 1) % n
                },
            ]
        };
        let [x, x1] = neighbors(i % (2 * n));
        let [y, y1] = neighbors(i / (2 * n));
        let channel = |u: usize, v: usize, j: usize| pixels[3 * (v * n + u) + j] as f32;
        let sample = std::array::from_fn(|j| {
            let value = 9. * channel(x, y, j)
                + 3. * channel(x1, y, j)
                + 3. * channel(x, y1, j)
                + channel(x1, y1, j);
            value / (127.5 * 16.) - 1.
        });
        let Some(decoded) = unit(sample) else {
            return false;
        };
        before += 1. - expected[2];
        after += 1. - dot(decoded, expected);
    }
    after < before * 0.95
}

fn bake(high: &Mesh, low: &Mesh, n: usize) -> Option<(String, Vec<[f32; 4]>)> {
    if !(4..=256).contains(&n)
        || high.surface.textures()[2].is_some()
        || low.surface.textures()[2].is_some()
    {
        return None;
    }
    let size = n * 2;
    let original = raster::raster(high, size)?;
    let reduced = raster::raster(low, size)?;
    let basis = tangents(low);
    for face in low.indices.as_chunks::<3>().0 {
        if face
            .iter()
            .any(|&i| basis[i as usize][3] != basis[face[0] as usize][3])
        {
            return None;
        }
    }
    let extent = (0..3)
        .map(|k| {
            let axis = high.positions.iter().map(|p| p[k]);
            axis.clone().fold(f32::MIN, f32::max) - axis.fold(f32::MAX, f32::min)
        })
        .fold(0., f32::max);
    let mut pixels = Vec::with_capacity(3 * n * n);
    let mut targets = Vec::with_capacity(size * size);
    let (mut covered, mut changed) = (0, 0);
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0.; 3];
            for offset in [0, 1, size, size + 1] {
                let i = 2 * (x + y * size) + offset;
                let Some(l) = reduced[i] else { continue };
                covered += 1;
                let Some(h) = original[i] else { continue };
                let a = h.sample(&high.positions);
                let b = l.sample(&low.positions);
                if (0..3).any(|k| (a[k] - b[k]).abs() > extent * 0.15) {
                    continue;
                }
                let Some(v) = project(h, l, high, low, &basis) else {
                    continue;
                };
                targets.push((i, v));
                for k in 0..3 {
                    sum[k] += v[k];
                }
            }
            let v = unit(sum).unwrap_or([0., 0., 1.]);
            if v[2] < 0.9999 {
                changed += 1;
            }
            pixels.extend(v.map(|c| ((c.clamp(-1., 1.) + 1.) * 127.5).round() as u8));
        }
    }
    if targets.len() < n * n / 2
        || targets.len() * 10 < covered * 9
        || changed * 200 < n * n
        || !improves(&pixels, n, &targets)
    {
        return None;
    }
    Some((png(n, &pixels)?, basis))
}

/// Commit only a useful, fully encoded map and its exact low-poly basis.
pub(super) fn transfer(high: &Mesh, low: &mut Mesh, resolution: usize) -> bool {
    let Some((image, basis)) = bake(high, low, resolution) else {
        return false;
    };
    low.surface.normal_png = Some(image);
    low.tangents = basis;
    true
}
