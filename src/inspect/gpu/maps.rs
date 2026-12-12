use super::{
    dimensions,
    material::{Alpha, Surface},
    texture, Device, Queue, TextureFormat, TextureUsages,
};
use std::collections::HashMap;
use wgpu::{util::DeviceExt, BindGroupEntry, BindingResource};

fn wrap(gl: u64) -> wgpu::AddressMode {
    match gl {
        33071 => wgpu::AddressMode::ClampToEdge,
        33648 => wgpu::AddressMode::MirrorRepeat,
        _ => wgpu::AddressMode::Repeat,
    }
}

fn upload(
    surface: &Surface,
    device: &Device,
    queue: &Queue,
    source: Option<usize>,
    srgb: bool,
) -> Result<wgpu::TextureView, String> {
    let (pixels, w, h): (&[[u8; 4]], _, _) = match source {
        Some(i) => {
            let image = &surface.images[i];
            (&image.pixels, image.w, image.h)
        }
        None => (&[[255; 4]], 1, 1),
    };
    dimensions(device, w, h)?;
    let format = if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let tex = texture(
        device,
        format,
        w as u32,
        h as u32,
        1,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    );
    queue.write_texture(
        tex.as_image_copy(),
        bytemuck::cast_slice(pixels),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w as u32 * 4),
            rows_per_image: None,
        },
        tex.size(),
    );
    Ok(tex.create_view(&Default::default()))
}

pub(super) fn bind(
    surface: &Surface,
    device: &Device,
    queue: &Queue,
    layout: &wgpu::BindGroupLayout,
) -> Result<Vec<wgpu::BindGroup>, String> {
    let mut images = HashMap::new();
    let mut samplers = HashMap::new();
    let mut groups = Vec::new();
    for m in &surface.materials {
        let maps = [m.base_map, m.mr_map, m.normal_map, m.emissive_map];
        let mut bindings = vec![];
        for (i, map) in maps.iter().enumerate() {
            let info = map.map(|t| &surface.textures[t.id]);
            let source = info.map(|t| t.source);
            let srgb = i == 0 || i == 3;
            let wrap_modes = info.map_or([10497; 2], |t| t.wrap);
            if let std::collections::hash_map::Entry::Vacant(entry) = images.entry((source, srgb)) {
                entry.insert(upload(surface, device, queue, source, srgb)?);
            }
            samplers.entry(wrap_modes).or_insert_with(|| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    address_mode_u: wrap(wrap_modes[0]),
                    address_mode_v: wrap(wrap_modes[1]),
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    ..Default::default()
                })
            });
            bindings.push(((source, srgb), wrap_modes));
        }
        let [r, g, b] = m.emissive;
        let flags = |v| if v { 1. } else { 0. };
        let alpha = match m.alpha {
            Alpha::Opaque => 0.,
            Alpha::Mask => 1.,
            Alpha::Blend => 2.,
        };
        let values = [
            m.color,
            [m.rough, m.metal, m.coat, m.coat_rough],
            [r, g, b, flags(m.unlit)],
            [alpha, m.cutoff, flags(m.double), m.normal_strength],
            maps.map(|map| map.map_or(-1., |v| v.uv as f32)),
        ];
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&values),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut entries = vec![BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        }];
        for (i, (image, sampler)) in bindings.iter().enumerate() {
            let binding = 1 + i as u32 * 2;
            entries.push(BindGroupEntry {
                binding,
                resource: BindingResource::TextureView(&images[image]),
            });
            entries.push(BindGroupEntry {
                binding: binding + 1,
                resource: BindingResource::Sampler(&samplers[sampler]),
            });
        }
        groups.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &entries,
        }));
    }
    Ok(groups)
}
