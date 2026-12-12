//! Square orthographic CPU previews for scenes, with per-pixel depth.
mod camera;
mod raster;
#[cfg(test)]
mod tests;

use crate::model::Mesh;
use camera::{Bounds, Camera};
use raster::{palette, Image};
use std::collections::hash_map::Entry;
use std::collections::HashMap;

pub fn png(meshes: &[&Mesh], view: &str, size: usize) -> Result<Vec<u8>, String> {
    if !(64..=768).contains(&size) {
        return Err("preview size must be between 64 and 768 pixels".into());
    }
    if meshes.is_empty() {
        return Err("preview requires at least one mesh".into());
    }
    if meshes.iter().any(|m| {
        m.color[3] != 1.
            || m.surface.alpha_mode.is_some()
            || m.surface.preset.is_some()
            || m.surface.detail.is_some()
            || m.surface.factors() != [0., 1., 0., 0.]
            || !m.colors.is_empty()
            || m.surface.textures().iter().any(Option::is_some)
    }) {
        return crate::inspect::textured(meshes, view, size);
    }
    let camera = Camera::new(view)?;
    let mut bounds = Bounds::new();
    let mut parts = Vec::with_capacity(meshes.len());
    let mut materials = HashMap::new();
    for mesh in meshes {
        let context = |error| format!("mesh {:?}: {error}", mesh.name);
        parts.push(camera.project(mesh, &mut bounds).map_err(context)?);
        if let Entry::Vacant(entry) = materials.entry(mesh.color.map(f32::to_bits)) {
            entry.insert(palette(mesh.color).map_err(context)?);
        }
    }
    bounds.fit(&mut parts, size)?;
    let mut image = Image::new(size);
    for (mesh, vertices) in meshes.iter().zip(parts) {
        let shades = &materials[&mesh.color.map(f32::to_bits)];
        for triangle in mesh.indices.as_chunks::<3>().0 {
            image.draw(triangle.map(|i| vertices[i as usize]), shades);
        }
    }
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, size as u32, size as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(&image.pixels)
            .map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    Ok(output)
}
