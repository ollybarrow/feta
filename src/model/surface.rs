//! Material values and texture attributes shared by editable meshes and GLB export.
use super::{math, Mesh};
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
#[serde(default, deny_unknown_fields)]
pub struct Surface {
    pub metallic: f32,
    pub roughness: f32,
    pub opacity: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alpha_mode: Option<AlphaMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alpha_cutoff: Option<f32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub double_sided: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_color_png: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metallic_roughness_png: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal_png: Option<String>,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            metallic: 0.,
            roughness: 1.,
            opacity: 1.,
            alpha_mode: None,
            alpha_cutoff: None,
            double_sided: false,
            base_color_png: None,
            metallic_roughness_png: None,
            normal_png: None,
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
    if [s.metallic, s.roughness, s.opacity]
        .iter()
        .any(|n| !(0.0..=1.0).contains(n))
    {
        return Err("material metallic, roughness and opacity must be between 0 and 1".into());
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

    pub(crate) fn textures(&self) -> [Option<&str>; 3] {
        [
            self.base_color_png.as_deref(),
            self.metallic_roughness_png.as_deref(),
            self.normal_png.as_deref(),
        ]
    }
}

pub(super) fn finish(mesh: &mut Mesh) -> Result<(), String> {
    check(mesh)?;
    if mesh.surface.normal_png.is_some() {
        mesh.tangents = tangents(mesh);
    }
    mesh.color[3] = mesh.surface.opacity;
    Ok(())
}

// Use the UV gradient to orient detail normals. Degenerate UV corners get a
// deterministic axis orthogonal to the vertex normal.
pub fn tangents(mesh: &Mesh) -> Vec<[f32; 4]> {
    use math::{add, cross, dot, scale, sub, unit};
    let mut sums = vec![([0.; 3], [0.; 3]); mesh.positions.len()];
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|n| n as usize);
        let [p, q, r] = [a, b, c].map(|i| mesh.positions[i].map(f64::from));
        let [[u, v], [u1, v1], [u2, v2]] = [a, b, c].map(|i| mesh.texcoords[i].map(f64::from));
        let (du1, dv1, du2, dv2) = (u1 - u, v1 - v, u2 - u, v2 - v);
        let det = du1 * dv2 - dv1 * du2;
        if det.abs() < 1e-12 {
            continue;
        }
        let (e1, e2) = (sub(q, p), sub(r, p));
        let t = scale(sub(scale(e1, dv2), scale(e2, dv1)), 1. / det);
        let bvec = scale(sub(scale(e2, du1), scale(e1, du2)), 1. / det);
        for i in [a, b, c] {
            let (x, y) = &mut sums[i];
            *x = add(*x, t);
            *y = add(*y, bvec);
        }
    }
    mesh.normals
        .iter()
        .zip(sums)
        .map(|(normal, (t, b))| {
            let n = normal.map(f64::from);
            let tangent = unit(sub(t, scale(n, dot(n, t)))).unwrap_or_else(|| {
                let axis = if n[0].abs() < 0.9 {
                    [1., 0., 0.]
                } else {
                    [0., 1., 0.]
                };
                unit(cross(axis, n)).expect("axis orthogonal to a valid normal")
            });
            let sign = if dot(cross(n, tangent), b) < 0. {
                -1.
            } else {
                1.
            };
            [
                tangent[0] as f32,
                tangent[1] as f32,
                tangent[2] as f32,
                sign,
            ]
        })
        .collect()
}
