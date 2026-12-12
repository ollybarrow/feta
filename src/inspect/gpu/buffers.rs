use super::{material::Alpha, pipeline::STRIDE, Device, World, V};
use std::ops::Range;
use wgpu::{util::DeviceExt, Buffer, BufferUsages};

pub(super) struct Batch {
    pub material: usize,
    pub indices: Range<u32>,
    pub center: V,
    pub blend: bool,
}

pub(super) struct Mesh {
    vertex: Buffer,
    index: Buffer,
    pub batches: Vec<Batch>,
}

impl Mesh {
    pub fn upload(device: &Device, world: &World) -> Result<Self, String> {
        let limit = device.limits().max_buffer_size;
        if world.verts.len() as u64 * STRIDE > limit || world.tris.len() as u64 * 12 > limit {
            return Err("model exceeds GPU buffer limit".into());
        }
        let mut data = Vec::<f32>::with_capacity(world.verts.len() * STRIDE as usize / 4);
        for v in &world.verts {
            data.extend(v.p.array());
            data.extend(v.n.array());
            data.extend(v.uv.into_iter().flatten());
            data.extend(v.color);
            data.extend(v.tangent);
        }
        let buffer = |bytes: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytes,
                usage,
            })
        };
        let vertex = buffer(bytemuck::cast_slice(&data), BufferUsages::VERTEX);
        drop(data);
        let mut indices = Vec::<u32>::with_capacity(world.tris.len() * 3);
        let mut batches = Vec::new();
        for mesh in &world.meshes {
            // Keep panes of different nodes separate so orbit can re-sort them by depth.
            for chunk in world.tris[mesh.triangles.clone()].chunk_by(|a, b| a.mat == b.mat) {
                let material = chunk[0].mat;
                let blend = world.surface.materials[material].alpha == Alpha::Blend;
                let start = indices.len() as u32;
                let mut center = V::ZERO;
                for tri in chunk {
                    indices.extend(tri.ids);
                    if blend {
                        for index in tri.ids {
                            center = center + world.verts[index as usize].p;
                        }
                    }
                }
                let end = indices.len() as u32;
                batches.push(Batch {
                    material,
                    indices: start..end,
                    center: center * (1. / (end - start) as f32),
                    blend,
                });
            }
        }
        let index = buffer(bytemuck::cast_slice(&indices), BufferUsages::INDEX);
        Ok(Self {
            vertex,
            index,
            batches,
        })
    }

    pub fn bind(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertex.slice(..));
        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint32);
    }
}

pub(super) fn depth(
    view: &wgpu::TextureView,
    store: wgpu::StoreOp,
) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(1.),
            store,
        }),
        stencil_ops: None,
    }
}
