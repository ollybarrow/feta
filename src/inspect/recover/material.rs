use super::{idx, Document, Images, Value};
use crate::{
    inspect::math::numbers,
    model::{AlphaMode, Surface},
};

fn srgb(x: f32) -> u8 {
    let v = f64::from(x);
    let y = if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    };
    (255. * y).round() as u8
}

fn factor(v: &Value, key: &str, default: f32) -> Result<f32, String> {
    let Some(x) = v.get(key) else {
        return Ok(default);
    };
    x.as_f64()
        .filter(|x| (0.0..=1.).contains(x))
        .map(|x| x as f32)
        .ok_or_else(|| format!("invalid {key}"))
}

pub(super) fn read(
    d: &Document,
    id: Option<&Value>,
    images: &mut Images,
) -> Result<(String, Surface), String> {
    let m = match id {
        Some(i) => d.doc["materials"]
            .get(idx(i)?)
            .filter(|x| x.is_object())
            .ok_or("invalid material")?,
        None => &Value::Null,
    };
    let ext = &m["extensions"];
    let coat = &ext["KHR_materials_clearcoat"];
    if ext
        .as_object()
        .is_some_and(|v| v.keys().any(|k| k != "KHR_materials_clearcoat"))
        || (!ext.is_null() && !ext.is_object())
        || (!coat.is_null() && !coat.is_object())
        || coat.as_object().is_some_and(|v| {
            v.keys()
                .any(|k| !matches!(k.as_str(), "clearcoatFactor" | "clearcoatRoughnessFactor"))
        })
        || m.get("occlusionTexture").is_some()
        || m.get("emissiveTexture").is_some()
        || m.get("emissiveFactor")
            .map(numbers::<3>)
            .transpose()?
            .is_some_and(|v| v != [0.; 3])
    {
        return Err("unsupported material extension, emission or occlusion texture".into());
    }
    if m["normalTexture"]
        .get("scale")
        .is_some_and(|s| s.as_f64() != Some(1.))
    {
        return Err("non-unit normal map scale is unsupported".into());
    }
    let p = &m["pbrMetallicRoughness"];
    let rgba = p
        .get("baseColorFactor")
        .map(numbers::<4>)
        .transpose()?
        .unwrap_or([1.; 4]);
    if !rgba.iter().all(|x| (0.0..=1.0).contains(x)) {
        return Err("invalid baseColorFactor".into());
    }
    let [r, g, b, _] = rgba.map(srgb);
    let alpha_mode = match m.get("alphaMode").map(Value::as_str) {
        None | Some(Some("OPAQUE")) => None,
        Some(Some("BLEND")) => Some(AlphaMode::Blend),
        Some(Some("MASK")) => Some(AlphaMode::Mask),
        _ => return Err("invalid alphaMode".into()),
    };
    let alpha_cutoff = if alpha_mode == Some(AlphaMode::Mask) && m.get("alphaCutoff").is_some() {
        Some(factor(m, "alphaCutoff", 0.5)?)
    } else {
        None
    };
    let surface = Surface {
        keep_positions: false,
        metallic: Some(factor(p, "metallicFactor", 1.)?),
        clearcoat: coat
            .get("clearcoatFactor")
            .map(|_| factor(coat, "clearcoatFactor", 0.))
            .transpose()?,
        clearcoat_roughness: coat
            .get("clearcoatRoughnessFactor")
            .map(|_| factor(coat, "clearcoatRoughnessFactor", 0.))
            .transpose()?,
        roughness: Some(factor(p, "roughnessFactor", 1.)?),
        opacity: if alpha_mode.is_some() { rgba[3] } else { 1. },
        alpha_mode,
        alpha_cutoff,
        double_sided: m["doubleSided"].as_bool().unwrap_or(false),
        base_color_png: images.map(d, &p["baseColorTexture"])?,
        metallic_roughness_png: images.map(d, &p["metallicRoughnessTexture"])?,
        normal_png: images.map(d, &m["normalTexture"])?,
        ..Surface::default()
    };
    Ok((format!("#{r:02X}{g:02X}{b:02X}"), surface))
}
