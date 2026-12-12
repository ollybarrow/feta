use super::{Fault, Session};
use crate::{glb, inspect::photo::Settings, preview};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Deserialize)]
struct Preview {
    view: Option<String>,
    size: Option<usize>,
    #[serde(default)]
    studio: bool,
    samples: Option<usize>,
    exposure: Option<f32>,
}

pub(super) fn run(s: &Session, fields: Map<String, Value>) -> Result<Value, Fault> {
    let request: Preview = serde_json::from_value(Value::Object(fields))?;
    let view = request.view.as_deref().unwrap_or("iso");
    let size = request.size.unwrap_or(384);
    if !(64..=768).contains(&size) {
        return Err("preview size must be between 64 and 768 pixels".into());
    }
    let png = if request.studio {
        let samples = request.samples.unwrap_or(4);
        if !(1..=32).contains(&samples) {
            return Err("studio preview needs 1..32 samples".into());
        }
        Settings {
            view: view.into(),
            size: [size, size],
            samples,
            exposure: request.exposure.unwrap_or(0.),
            ..Default::default()
        }
        .preview(glb::packed(&s.meshes())?)?
    } else {
        if request.samples.is_some() || request.exposure.is_some() {
            return Err("samples and exposure require studio mode".into());
        }
        preview::png(&s.meshes(), view, size)?
    };
    Ok(json!({"pngBase64":STANDARD.encode(png),"view":view,"size":size}))
}
