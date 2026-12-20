use super::{raster, selection, Frame, RenderPasses};
use crate::inspect::shade;
use png::{BitDepth, ColorType};
use serde_json::json;
use std::collections::BTreeMap;

// Odd multiplication permutes 24-bit IDs. Black is reserved for no hit.
pub(super) fn color(id: usize) -> [u8; 3] {
    let [_, r, g, b] = (id as u32).wrapping_mul(0x9e3779).to_be_bytes();
    [r, g, b]
}

fn encode(
    [w, h]: [usize; 2],
    format: ColorType,
    depth: BitDepth,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    // No sRGB or gamma metadata on numeric data.
    let mut enc = png::Encoder::new(&mut output, w as u32, h as u32);
    enc.set_color(format);
    enc.set_depth(depth);
    enc.set_compression(png::Compression::Fast);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(data).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(output)
}

pub(super) fn maps(
    frame: &Frame<'_>,
    size: [usize; 2],
    kind: Option<&str>,
    mask: &[String],
    range: f32,
) -> Result<RenderPasses, String> {
    let world = frame.world;
    let camera = frame.camera;
    if world.meshes.len() > 0xff_ffff {
        return Err("too many parts for 24-bit part IDs".into());
    }
    let selected = selection(world, mask)?;
    let mut owner = vec![0u32; world.tris.len()];
    for (i, mesh) in world.meshes.iter().enumerate() {
        owner[mesh.triangles.clone()].fill(i as u32);
    }
    let (_, depths, hits) = raster::project(world, camera, size, None);
    let count = hits.len();
    let wants = |name| kind.is_none() || kind == Some(name);
    let mut ids = wants("parts").then(|| vec![[0; 3]; count]);
    let mut normals = wants("normal").then(|| vec![[0; 3]; count]);
    let mut depths_png = wants("depth").then(|| vec![[0; 2]; count]);
    let mut matte = wants("mask").then(|| vec![0; count]);
    let mut pixels = vec![0usize; world.meshes.len()];
    let (mut clipped, mut covered) = (0usize, 0usize);
    for (i, hit) in hits.into_iter().enumerate() {
        if hit.tri == u32::MAX {
            continue;
        }
        let tri = hit.tri as usize;
        let part = owner[tri] as usize;
        pixels[part] += 1;
        if let Some(map) = &mut ids {
            map[i] = color(part + 1);
        }
        if selected[part] {
            covered += 1;
            if let Some(map) = &mut matte {
                map[i] = 255;
            }
        }
        let offset = depths[i] / range;
        clipped += usize::from(offset.abs() > 1.);
        if let Some(map) = &mut depths_png {
            let code = (32768. + offset.clamp(-1., 1.) * 32767.).round() as u16;
            map[i] = code.to_be_bytes();
        }
        if let Some(map) = &mut normals {
            let t = &world.tris[tri];
            let n = shade::point(world, t, hit.weights, camera.toward).n;
            map[i] = [camera.right, camera.up, camera.toward]
                .map(|axis| ((n.dot(axis).clamp(-1., 1.) + 1.) * 127.5).round() as u8);
        }
    }
    drop(depths);
    let mut images = BTreeMap::new();
    if let Some(raw) = ids {
        images.insert(
            "parts",
            encode(size, ColorType::Rgb, BitDepth::Eight, raw.as_flattened())?,
        );
    }
    if let Some(raw) = normals {
        images.insert(
            "normal",
            encode(size, ColorType::Rgb, BitDepth::Eight, raw.as_flattened())?,
        );
    }
    if let Some(raw) = depths_png {
        images.insert(
            "depth",
            encode(
                size,
                ColorType::Grayscale,
                BitDepth::Sixteen,
                raw.as_flattened(),
            )?,
        );
    }
    if let Some(raw) = matte {
        images.insert(
            "mask",
            encode(size, ColorType::Grayscale, BitDepth::Eight, &raw)?,
        );
    }
    let parts = world.meshes.iter().enumerate().map(|(i,m)| {
        let [r,g,b]=color(i+1);
        json!({"id":i+1,"color":format!("#{r:02X}{g:02X}{b:02X}"),"name":m.name,"pixels":pixels[i]})
    }).collect::<Vec<_>>();
    let mut view = camera.json();
    view["right_gltf"] = json!(camera.right.array());
    view["up_gltf"] = json!(camera.up.array());
    let metadata = json!({"frame":frame.index,"size":size,"camera":view,
        "depthRange":range,"clippedPixels":clipped,"parts":parts,"mask":mask,
        "foregroundPixels":pixels.iter().sum::<usize>(),"maskPixels":covered});
    Ok(RenderPasses { images, metadata })
}
