use super::{access::Document, Camera, Lights, Shadow, Studio, World, V};
use crate::{glb, model::Mesh};

/// Inspect the exact texture bindings and attributes via the same path as a
/// GLB on disk. No temporary files or mesh compression for interactive edits.
pub(crate) fn textured(meshes: &[&Mesh], view: &str, size: usize) -> Result<Vec<u8>, String> {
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
    }
    .draw(camera, size, size)
    .encode(&mut png)?;
    Ok(png)
}
