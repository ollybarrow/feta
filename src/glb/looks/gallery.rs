use super::{list, select};
use crate::inspect::photo::Settings;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

/// Render the original and each named variant from one camera. The returned
/// HTML contains still images only and works without a server or GLB viewer.
pub fn gallery(
    bytes: &[u8],
    title: &str,
    width: usize,
    samples: usize,
    camera: Value,
) -> Result<String, String> {
    if !(44..=1320).contains(&width) || !(1..=64).contains(&samples) {
        return Err("gallery needs a width of 44..1320 and 1..64 samples".into());
    }
    if !camera.is_object() {
        return Err("expected a camera object".into());
    }
    let variants = list(bytes)?;
    if !(1..=32).contains(&variants.len()) {
        return Err("gallery needs a GLB with 1..32 named variants".into());
    }
    let studio = Settings {
        size: [width, (width * 8 + 5) / 11],
        samples,
        camera,
        ..Default::default()
    };
    let image = |name: &str, data| -> Result<Value, String> {
        let png = studio.preview(data)?;
        Ok(json!({"name":name, "png":STANDARD.encode(png)}))
    };
    let mut images = vec![image("Original", bytes.to_vec())?];
    for name in variants {
        images.push(image(&name, select(bytes, &name)?)?);
    }
    let data = json!({"title":title,"images":images});
    // Script raw text ends at a literal closing tag even for application/json.
    let data = data.to_string().replace('<', "\\u003c");
    Ok(include_str!("gallery.html").replacen("__FETA_GALLERY__", &data, 1))
}
