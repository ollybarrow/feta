use super::{
    buffers::{depth, Mesh},
    maps,
    pipeline::{Pipelines, DEPTH, SAMPLES},
    texture, Background, Camera, Device, Queue, TextureFormat, TextureUsages, World, V,
};
use crate::inspect::sampling::linear;
use wgpu::{StoreOp, TextureView};

pub(super) struct Scene {
    pub device: Device,
    pub queue: Queue,
    format: TextureFormat,
    pipelines: Pipelines,
    mesh: Mesh,
    lighting: super::sky::Lighting,
    materials: Vec<wgpu::BindGroup>,
}

pub(super) struct Target {
    color: TextureView,
    depth: TextureView,
    aspect: f32,
    pub background: Background,
}

pub(super) fn row(v: V, w: f32) -> [f32; 4] {
    [v.0, v.1, v.2, w]
}

impl Scene {
    pub fn new(
        device: Device,
        queue: Queue,
        format: TextureFormat,
        world: &World,
        sky: &super::Environment,
    ) -> Result<Self, String> {
        let mesh = Mesh::upload(&device, world)?;
        let pipelines = Pipelines::new(&device, format);
        let materials = maps::bind(
            &world.surface,
            &device,
            &queue,
            &pipelines.opaque.get_bind_group_layout(1),
        )?;
        let lighting = super::sky::setup(&device, &queue, world, sky, &pipelines)?;
        let mut encoder = device.create_command_encoder(&Default::default());
        lighting.cast(&mut encoder, &mesh, &pipelines, &[]);
        queue.submit([encoder.finish()]);
        Ok(Self {
            device,
            queue,
            format,
            pipelines,
            mesh,
            lighting,
            materials,
        })
    }

    pub fn target(&self, width: u32, height: u32) -> Target {
        let view = |format| {
            texture(
                &self.device,
                format,
                width,
                height,
                SAMPLES,
                TextureUsages::RENDER_ATTACHMENT,
            )
            .create_view(&Default::default())
        };
        Target {
            color: view(self.format),
            depth: view(DEPTH),
            aspect: width as f32 / height as f32,
            background: Background::Studio,
        }
    }

    pub fn present(
        &self,
        target: &Target,
        frame: wgpu::SurfaceTexture,
        camera: Camera,
        exposure: f32,
    ) {
        let out = frame.texture.create_view(&Default::default());
        let mut commands = self.device.create_command_encoder(&Default::default());
        self.draw(&mut commands, target, &out, camera, exposure);
        self.queue.submit([commands.finish()]);
        frame.present();
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &Target,
        out: &TextureView,
        c: Camera,
        exposure: f32,
    ) {
        self.draw_posed(encoder, target, out, c, exposure, &[]);
    }

    #[cfg(feature = "live")]
    pub fn update(&self, encoder: &mut wgpu::CommandEncoder, poses: &[[f32; 4]]) {
        self.mesh.update(&self.queue, poses);
        self.lighting
            .cast(encoder, &self.mesh, &self.pipelines, poses);
    }

    pub fn draw_posed(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &Target,
        out: &TextureView,
        c: Camera,
        exposure: f32,
        poses: &[[f32; 4]],
    ) {
        let view = [
            row(c.focus, exposure.exp2()),
            row(c.right, 2. / c.width),
            row(c.up, 2. * target.aspect / c.width),
            row(c.toward, 0.),
        ];
        self.queue
            .write_buffer(&self.lighting.camera, 0, bytemuck::cast_slice(&view));
        let clear = match target.background {
            Background::Studio => wgpu::Color::WHITE,
            Background::Transparent => wgpu::Color::TRANSPARENT,
            Background::Solid(rgb) => {
                let [r, g, b] = rgb.map(|v| f64::from(linear(v)));
                wgpu::Color { r, g, b, a: 1. }
            }
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.color,
                resolve_target: Some(out),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(depth(&target.depth, StoreOp::Discard)),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.lighting.frame, &[]);
        if target.background == Background::Studio {
            pass.set_pipeline(&self.pipelines.floor);
            pass.draw(0..3, 0..1);
        }
        self.mesh.bind(&mut pass);
        pass.set_pipeline(&self.pipelines.opaque);
        let mut panes = vec![];
        for b in self.mesh.visible(poses) {
            if b.blend {
                panes.push(b);
                continue;
            }
            pass.set_bind_group(1, &self.materials[b.material], &[]);
            pass.draw_indexed(b.indices.clone(), 0, b.instances());
        }
        if !panes.is_empty() {
            panes.sort_by(|a, b| {
                a.depth(c.toward, poses)
                    .total_cmp(&b.depth(c.toward, poses))
            });
            pass.set_pipeline(&self.pipelines.blend);
            for b in panes {
                pass.set_bind_group(1, &self.materials[b.material], &[]);
                pass.draw_indexed(b.indices.clone(), 0, b.instances());
            }
        }
    }
}
