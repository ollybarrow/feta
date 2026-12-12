use super::{
    access::{data_uri, idx, Document},
    image::Image,
    math::numbers,
};
use serde_json::Value;

#[derive(Clone, Copy)]
pub(super) struct Map {
    pub id: usize,
    pub uv: usize,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Alpha {
    Opaque,
    Mask,
    Blend,
}
pub(super) struct Material {
    pub color: [f32; 4],
    pub metal: f32,
    pub rough: f32,
    pub coat: f32,
    pub coat_rough: f32,
    pub normal_strength: f32,
    pub cutoff: f32,
    pub base_map: Option<Map>,
    pub mr_map: Option<Map>,
    pub normal_map: Option<Map>,
    pub emissive: [f32; 3],
    pub emissive_map: Option<Map>,
    pub alpha: Alpha,
    pub double: bool,
    pub unlit: bool,
}
pub(super) struct Texture {
    pub source: usize,
    pub wrap: [u64; 2],
}
pub(super) struct Surface {
    pub materials: Vec<Material>,
    pub images: Vec<Image>,
    pub textures: Vec<Texture>,
}
fn map(v: &Value, n: usize) -> Result<Option<Map>, String> {
    if v.is_null() {
        return Ok(None);
    }
    let id = idx(&v["index"])?;
    let uv = v.get("texCoord").map(idx).transpose()?.unwrap_or(0);
    if id >= n || uv > 1 {
        return Err("invalid texture index or unsupported UV set".into());
    }
    if v["extensions"].get("KHR_texture_transform").is_some() {
        return Err("texture transforms are unsupported in inspection".into());
    }
    Ok(Some(Map { id, uv }))
}
impl Surface {
    pub fn read(d: &Document) -> Result<Self, String> {
        let mut images = Vec::new();
        for im in d.doc["images"].as_array().into_iter().flatten() {
            let data;
            let bytes = if let Some(s) = im["uri"].as_str() {
                data = data_uri(s)?;
                &data[..]
            } else {
                d.view(idx(&im["bufferView"])?)?
            };
            images.push(Image::decode(bytes)?);
        }
        let mut textures = Vec::new();
        for tex in d.doc["textures"].as_array().into_iter().flatten() {
            let source = idx(&tex["source"])?;
            if source >= images.len() {
                return Err("invalid texture source".into());
            }
            let sam = tex
                .get("sampler")
                .map(idx)
                .transpose()?
                .and_then(|i| d.doc["samplers"].get(i));
            let wrap = ["wrapS", "wrapT"].map(|k| sam.and_then(|s| s[k].as_u64()).unwrap_or(10497));
            textures.push(Texture { source, wrap });
        }
        let mut materials = Vec::new();
        for m in d.doc["materials"]
            .as_array()
            .into_iter()
            .flatten()
            .chain([&Value::Null])
        {
            let p = &m["pbrMetallicRoughness"];
            let n = textures.len();
            let coat = &m["extensions"]["KHR_materials_clearcoat"];
            let factor = |key: &str| -> Result<f32, String> {
                let Some(v) = coat.get(key) else {
                    return Ok(0.);
                };
                v.as_f64()
                    .filter(|n| (0.0..=1.0).contains(n))
                    .map(|n| n as f32)
                    .ok_or_else(|| format!("invalid {key}"))
            };
            materials.push(Material {
                coat: factor("clearcoatFactor")?,
                coat_rough: factor("clearcoatRoughnessFactor")?,
                color: p
                    .get("baseColorFactor")
                    .map(numbers)
                    .transpose()?
                    .unwrap_or([1.; 4]),
                metal: p["metallicFactor"].as_f64().unwrap_or(1.) as f32,
                rough: p["roughnessFactor"].as_f64().unwrap_or(1.) as f32,
                normal_strength: m["normalTexture"]["scale"].as_f64().unwrap_or(1.) as f32,
                cutoff: m["alphaCutoff"].as_f64().unwrap_or(0.5) as f32,
                base_map: map(&p["baseColorTexture"], n)?,
                mr_map: map(&p["metallicRoughnessTexture"], n)?,
                normal_map: map(&m["normalTexture"], n)?,
                emissive_map: map(&m["emissiveTexture"], n)?,
                emissive: m
                    .get("emissiveFactor")
                    .map(numbers)
                    .transpose()?
                    .unwrap_or([0.; 3]),
                alpha: match m["alphaMode"].as_str() {
                    Some("BLEND") => Alpha::Blend,
                    Some("MASK") => Alpha::Mask,
                    _ => Alpha::Opaque,
                },
                double: m["doubleSided"].as_bool().unwrap_or(false),
                unlit: m["extensions"].get("KHR_materials_unlit").is_some(),
            })
        }
        Ok(Self {
            materials,
            images,
            textures,
        })
    }
}
