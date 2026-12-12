//! Persistent GPU resources for the Studio timeline. The desktop UI and the
//! renderer share one device, so orbiting doesn't read pixels back to the CPU.
mod motion;
#[cfg(test)]
mod tests;
use super::{
    dimensions, scene::Target, Camera, Device, Environment, Queue, Scene, TextureFormat,
    TextureUsages, World, V,
};
use crate::{glb, inspect::access::Document, model, session::Session};
pub use motion::{LivePart, LiveProjection};
use std::{path::Path, sync::Mutex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan: [f32; 2],
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: 1.01,
            pitch: 0.27,
            zoom: 1.,
            pan: [0.; 2],
        }
    }
}

pub struct LiveMesh {
    scene: Scene,
    points: Vec<V>,
    nodes: Vec<LivePart>,
    cache: Mutex<motion::Cache>,
    center: V,
    pub parts: usize,
    pub triangles: usize,
}

pub struct LiveTarget {
    target: Target,
    view: wgpu::TextureView,
    pub sampled: wgpu::TextureView,
    pub size: [u32; 2],
}

impl LiveMesh {
    pub fn open(device: Device, queue: Queue, path: &Path) -> Result<Self, String> {
        Self::upload(device, queue, World::open(path)?)
    }

    pub fn from_scene(device: Device, queue: Queue, source: model::Scene) -> Result<Self, String> {
        let mut session = Session::default();
        session.load(source)?;
        let doc = Document::from_bytes(glb::standard(&session.meshes())?)?;
        Self::upload(device, queue, World::from_doc(doc)?)
    }

    fn upload(device: Device, queue: Queue, world: World) -> Result<Self, String> {
        let sky = Environment::new(V::FRONT, V::UP, 0., None);
        let scene = Scene::new(device, queue, TextureFormat::Rgba8UnormSrgb, &world, &sky)?;
        Ok(Self {
            scene,
            center: world.center,
            nodes: LivePart::all(&world),
            cache: Mutex::default(),
            points: world.verts.iter().map(|v| v.p).collect(),
            parts: world.meshes.len(),
            triangles: world.tris.len(),
        })
    }

    pub fn target(&self, size: [u32; 2]) -> Result<LiveTarget, String> {
        let [w, h] = size;
        dimensions(&self.scene.device, w as usize, h as usize)?;
        // Feta writes in linear light. egui expects sRGB bytes in an unorm texture.
        let tex = self.scene.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Feta live viewport"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            dimension: wgpu::TextureDimension::D2,
            mip_level_count: 1,
            sample_count: 1,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[TextureFormat::Rgba8Unorm],
        });
        Ok(LiveTarget {
            target: self.scene.target(w, h),
            size,
            view: tex.create_view(&Default::default()),
            sampled: tex.create_view(&wgpu::TextureViewDescriptor {
                format: Some(TextureFormat::Rgba8Unorm),
                ..Default::default()
            }),
        })
    }

    /// Use a union of the two projected bounds for a registered comparison.
    /// Both views use identical coordinates even when an edit moved a part.
    pub fn draw(&self, out: &LiveTarget, orbit: Orbit, other: Option<&Self>) -> Result<(), String> {
        self.render(out, orbit, other, Vec::new()).map(|_| ())
    }

    fn camera(
        &self,
        out: &LiveTarget,
        orbit: Orbit,
        other: Option<&Self>,
    ) -> Result<Camera, String> {
        let aspect = out.size[0] as f32 / out.size[1] as f32;
        let (sp, cp) = orbit.pitch.sin_cos();
        let (sy, cy) = orbit.yaw.sin_cos();
        let mut c = Camera::new(V(cp * sy, sp, cp * cy), V::UP, self.center, 1.)?;
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        let mut extend = |points: &[V]| {
            for &p in points {
                for (k, v) in [p.dot(c.right), p.dot(c.up)].into_iter().enumerate() {
                    lo[k] = lo[k].min(v);
                    hi[k] = hi[k].max(v);
                }
            }
        };
        extend(&self.points);
        if let Some(b) = other {
            extend(&b.points);
        }
        let width = (hi[0] - lo[0]).max((hi[1] - lo[1]) * aspect).max(1e-5);
        c.width = width * 1.13 / orbit.zoom.clamp(0.25, 16.);
        c.focus = c.focus
            + c.right * ((lo[0] + hi[0]) * 0.5 - c.focus.dot(c.right) - orbit.pan[0] * c.width)
            + c.up * ((lo[1] + hi[1]) * 0.5 - c.focus.dot(c.up) + orbit.pan[1] * c.width);
        Ok(c)
    }
}
