//! One wgpu renderer shared by headless PNG output and the desktop orbit viewer.
mod buffers;
#[cfg(feature = "live")]
pub(super) mod live;
mod maps;
mod orbit;
mod pipeline;
mod scene;
mod sky;
use super::{
    camera::Camera, geometry::World, image::Image, material, math::V, photo::Environment,
    sampling::srgb, Background,
};
use scene::Scene;
use wgpu::{Device, Queue, TextureFormat, TextureUsages};

fn connect(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<(Device, Queue, wgpu::Adapter), String> {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface: surface,
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| format!("no compatible GPU adapter: {e}"))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
        .map_err(|e| format!("GPU initialization failed: {e}"))?;
    Ok((device, queue, adapter))
}

fn texture(
    device: &Device,
    format: TextureFormat,
    width: u32,
    height: u32,
    sample_count: u32,
    usage: TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn dimensions(device: &Device, w: usize, h: usize) -> Result<(), String> {
    let max = device.limits().max_texture_dimension_2d as usize;
    if w == 0 || h == 0 || w.max(h) > max || w * h > 32 * 1024 * 1024 {
        return Err(format!(
            "GPU texture exceeds limits of {max} per side and 32 megapixels"
        ));
    }
    Ok(())
}

pub(super) fn interactive(
    world: &World,
    camera: Camera,
    w: usize,
    h: usize,
    exposure: f32,
    sky: &Environment,
) -> Result<(), String> {
    orbit::run(world, camera, w, h, exposure, sky)
}

pub(super) fn render(
    world: &World,
    camera: Camera,
    w: usize,
    h: usize,
    exposure: f32,
    sky: &Environment,
    background: Background,
) -> Result<Image, String> {
    let (device, queue, _) = connect(&wgpu::Instance::default(), None)?;
    dimensions(&device, w, h)?;
    // Resolve custom backdrops in linear light. Keep fractional coverage and
    // material alpha at high precision until conversion to straight-alpha PNG.
    let format = if background == Background::Studio {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba16Float
    };
    let scene = Scene::new(device, queue, format, world, sky)?;
    let device = &scene.device;
    let (width, height) = (w as u32, h as u32);
    let out = texture(
        device,
        format,
        width,
        height,
        1,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
    );
    let mut target = scene.target(width, height);
    target.background = background;
    let mut encoder = device.create_command_encoder(&Default::default());
    scene.draw(
        &mut encoder,
        &target,
        &out.create_view(&Default::default()),
        camera,
        exposure,
    );
    download(device, &scene.queue, encoder, &out)
}

fn straight_pixel(pixel: [u16; 4]) -> [u8; 4] {
    let [r, g, b, a] = pixel.map(|v| half::f16::from_bits(v).to_f32());
    let alpha = (255. * a).round() as u8;
    if alpha == 0 {
        return [0; 4];
    }
    // Both source-over blending and MSAA resolve contribute premultiplied RGB.
    [srgb(r / a), srgb(g / a), srgb(b / a), alpha]
}

fn download(
    device: &Device,
    queue: &Queue,
    mut encoder: wgpu::CommandEncoder,
    out: &wgpu::Texture,
) -> Result<Image, String> {
    let (width, height) = (out.width(), out.height());
    let (w, h) = (width as usize, height as usize);
    // GPU rows are padded to 256 bytes. Keep arbitrary widths, including thumbnails.
    let float = out.format() == TextureFormat::Rgba16Float;
    let row_bytes = width * if float { 8 } else { 4 };
    let stride = row_bytes.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let download = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        out.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &download,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        out.size(),
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let slice = download.slice(..);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device
        .poll(wgpu::PollType::Wait)
        .map_err(|e| e.to_string())?;
    rx.recv()
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let data = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity(w * h);
    for row in data.chunks_exact(stride as usize) {
        let row = &row[..row_bytes as usize];
        if float {
            let samples: &[[u16; 4]] = bytemuck::cast_slice(row);
            pixels.extend(samples.iter().copied().map(straight_pixel));
        } else {
            pixels.extend_from_slice(bytemuck::cast_slice(row));
        }
    }
    Ok(Image { w, h, pixels })
}

#[cfg(test)]
mod tests;
