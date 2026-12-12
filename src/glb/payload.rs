use super::{align4, document::*, MAX_LENGTH, TOO_LARGE};
use crate::model::{surface, Mesh, Surface};
use std::collections::HashMap;

pub(super) struct Payload<'a> {
    pub doc: Document<'a>,
    pub bytes: Vec<u8>,
    images: HashMap<&'a str, usize>,
}

impl<'a> Payload<'a> {
    pub fn new(count: usize) -> Self {
        Self {
            doc: Document {
                asset: Asset {
                    version: "2.0",
                    generator: "Feta",
                },
                extensions_used: Vec::new(),
                scene: 0,
                scenes: [Scene {
                    nodes: (0..count).collect(),
                }],
                nodes: Vec::with_capacity(count),
                meshes: Vec::with_capacity(count),
                materials: Vec::with_capacity(count),
                accessors: Vec::new(),
                buffer_views: Vec::new(),
                buffers: [Buffer { byte_length: 0 }],
                images: Vec::new(),
                textures: Vec::new(),
            },
            bytes: Vec::new(),
            images: HashMap::new(),
        }
    }

    fn view(&mut self, bytes: usize, target: Option<u32>) -> Result<usize, String> {
        let offset = self.bytes.len() as u64;
        let end = align4(offset.checked_add(bytes as u64).ok_or(TOO_LARGE)?);
        if end > MAX_LENGTH || end > isize::MAX as u64 {
            return Err(TOO_LARGE.into());
        }
        let view = self.doc.buffer_views.len();
        self.doc.buffer_views.push(View {
            buffer: 0,
            byte_offset: offset as usize,
            byte_length: bytes,
            target,
        });
        Ok(view)
    }

    fn pad(&mut self) {
        self.bytes
            .resize(align4(self.bytes.len() as u64) as usize, 0);
    }

    pub fn index(&mut self, mesh: &Mesh) -> Result<usize, String> {
        let wide = mesh.positions.len() > u16::MAX as usize;
        let len = mesh.indices.len() * if wide { 4 } else { 2 };
        let view = self.view(len, Some(34963))?;
        for &index in &mesh.indices {
            if wide {
                self.bytes.extend_from_slice(&index.to_le_bytes());
            } else {
                self.bytes.extend_from_slice(&(index as u16).to_le_bytes());
            }
        }
        self.pad();
        let index = self.doc.accessors.len();
        self.doc.accessors.push(Accessor {
            buffer_view: view,
            component_type: if wide { 5125 } else { 5123 },
            count: mesh.indices.len(),
            kind: "SCALAR",
            min: None,
            max: None,
        });
        Ok(index)
    }

    pub fn vectors<const N: usize>(
        &mut self,
        data: &[[f32; N]],
        bounds: Option<([f32; 3], [f32; 3])>,
    ) -> Result<Option<usize>, String> {
        if data.is_empty() {
            return Ok(None);
        }
        let view = self.view(std::mem::size_of_val(data), Some(34962))?;
        for &value in data.iter().flatten() {
            self.bytes.extend_from_slice(&value.to_le_bytes());
        }
        let index = self.doc.accessors.len();
        let (min, max) = bounds.map_or((None, None), |(lo, hi)| (Some(lo), Some(hi)));
        self.doc.accessors.push(Accessor {
            buffer_view: view,
            component_type: 5126,
            count: data.len(),
            kind: match N {
                2 => "VEC2",
                3 => "VEC3",
                4 => "VEC4",
                _ => unreachable!(),
            },
            min,
            max,
        });
        Ok(Some(index))
    }

    fn texture(&mut self, src: Option<&'a str>) -> Result<Option<TextureRef>, String> {
        let Some(src) = src else { return Ok(None) };
        if let Some(&index) = self.images.get(src) {
            return Ok(Some(TextureRef { index }));
        }
        let bytes = surface::decode_png(src)?;
        let view = self.view(bytes.len(), None)?;
        self.bytes.extend(bytes);
        self.pad();
        let index = self.doc.textures.len();
        let source = self.doc.images.len();
        self.doc.images.push(Image {
            mime_type: "image/png",
            buffer_view: view,
        });
        self.doc.textures.push(Texture { source });
        self.images.insert(src, index);
        Ok(Some(TextureRef { index }))
    }

    pub fn material(&mut self, mesh: &Mesh, material: &'a Surface) -> Result<usize, String> {
        let [base, packed, normal] = material.textures();
        let base_color_texture = self.texture(base)?;
        let metallic_roughness_texture = self.texture(packed)?;
        let normal_texture = self.texture(normal)?;
        let index = self.doc.materials.len();
        let vertex_alpha = mesh.colors.iter().any(|c| c[3] < 1.0);
        let [metallic_factor, roughness_factor, coat, rough] = material.factors();
        let extensions = (coat > 0.).then(|| {
            let k = "KHR_materials_clearcoat";
            if !self.doc.extensions_used.contains(&k) {
                self.doc.extensions_used.push(k);
            }
            serde_json::json!({(k):{"clearcoatFactor":coat,"clearcoatRoughnessFactor":rough}})
        });
        self.doc.materials.push(Material {
            extensions,
            pbr_metallic_roughness: Pbr {
                base_color_factor: mesh.color,
                metallic_factor,
                roughness_factor,
                base_color_texture,
                metallic_roughness_texture,
            },
            alpha_mode: material
                .alpha_mode
                .map(|mode| mode.gltf())
                .or_else(|| (mesh.color[3] < 1.0 || vertex_alpha).then_some("BLEND")),
            alpha_cutoff: material.alpha_cutoff,
            double_sided: material.double_sided,
            normal_texture,
        });
        Ok(index)
    }
}
