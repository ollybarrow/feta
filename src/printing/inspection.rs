//! Read a sliced job and optionally publish its standalone viewer.
use super::{bounded, gcode, resin, Settings};
use crate::operations::{write_new, Fault};
use serde_json::{json, Value};
use std::path::Path;

pub fn inspect(input: &Path, settings: &Settings, view: Option<&Path>) -> Result<Value, Fault> {
    settings.validate()?;
    let data = bounded(input)?;
    let ext = input
        .extension()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let (mut report, html) = match ext.as_str() {
        "sl1" | "sl1s" if settings.process != "resin" => {
            return Err("SL1 inspection requires a resin profile".into())
        }
        "gcode" | "gco" | "g" if settings.process != "fdm" => {
            return Err("G-code inspection requires an FDM profile".into())
        }
        "gcode" | "gco" | "g" => (
            gcode::analyze(
                &data,
                settings.bed_mm,
                settings.filament_mm,
                settings.density,
                settings.price_kg,
            )?,
            view.map(|_| gcode::preview(&data, settings.bed_mm))
                .transpose()?,
        ),
        "sl1" | "sl1s" => resin::inspect(&data, settings, view.is_some())?,
        _ => return Err("inspect expects plain text .gcode, .gco, .g or a .sl1 archive".into()),
    };
    if let (Some(path), Some(html)) = (view, html) {
        if path.extension().and_then(|v| v.to_str()) != Some("html") {
            return Err("preview output must end in .html".into());
        }
        write_new(path, html.as_bytes(), |_| Ok(()))?;
        report["preview"] = json!(path);
    }
    Ok(report)
}
