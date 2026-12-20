//! Render headless camera moves over static or animated geometry. Each frame sees the full
//! mesh, material and shadow data. No window, external renderer or frame cache.
mod framing;
mod passes;
pub use passes::RenderPasses;
mod playback;
mod presets;
mod realism;
mod storyboard;
#[cfg(test)]
mod tests;

pub use presets::preset;
pub use storyboard::{Easing, Shot, Storyboard};

use super::{
    access::Document, image::over, raster, Background, Camera, Image, Lights, Shadow, World, V,
};
use crate::{glb, operations, session::Session};
use playback::{Frame, Playback};
use std::path::Path;

pub struct Video {
    playback: Option<Playback>,
    studio: Option<realism::Studio>,
    world: World,
    lights: Lights,
    shadow: Shadow,
    frames: Vec<(Camera, Background)>,
    detail: Vec<bool>,
    size: [usize; 2],
}

impl Video {
    /// Resolve every named target and camera before opening the encoder.
    pub fn open(model: &Path, board: &Storyboard) -> Result<Self, String> {
        match model.extension().and_then(|s| s.to_str()) {
            Some("glb") => Self::prepare(World::open(model)?, board),
            Some("json") => {
                let session = operations::read_scene(model).map_err(|e| e.message)?;
                Self::from_session(&session, board)
            }
            _ => Err("video expects a scene or snapshot .json or a .glb".into()),
        }
    }

    /// Capture a live scene once without modifying its revision or selection.
    pub fn from_session(session: &Session, board: &Storyboard) -> Result<Self, String> {
        let bytes = glb::standard(&session.meshes())?;
        Self::prepare(World::from_doc(Document::from_bytes(bytes)?)?, board)
    }

    fn prepare(world: World, board: &Storyboard) -> Result<Self, String> {
        let count = board.validate()?;
        let mut frames = Vec::with_capacity(count);
        let mut detail = Vec::with_capacity(count);
        let aspect = board.size[0] as f32 / board.size[1] as f32;
        for (i, shot) in board.shots.iter().enumerate() {
            detail.resize(detail.len() + shot.frames, shot.focus.is_some());
            framing::append(&mut frames, &world, shot, aspect)
                .map_err(|e| format!("shot {}: {e}", i + 1))?;
        }
        let lights = Lights::new(V::FRONT, V::UP, V(1., 0., 0.));
        let shadow = Shadow::new(&world, lights.key, V::UP)?;
        Ok(Self {
            playback: None,
            studio: None,
            world,
            lights,
            shadow,
            frames,
            detail,
            size: board.size,
        })
    }

    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    fn image_at(&self, index: usize, size: [usize; 2]) -> Result<Image, String> {
        self.with_frame(index, |frame| frame.render(size))
    }

    /// Opaque sRGB pixels, row by row, for a streaming video encoder.
    pub fn pixels(&self, index: usize) -> Result<Vec<[u8; 4]>, String> {
        Ok(self.image_at(index, self.size)?.pixels)
    }

    /// Inspect a frame at its exact video dimensions before encoding.
    pub fn png(&self, index: usize) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        self.image_at(index, self.size)?
            .encode_png(&mut bytes, false)?;
        Ok(bytes)
    }
}

impl Frame<'_> {
    fn render(&self, size: [usize; 2]) -> Result<Image, String> {
        let (camera, background) = (self.camera, self.background);
        let [w, h] = size;
        // Limit the high-resolution depth and hit buffers to one 4K frame.
        let scale = if w * h <= 1920 * 1080 { 2 } else { 1 };
        if let Some(set) = self.studio {
            let mut image = set.draw(self, [w * scale, h * scale], true);
            if scale == 2 {
                image = image.resolve_four_samples();
            }
            set.backdrop(&mut image, camera, background);
            return Ok(image);
        }
        let studio = background == Background::Studio;
        let mut image = raster::render(
            self.world,
            self.lights,
            self.shadow,
            camera,
            w * scale,
            h * scale,
            if studio {
                Background::Transparent
            } else {
                background
            },
        );
        if scale == 2 {
            image = image.resolve_four_samples();
        }
        if studio {
            backdrop(&mut image);
        }
        Ok(image)
    }
}

// An off-centre pool of light stays fixed in screen space as the camera moves.
fn backdrop(image: &mut Image) {
    for (row, pixels) in image.pixels.chunks_exact_mut(image.w).enumerate() {
        let y = (row as f32 / image.h as f32 - 0.35) * 1.2;
        for (col, pixel) in pixels.iter_mut().enumerate() {
            if pixel[3] == 255 {
                continue;
            }
            let x = (col as f32 / image.w as f32 - 0.42) * 1.6;
            let t = (1. - x * x - y * y).max(0.).powi(2);
            let color = [
                (11. + 55. * t) as u8,
                (15. + 67. * t) as u8,
                (25. + 74. * t) as u8,
                255,
            ];
            *pixel = if pixel[3] == 0 {
                color
            } else {
                over(color, *pixel, pixel[3] as f32 / 255.)
            };
        }
    }
}
