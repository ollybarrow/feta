use super::{Fault, Session};
use crate::{
    glb,
    inspect::{photo::Settings, Background},
    preview,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Preview {
    pub view: Option<String>,
    pub size: Option<usize>,
    pub studio: bool,
    pub samples: Option<usize>,
    pub exposure: Option<f32>,
    pub background: Option<String>,
    pub transparent: bool,
    pub keep_shadow: bool,
}

impl Preview {
    pub(super) fn render(&self, s: &Session) -> Result<(Vec<u8>, Value), Fault> {
        let view = self.view.as_deref().unwrap_or("iso");
        let size = self.size.unwrap_or(384);
        if !(64..=768).contains(&size) {
            return Err("preview size must be between 64 and 768 pixels".into());
        }
        let background = match (self.background.as_deref(), self.transparent) {
            (Some(_), true) => return Err("choose either background or transparent".into()),
            (Some(value), false) => value.parse()?,
            (None, true) => Background::Transparent,
            (None, false) => Background::Studio,
        };
        let png = if self.studio {
            let samples = self.samples.unwrap_or(4);
            if !(1..=32).contains(&samples) {
                return Err("studio preview needs 1..32 samples".into());
            }
            Settings {
                view: view.into(),
                size: [size, size],
                samples,
                exposure: self.exposure.unwrap_or(0.),
                background,
                keep_shadow: self.keep_shadow,
                ..Default::default()
            }
            .preview(glb::packed(&s.meshes())?)?
        } else {
            if self.samples.is_some() || self.exposure.is_some() || self.keep_shadow {
                return Err("samples, exposure and keepShadow require studio mode".into());
            }
            preview::png_with_background(&s.meshes(), view, size, background)?
        };
        let mut report = json!({"view":view,"size":size});
        if background != Background::Studio {
            report["background"] = json!(background.to_string());
        }
        if self.keep_shadow {
            report["keepShadow"] = json!(true);
        }
        Ok((png, report))
    }
}

pub(super) fn run(s: &Session, fields: Map<String, Value>) -> Result<Value, Fault> {
    let request: Preview = serde_json::from_value(Value::Object(fields))?;
    let (png, mut report) = request.render(s)?;
    report["pngBase64"] = json!(STANDARD.encode(png));
    Ok(report)
}
