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
struct Texture {
    source: usize,
    wrap: [u64; 2],
}
pub(super) struct Surface {
    pub materials: Vec<Material>,
    pub images: Vec<Image>,
    textures: Vec<Texture>,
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
            materials.push(Material {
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
    pub fn sample(&self, m: Map, uv: [[f32; 2]; 2]) -> [f32; 4] {
        let t = &self.textures[m.id];
        let im = &self.images[t.source];
        let [u, v] = uv[m.uv];
        let coord = |v: f32, extent: usize, wrap: u64| {
            let p = match wrap {
                33071 => v.clamp(0., 1.),
                33648 => 1. - (v.rem_euclid(2.) - 1.).abs(),
                _ => v.rem_euclid(1.),
            } * extent as f32
                - 0.5;
            let lo = p.floor() as i32;
            let s = extent as i32;
            let address = |i: i32| {
                if wrap == 10497 {
                    i.rem_euclid(s) as usize
                } else {
                    i.clamp(0, s - 1) as usize
                }
            };
            (address(lo), address(lo + 1), p - lo as f32)
        };
        let (x0, x1, fx) = coord(u, im.w, t.wrap[0]);
        let (y0, y1, fy) = coord(v, im.h, t.wrap[1]);
        let [a, b, c, d] = [
            y0 * im.w + x0,
            y0 * im.w + x1,
            y1 * im.w + x0,
            y1 * im.w + x1,
        ]
        .map(|i| im.pixels[i]);
        std::array::from_fn(|i| {
            ((1. - fy) * ((1. - fx) * a[i] as f32 + fx * b[i] as f32)
                + fy * ((1. - fx) * c[i] as f32 + fx * d[i] as f32))
                / 255.
        })
    }
}
