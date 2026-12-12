use super::{
    buffers::{depth, Mesh},
    pipeline::{Pipelines, DEPTH},
    scene::row,
    texture, Camera, Device, Environment, Queue, TextureFormat, TextureUsages, World,
};
use wgpu::{BindGroupEntry, BindingResource, StoreOp};

pub(super) struct Lighting {
    pub camera: wgpu::Buffer,
    pub frame: wgpu::BindGroup,
    shadow: wgpu::TextureView,
    key_view: wgpu::BindGroup,
}

impl Lighting {
    pub fn cast(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        mesh: &Mesh,
        pipelines: &Pipelines,
        poses: &[[f32; 4]],
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            depth_stencil_attachment: Some(depth(&self.shadow, StoreOp::Store)),
            ..Default::default()
        });
        pass.set_pipeline(&pipelines.shadow);
        pass.set_bind_group(0, &self.key_view, &[]);
        mesh.bind(&mut pass);
        for b in mesh.visible(poses).filter(|b| !b.blend) {
            pass.draw_indexed(b.indices.clone(), 0, b.instances());
        }
    }
}

pub(super) fn setup(
    device: &Device,
    queue: &Queue,
    world: &World,
    sky: &Environment,
    pipelines: &Pipelines,
) -> Result<Lighting, String> {
    let camera = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 20 * 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    // Fixed studio lights. Orbiting updates the camera only and reuses the shadow map.
    let reference = if sky.key.dot(sky.up) > 0.99 {
        sky.front
    } else {
        sky.up
    };
    let light = Camera::fit(world, sky.key, reference, 1.)?;
    let floor = world
        .verts
        .iter()
        .map(|v| v.p.dot(sky.up))
        .fold(f32::INFINITY, f32::min);
    let (panorama, filter, width) = panorama(device, queue, sky);
    let mut lighting = vec![
        row(world.center, 0.46 / world.size),
        row(light.focus, 2. / light.width),
        row(light.right, 0.),
        row(light.up, 0.),
        row(sky.side, width as f32),
        row(sky.up, floor),
        row(sky.front, 0.),
    ];
    lighting.extend(sky.sh.iter().map(|&d| row(d, 0.)));
    queue.write_buffer(&camera, 64, bytemuck::cast_slice(&lighting));
    let shadow = texture(
        device,
        DEPTH,
        2048,
        2048,
        1,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
    )
    .create_view(&Default::default());
    let entry = BindGroupEntry {
        binding: 0,
        resource: camera.as_entire_binding(),
    };
    let key_view = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipelines.shadow.get_bind_group_layout(0),
        entries: std::slice::from_ref(&entry),
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        compare: Some(wgpu::CompareFunction::LessEqual),
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let frame = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipelines.opaque.get_bind_group_layout(0),
        entries: &[
            entry,
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::TextureView(&shadow),
            },
            BindGroupEntry {
                binding: 2,
                resource: BindingResource::Sampler(&sampler),
            },
            BindGroupEntry {
                binding: 3,
                resource: BindingResource::TextureView(&panorama),
            },
            BindGroupEntry {
                binding: 4,
                resource: BindingResource::Sampler(&filter),
            },
        ],
    });
    Ok(Lighting {
        camera,
        frame,
        shadow,
        key_view,
    })
}

// Upload the same filtered radiance pyramid as the CPU renderer. On larger
// panoramas, cap the preview at 4096 pixels and skip the most detailed levels.
fn panorama(
    device: &Device,
    queue: &Queue,
    sky: &Environment,
) -> (wgpu::TextureView, wgpu::Sampler, u32) {
    let start = sky.maps.iter().position(|m| m.w.max(m.h) <= 4096).unwrap();
    let base = &sky.maps[start];
    let width = base.w as u32;
    let height = base.h as u32;
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let levels = (sky.maps.len() - start).min(size.max_mips(wgpu::TextureDimension::D2) as usize);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: levels as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TextureFormat::Rgba16Float,
        usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    for i in 0..levels {
        let w = (base.w >> i).max(1);
        let h = (base.h >> i).max(1);
        let map = &sky.maps[start + i];
        let mut data = Vec::with_capacity(w * h * 4);
        for j in 0..w * h {
            let rgb = if w == map.w && h == map.h {
                map.rgb[j]
            } else {
                // CPU levels round odd dimensions up. GPU texture levels round down.
                map.sample(
                    ((j % w) as f32 + 0.5) / w as f32,
                    ((j / w) as f32 + 0.5) / h as f32,
                )
            };
            data.extend(row(rgb, 1.).map(|v| half::f16::from_f32(v).to_bits()));
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                mip_level: i as u32,
                ..tex.as_image_copy()
            },
            bytemuck::cast_slice(&data),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w as u32 * 8),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: w as u32,
                height: h as u32,
                depth_or_array_layers: 1,
            },
        );
    }
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: wgpu::AddressMode::Repeat,
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    (tex.create_view(&Default::default()), sampler, width)
}
