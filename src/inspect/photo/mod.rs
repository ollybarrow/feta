//! Single-frame studio output from the same GLB used by the inspection renderer.
mod environment;
pub(super) use environment::Environment;
mod film;
mod hdr;
mod sample;
mod trace;

use super::{
    access::Document, axes, camera_width, vector, Background, Camera, Image, Value, World, V,
};
use std::path::{Path, PathBuf};

/// UHD 4K frame dimensions in pixels, in width, height order.
pub const UHD_4K: [usize; 2] = [3840, 2160];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Cpu,
    Gpu,
    Interactive,
}

pub struct Settings {
    pub size: [usize; 2],
    pub samples: usize,
    pub bounces: u32,
    pub exposure: f32,
    pub rotation: f32,
    pub hdri: Option<PathBuf>,
    pub view: String,
    pub fov: Option<f32>,
    pub camera: Value,
    pub backend: Backend,
    pub background: Background,
    /// Keep the CPU ground shadow as translucent black on a transparent backdrop.
    pub keep_shadow: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            size: [1280, 720],
            samples: 4,
            bounces: 1,
            exposure: 0.,
            rotation: 0.,
            hdri: None,
            view: "hero".into(),
            fov: None,
            camera: Value::Null,
            backend: Backend::Cpu,
            background: Background::Studio,
            keep_shadow: false,
        }
    }
}
impl Settings {
    fn frame(&self, world: &World) -> Result<Option<Vec<u8>>, String> {
        let [w, h] = self.size;
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) || w * h > 16_777_216 {
            return Err("expected 1 to 8192 pixels per side, up to 16 megapixels".into());
        }
        if !(1..=1024).contains(&self.samples) || self.bounces > 6 {
            return Err("expected 1..1024 samples and 0..6 bounces".into());
        }
        if !(-20.0..=20.).contains(&self.exposure) || !self.rotation.is_finite() {
            return Err("expected finite rotation and exposure between -20 and +20 EV".into());
        }
        if self.fov.is_some_and(|f| !(1.0..=120.).contains(&f)) {
            return Err("horizontal field of view must be 1..120 degrees".into());
        }
        if self.keep_shadow && (!self.background.is_transparent() || self.backend != Backend::Cpu) {
            return Err("keeping a ground shadow requires a transparent CPU studio render".into());
        }
        if self.backend == Backend::Interactive && self.background != Background::Studio {
            return Err(
                "custom backgrounds require a PNG output, not an interactive window".into(),
            );
        }
        let (front, up) = axes(&self.camera)?;
        let camera = self.camera(world, front, up)?;
        let map = self.hdri.as_deref().map(hdr::Map::open).transpose()?;
        let sky = Environment::new(front, up, self.rotation, map);
        let im = match self.backend {
            Backend::Cpu => {
                let scene = trace::Tracer::new(world, sky, up);
                film::render(camera, &scene, self, world.size, world.center)
            }
            #[cfg(feature = "gpu")]
            Backend::Gpu | Backend::Interactive => {
                if self.fov.is_some() {
                    return Err("Perspective cameras require CPU studio rendering".into());
                }
                if self.backend == Backend::Interactive {
                    super::gpu::interactive(world, camera, w, h, self.exposure, &sky)?;
                    return Ok(None);
                }
                super::gpu::render(world, camera, w, h, self.exposure, &sky, self.background)?
            }
            #[cfg(not(feature = "gpu"))]
            _ => {
                return Err(
                    "GPU previews need cargo build --release --locked --features gpu".into(),
                )
            }
        };
        let mut bytes = Vec::new();
        im.encode_png(&mut bytes, self.background.is_transparent())?;
        Ok(Some(bytes))
    }
    fn camera(&self, world: &World, front: V, up: V) -> Result<Camera, String> {
        let side = up.cross(front).unit();
        let (dir, vertical) = match self.view.as_str() {
            "hero" | "iso" => ((front * 0.7 + side * 0.92 + up * 0.42).unit(), up),
            "front" => (front, up),
            "side" => (side, up),
            "top" => (up, -front),
            _ => return Err("expected hero, side, front or top view".into()),
        };
        let dir = self
            .camera
            .get("toward_camera")
            .map(vector)
            .transpose()?
            .unwrap_or(dir);
        let [w, h] = self.size;
        let aspect = w as f32 / h as f32;
        let mut c = Camera::fit(world, dir, vertical, aspect)?;
        if let Some(target) = self.camera.get("target") {
            c.focus = vector(target)?;
        }
        if let Some(width) = self.camera.get("width") {
            c.width = camera_width(width)?;
        } else if let Some(fov) = self.fov {
            let tan = (fov.to_radians() * 0.5).tan();
            for v in &world.verts {
                let p = v.p - c.focus;
                let radius = p.dot(c.right).abs().max(p.dot(c.up).abs() * aspect);
                c.width = c.width.max(2. * (1.11 * radius + p.dot(c.toward) * tan));
            }
        }
        Ok(c)
    }
    pub fn render(&self, model: &Path) -> Result<Option<Vec<u8>>, String> {
        self.frame(&World::open(model)?)
    }
    pub(crate) fn preview(&self, glb: Vec<u8>) -> Result<Vec<u8>, String> {
        self.frame(&World::from_doc(Document::from_bytes(glb)?)?)?
            .ok_or("expected image output".into())
    }
}
