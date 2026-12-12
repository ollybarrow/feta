use super::{Camera, LiveMesh, LiveTarget, Orbit, World, V};
use crate::inspect::gpu::buffers::IDENTITY;

/// One mesh in the rendered GLB, in traversal order. Dimensions are full
/// world-space bounds. Names need not be unique in imported scenes.
#[derive(Clone, Debug)]
pub struct LivePart {
    pub name: String,
    pub center: [f32; 3],
    pub extent: [f32; 3],
}

impl LivePart {
    pub(super) fn all(world: &World) -> Vec<Self> {
        world
            .meshes
            .iter()
            .map(|mesh| {
                let mut points = world.tris[mesh.triangles.clone()]
                    .iter()
                    .flat_map(|tri| tri.ids)
                    .map(|id| world.verts[id as usize].p);
                let p = points.next().unwrap_or(world.center);
                let (lo, hi) = points.fold((p, p), |(a, b), q| (a.min(q), b.max(q)));
                Self {
                    name: mesh.name.clone(),
                    center: ((lo + hi) * 0.5).array(),
                    extent: (hi - lo).array(),
                }
            })
            .collect()
    }

    fn affine(&self, [x, y, z, scale]: [f32; 4]) -> Result<[f32; 4], String> {
        let offset = V(x, y, z) + V::from(self.center) * (1. - scale);
        if scale < 0. || !scale.is_finite() || !offset.finite() {
            return Err("expected a finite part translation and nonnegative scale".into());
        }
        Ok([offset.0, offset.1, offset.2, scale])
    }
}

/// The same orthographic camera as the rendered frame, including pan and zoom.
#[derive(Clone, Copy)]
pub struct LiveProjection {
    camera: Camera,
    size: [u32; 2],
}

impl LiveProjection {
    /// Return normalized viewport coordinates, origin top-left, positive y down.
    pub fn project(&self, point: [f32; 3]) -> [f32; 2] {
        let [w, h] = self.size;
        let p = self.camera.project(V::from(point), w as usize, h as usize);
        [p.0 / w as f32, p.1 / h as f32]
    }
}

#[derive(Default)]
pub(super) struct Cache {
    view: Option<(Orbit, LiveProjection)>,
    poses: Vec<[f32; 4]>,
}

impl LiveMesh {
    pub fn nodes(&self) -> &[LivePart] {
        &self.nodes
    }

    /// Each entry in node order specifies [dx, dy, dz, scale]. Scale around
    /// the part center, then translate in world units. Zero hides the part.
    pub fn draw_animated(
        &self,
        out: &LiveTarget,
        orbit: Orbit,
        poses: &[[f32; 4]],
    ) -> Result<LiveProjection, String> {
        if poses.len() != self.nodes.len() {
            return Err(format!(
                "expected one pose for each of {} parts",
                self.nodes.len()
            ));
        }
        let transforms = self
            .nodes
            .iter()
            .zip(poses)
            .map(|(node, &pose)| node.affine(pose))
            .collect::<Result<Vec<_>, _>>()?;
        self.render(out, orbit, None, transforms)
    }

    pub(super) fn render(
        &self,
        out: &LiveTarget,
        orbit: Orbit,
        other: Option<&Self>,
        transforms: Vec<[f32; 4]>,
    ) -> Result<LiveProjection, String> {
        let mut cache = self.cache.lock().map_err(|_| "live renderer unavailable")?;
        // Keep the framing stable as parts arrive, and avoid rescanning every
        // vertex while the camera and target stay fixed.
        let view = match cache.view {
            Some((o, v)) if other.is_none() && o == orbit && v.size == out.size => v,
            _ => {
                let view = LiveProjection {
                    camera: self.camera(out, orbit, other)?,
                    size: out.size,
                };
                if other.is_none() {
                    cache.view = Some((orbit, view));
                }
                view
            }
        };
        let mut commands = self
            .scene
            .device
            .create_command_encoder(&Default::default());
        if cache.poses != transforms {
            // An ordinary draw after playback must restore both geometry and
            // shadows. Thereafter static orbiting can reuse the shadow map.
            if transforms.is_empty() {
                cache.poses.fill(IDENTITY);
                self.scene.update(&mut commands, &cache.poses);
            } else {
                self.scene.update(&mut commands, &transforms);
            }
            cache.poses = transforms;
        }
        self.scene.draw_posed(
            &mut commands,
            &out.target,
            &out.view,
            view.camera,
            0.,
            &cache.poses,
        );
        self.scene.queue.submit([commands.finish()]);
        Ok(view)
    }
}
