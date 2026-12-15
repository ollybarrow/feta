use super::{access::Document, Background, Camera, Lights, Shadow, Studio, World, V};
use crate::{glb, model::Mesh};

/// Inspect the exact texture bindings and attributes via the same path as a
/// GLB on disk. No temporary files or mesh compression for interactive edits.
pub(crate) fn textured(
    meshes: &[&Mesh],
    view: &str,
    size: usize,
    background: Background,
) -> Result<Vec<u8>, String> {
    let (dir, up) = match view {
        "front" => (V::FRONT, V::UP),
        "side" => (V(1., 0., 0.), V::UP),
        "top" => (V::UP, -V::FRONT),
        "iso" => (V(1., 1., 1.), V::UP),
        _ => {
            return Err(format!(
                "unknown view {view:?} (choose iso, front, side, or top)"
            ))
        }
    };
    let world = World::from_doc(Document::from_bytes(glb::standard(meshes)?)?)?;
    let camera = Camera::fit(&world, dir, up, 1.)?;
    let lights = Lights::new(V::FRONT, V::UP, V(1., 0., 0.));
    let shadow = Shadow::new(&world, lights.key, V::UP)?;
    let mut png = Vec::new();
    Studio {
        world,
        lights,
        shadow,
        background,
    }
    .draw(camera, size, size)
    .encode_png(&mut png, background.is_transparent())?;
    Ok(png)
}

/// Resolve the quick rasterizer's 2x image. Depth, rather than an RGB key,
/// distinguishes uncovered samples from geometry matching the original matte.
pub(crate) fn antialiased_preview(
    extent: usize,
    rgb: &[u8],
    depths: &[f64],
    background: Background,
) -> Result<Vec<u8>, String> {
    let mut image = super::Image::new(extent, extent, background.rgba([231, 237, 239, 255]));
    for ((out, color), &z) in image.pixels.iter_mut().zip(rgb.chunks_exact(3)).zip(depths) {
        if z.is_finite() {
            *out = [color[0], color[1], color[2], 255];
        }
    }
    let mut png = Vec::new();
    image
        .resolve_four_samples()
        .encode_png(&mut png, background.is_transparent())?;
    Ok(png)
}
