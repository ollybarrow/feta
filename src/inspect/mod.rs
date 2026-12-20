//! Headless orthographic inspection of the actual geometry and materials in a self-contained GLB.
pub(crate) mod access;
mod background;
mod bounds;
mod bvh;
mod camera;
mod colliders;
#[cfg(feature = "gpu")]
mod gpu;
#[cfg(feature = "live")]
pub use gpu::live::{LiveMesh, LivePart, LiveProjection, LiveTarget, Orbit};
pub mod photo;
pub mod video;
pub(crate) use colliders::colliders;
mod geometry;
pub(crate) mod image;
pub mod import;
mod material;
mod math;
mod preview;
pub(crate) use preview::{antialiased_preview, textured};
mod raster;
pub mod recover;
mod registration;
mod sampling;
mod shade;
mod support;

pub use background::Background;
pub use bounds::{part_bounds, PartBounds};
pub use camera::validate_camera;
use camera::{axes, camera_width, Camera};
use geometry::World;
use image::{sheet, Image};
use math::{numbers, vector, V};
use raster::Shadow;
use serde_json::{json, Value};
use shade::Lights;
use std::{fs, path::Path};
pub use support::support_views;

fn read(path: &Path) -> Result<Value, String> {
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", path.display()))
}

struct Studio {
    world: World,
    lights: Lights,
    shadow: Shadow,
    background: Background,
}
impl Studio {
    fn draw(&self, cam: Camera, w: usize, h: usize) -> Image {
        raster::render(
            &self.world,
            &self.lights,
            &self.shadow,
            cam,
            2 * w,
            2 * h,
            self.background,
        )
        .resolve_four_samples()
    }
    // Deliver the individual frame before flattening it for the labeled RGB sheet.
    fn save_frame(&self, image: &mut Image, path: &Path) -> Result<(), String> {
        let alpha = self.background.is_transparent();
        image.save_png(path, alpha)?;
        if alpha {
            image.flatten(raster::BACKGROUND);
        }
        Ok(())
    }
}

/// Write four neutral inspection views, their contact sheet and metadata. Optional frozen focal
/// and registration descriptors produce the same filenames and panel order as Studio's Blender backend.
pub fn render(
    model: &Path,
    dest: &Path,
    camera: Option<&Path>,
    focal: Option<&Path>,
    registration: Option<(&Path, &Path)>,
) -> Result<(), String> {
    render_with_background(model, dest, camera, focal, registration, Background::Studio)
}

/// Set the background of individual PNGs, keeping labeled sheets opaque.
pub fn render_with_background(
    model: &Path,
    dest: &Path,
    camera: Option<&Path>,
    focal: Option<&Path>,
    registration: Option<(&Path, &Path)>,
    background: Background,
) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let world = World::open(model)?;
    let config = camera.map(read).transpose()?.unwrap_or(Value::Null);
    let (front, up) = axes(&config)?;
    let side = up.cross(front).unit();
    let hero = (front * 0.7 + side * 0.92 + up * 0.42).unit();
    let lights = Lights::new(front, up, side);
    let shadow = Shadow::new(&world, lights.key, up)?;
    let studio = Studio {
        world,
        lights,
        shadow,
        background,
    };
    let world = &studio.world;
    let mut cameras = json!({});
    let mut images = Vec::new();
    let detail = &config["detail"];
    for (name, label, dir) in [
        ("hero", "Three-quarter", hero),
        ("side", "Side", side),
        ("front", "Front", front),
        ("detail", "Detail", hero),
    ] {
        let cam = if name == "detail" {
            let direction = match detail["view"].as_str().unwrap_or("hero") {
                "front" => front,
                "side" => side,
                "hero" => hero,
                _ => return Err("unknown detail view".into()),
            };
            let focus = if let Some(target) = detail.get("target") {
                vector(target)?
            } else {
                let (lo, hi) = world
                    .verts
                    .iter()
                    .map(|v| v.p.dot(front))
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), n| {
                        (lo.min(n), hi.max(n))
                    });
                world.center + front * ((hi - lo) * 0.32)
            };
            let width = detail
                .get("width")
                .map(camera_width)
                .transpose()?
                .unwrap_or(world.size * 0.42);
            Camera::new(direction, up, focus, width)?
        } else {
            Camera::fit(world, dir, up, 5. / 3.)?
        };
        let mut im = studio.draw(cam, 1280, 768);
        studio.save_frame(&mut im, &dest.join(format!("{name}.png")))?;
        cameras[name] = cam.json();
        images.push((im, label));
    }
    let panels: Vec<_> = images.iter().map(|(im, label)| (im, *label)).collect();
    sheet(&panels, 640, 384).save(&dest.join("board.png"))?;
    if let Some(f) = focal {
        cameras["focal_views"] = studio.focals(f, dest)?
    }
    if let Some((f, r)) = registration {
        cameras["registered"] = studio.registration(f, r, dest)?
    }
    let stats = json!({"mesh_objects":world.meshes.len(),"triangles":world.tris.len(),"materials":world.surface.materials.len()-1,"embedded_images":world.surface.images.len(),"cameras":cameras});
    fs::write(
        dest.join("inspection.json"),
        serde_json::to_string_pretty(&stats).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;

pub(crate) fn bounds_from_bytes(data: Vec<u8>) -> Result<Vec<PartBounds>, String> {
    bounds::measure(&World::from_doc(access::Document::from_bytes(data)?)?)
}
