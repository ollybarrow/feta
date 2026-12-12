use super::{idx, Document, Value};
use crate::{
    inspect::{access::data_uri, image::Image},
    model::surface::decode_png,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Images {
    data: HashMap<usize, String>,
    bytes: usize,
}

impl Images {
    pub(super) fn map(&mut self, d: &Document, info: &Value) -> Result<Option<String>, String> {
        if info.is_null() {
            return Ok(None);
        }
        if info.get("extensions").is_some()
            || info
                .get("texCoord")
                .map(idx)
                .transpose()?
                .unwrap_or_default()
                != 0
        {
            return Err("recovery supports untransformed TEXCOORD_0 maps only".into());
        }
        let tex = &d.doc["textures"][idx(&info["index"])?];
        if let Some(v) = tex.get("sampler") {
            let s = d.doc["samplers"]
                .get(idx(v)?)
                .ok_or("missing texture sampler")?;
            if ["wrapS", "wrapT"]
                .iter()
                .any(|k| s.get(k).is_some_and(|n| n != 10497))
                || s.get("magFilter").is_some_and(|n| n != 9729)
                || s.get("minFilter").is_some_and(|n| n != 9987 && n != 9729)
            {
                return Err("only repeating textures with linear filtering are supported".into());
            }
        }
        let id = idx(&tex["source"])?;
        if let std::collections::hash_map::Entry::Vacant(slot) = self.data.entry(id) {
            let im = &d.doc["images"][id];
            let data;
            let bytes = if let Some(uri) = im["uri"].as_str() {
                data = data_uri(uri)?;
                &data
            } else {
                d.view(idx(&im["bufferView"])?)?
            };
            let png = if bytes.starts_with(&[0xff, 0xd8]) {
                STANDARD.encode(convert(bytes)?)
            } else {
                if bytes.len() > 1 << 20 {
                    return Err("editable PNG exceeds 1 MiB".into());
                }
                STANDARD.encode(bytes)
            };
            decode_png(&png)?;
            slot.insert(png);
        }
        let png = &self.data[&id];
        self.bytes += png.len();
        if self.bytes > 64 << 20 {
            return Err("repeated editable textures exceed 64 MiB".into());
        }
        Ok(Some(png.clone()))
    }
}

// Native scenes carry embedded PNGs. Preserve PNG bytes directly and store
// decoded JPEG pixels losslessly when the source texture is a JPEG.
fn convert(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let image = Image::decode(bytes)?;
    if image.w > 2048 || image.h > 2048 {
        return Err("native textures are limited to 2048 x 2048".into());
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.w as u32, image.h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut w = encoder.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(image.pixels.as_flattened())
        .map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}
