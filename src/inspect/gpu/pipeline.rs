use super::{Device, TextureFormat};
use wgpu::{BindingType, ShaderStages, TextureSampleType};

fn uniform() -> BindingType {
    BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}
fn texture(sample_type: TextureSampleType) -> BindingType {
    BindingType::Texture {
        sample_type,
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    }
}

fn layout(device: &Device, bindings: &[BindingType]) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = bindings
        .iter()
        .enumerate()
        .map(|(index, &ty)| wgpu::BindGroupLayoutEntry {
            binding: index as u32,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    })
}

pub(super) const DEPTH: TextureFormat = TextureFormat::Depth32Float;
pub(super) const SAMPLES: u32 = 4;
pub(super) const STRIDE: u64 = 18 * 4;

pub(super) struct Pipelines {
    pub opaque: wgpu::RenderPipeline,
    pub blend: wgpu::RenderPipeline,
    pub shadow: wgpu::RenderPipeline,
    pub floor: wgpu::RenderPipeline,
}

impl Pipelines {
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let scene = layout(
            device,
            &[
                uniform(),
                texture(TextureSampleType::Depth),
                BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                texture(TextureSampleType::Float { filterable: true }),
                BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ],
        );
        let mut bindings = vec![uniform()];
        for _ in 0..4 {
            bindings.push(texture(TextureSampleType::Float { filterable: true }));
            bindings.push(BindingType::Sampler(wgpu::SamplerBindingType::Filtering));
        }
        let maps = layout(device, &bindings);
        let main_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&scene, &maps],
            push_constant_ranges: &[],
        });
        let floor_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&scene],
            push_constant_ranges: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Feta studio preview"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("studio.wgsl"),
                    "\n",
                    include_str!("light.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = |entry: &str, blend: bool| {
            let shadow = entry == "depth_vertex";
            let floor = entry == "floor_vertex";
            let attributes = wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x4,3=>Float32x4,4=>Float32x4];
            let instance = wgpu::vertex_attr_array![5=>Float32x4];
            let buffers = [
                wgpu::VertexBufferLayout {
                    array_stride: STRIDE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                },
                wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &instance,
                },
            ];

            let targets = [Some(wgpu::ColorTargetState {
                format,
                blend: blend.then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: (!shadow).then_some(if floor { &floor_layout } else { &main_layout }),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers: if floor { &[] } else { &buffers },
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: !blend,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: Default::default(),
                    bias: if shadow {
                        wgpu::DepthBiasState {
                            constant: 2,
                            slope_scale: 1.6,
                            clamp: 0.,
                        }
                    } else {
                        Default::default()
                    },
                }),
                multisample: wgpu::MultisampleState {
                    count: if shadow { 1 } else { SAMPLES },
                    ..Default::default()
                },
                fragment: (!shadow).then_some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if floor { "floor_fragment" } else { "fragment" }),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview: None,
                cache: None,
            })
        };
        Self {
            opaque: pipeline("vertex", false),
            blend: pipeline("vertex", true),
            shadow: pipeline("depth_vertex", false),
            floor: pipeline("floor_vertex", false),
        }
    }
}
