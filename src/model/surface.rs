//! Material values and texture attributes shared by editable meshes and GLB export.
use super::{tangents, Detail, Mesh, Preset};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlphaMode {
    Mask,
    Blend,
}
impl AlphaMode {
    pub(crate) fn gltf(self) -> &'static str {
        match self {
            Self::Mask => "MASK",
            Self::Blend => "BLEND",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", default, deny_unknown_fields)]
pub struct Surface {
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub preset: Option<Preset>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub detail: Option<Detail>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub metallic: Option<f32>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub roughness: Option<f32>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub clearcoat: Option<f32>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub clearcoat_roughness: Option<f32>,
    pub opacity: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alpha_mode: Option<AlphaMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alpha_cutoff: Option<f32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub double_sided: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_positions: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_color_png: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metallic_roughness_png: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal_png: Option<String>,
    /// Shared, procedurally generated maps exist only on the tessellated mesh.
    #[serde(skip)]
    pub generated: [Option<std::sync::Arc<str>>; 3],
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            preset: None,
            detail: None,
            metallic: None,
            roughness: None,
            clearcoat: None,
            clearcoat_roughness: None,
            opacity: 1.,
            alpha_mode: None,
            alpha_cutoff: None,
            double_sided: false,
            keep_positions: false,
            base_color_png: None,
            metallic_roughness_png: None,
            normal_png: None,
            generated: Default::default(),
        }
    }
}

pub(crate) fn decode_png(text: &str) -> Result<Vec<u8>, String> {
    if text.len() > 1_400_000 {
        return Err("an embedded PNG may contain at most 1 MiB".into());
    }
    let bytes = STANDARD
        .decode(text)
        .map_err(|e| format!("invalid base64 PNG: {e}"))?;
    if bytes.len() > (1 << 20) {
        return Err("an embedded PNG may contain at most 1 MiB".into());
    }
    let mut reader = png::Decoder::new(Cursor::new(&bytes))
        .read_info()
        .map_err(|e| format!("invalid embedded PNG: {e}"))?;
    let info = reader.info();
    if info.width > 2048 || info.height > 2048 || info.animation_control.is_some() {
        return Err("embedded textures must be still PNGs up to 2048 by 2048".into());
    }
    reader
        .next_frame(&mut vec![0; reader.output_buffer_size()])
        .map_err(|e| format!("invalid embedded PNG: {e}"))?;
    Ok(bytes)
}

pub(crate) fn check(mesh: &Mesh) -> Result<(), String> {
    let s = &mesh.surface;
    if !mesh.tangents.is_empty()
        && (mesh.tangents.len() != mesh.positions.len()
            || !mesh.tangents.iter().all(|t| {
                let length = t[..3].iter().map(|v| v * v).sum::<f32>();
                (0.999..=1.001).contains(&length) && t[3].abs() == 1.0
            }))
    {
        return Err("tangents need one finite unit vector and handedness per vertex".into());
    }
    if [
        s.metallic,
        s.roughness,
        s.clearcoat,
        s.clearcoat_roughness,
        Some(s.opacity),
    ]
    .iter()
    .flatten()
    .any(|n| !(0.0..=1.0).contains(n))
    {
        return Err("material metallic, roughness, clearcoat, clearcoat_roughness and opacity must be between 0 and 1".into());
    }
    if s.alpha_cutoff
        .is_some_and(|v| !(0.0..=1.0).contains(&v) || s.alpha_mode != Some(AlphaMode::Mask))
    {
        return Err("alpha_cutoff must be between 0 and 1 and requires alpha_mode mask".into());
    }
    let valid_count = |n: usize| n == 0 || n == mesh.positions.len();
    if !valid_count(mesh.texcoords.len()) || !mesh.texcoords.iter().flatten().all(|n| n.is_finite())
    {
        return Err("texture coordinates must be finite with one pair per vertex".into());
    }
    if !valid_count(mesh.colors.len())
        || !mesh
            .colors
            .iter()
            .flatten()
            .all(|n| (0.0..=1.0).contains(n))
    {
        return Err("linear RGBA colors must be in [0, 1] with one color per vertex".into());
    }
    if s.has_texture() && mesh.texcoords.is_empty() {
        return Err("textured parts need UV coordinates".into());
    }
    Ok(())
}

impl Surface {
    fn has_texture(&self) -> bool {
        self.textures().iter().any(Option::is_some)
    }

    /// Effective base-color, metallic-roughness and normal PNGs in base64.
    pub fn textures(&self) -> [Option<&str>; 3] {
        let authored = [
            self.base_color_png.as_deref(),
            self.metallic_roughness_png.as_deref(),
            self.normal_png.as_deref(),
        ];
        std::array::from_fn(|i| authored[i].or(self.generated[i].as_deref()))
    }
}

pub(super) fn finish(mesh: &mut Mesh) -> Result<(), String> {
    check(mesh)?;
    if mesh.surface.textures()[2].is_some() {
        mesh.tangents = tangents(mesh);
    }
    mesh.color[3] = mesh.surface.opacity;
    Ok(())
}
