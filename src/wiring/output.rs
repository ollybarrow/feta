//! All artifacts in a job derive from the same resolved routes and pin table.
mod csv;
mod template;

use super::diagram;
use crate::{
    glb,
    operations::{output_directory, Fault},
    preview,
    session::Session,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

pub(super) fn publish(
    dest: &Path,
    base: &Session,
    s: &Session,
    scene: &[u8],
    plan: &Value,
    report: &Value,
) -> Result<Value, Fault> {
    let parent = output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new wiring directory".into());
    }
    let temp = tempfile::Builder::new()
        .prefix(".feta-wiring-")
        .tempdir_in(parent)?;
    let folder = temp.path();
    fs::write(folder.join("scene.json"), scene)?;
    if !base.meshes().is_empty() {
        fs::write(
            folder.join("source.json"),
            serde_json::to_vec(&base.scene())?,
        )?;
    }
    fs::write(folder.join("plan.json"), serde_json::to_vec(plan)?)?;
    fs::write(folder.join("model.glb"), glb::packed(&s.meshes())?)?;
    fs::write(
        folder.join("preview.png"),
        preview::png(&s.meshes(), "iso", 768)?,
    )?;
    fs::write(
        folder.join("report.json"),
        serde_json::to_vec_pretty(report)?,
    )?;
    csv::tables(folder, report)?;
    fs::write(folder.join("wiring.svg"), diagram::svg(report))?;
    let safe = report.to_string().replace('<', "\\u003c");
    let data = format!(r#"<script id="data" type="application/json">{safe}</script>"#);
    let html = template::HTML.replacen("<!--DATA-->", &data, 1);
    fs::write(folder.join("wiring.html"), html)?;
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        files.push(entry?.file_name().to_string_lossy().into_owned());
    }
    files.sort();
    if dest.try_exists()? {
        return Err("wiring destination appeared during build".into());
    }
    fs::rename(folder, dest)?;
    Ok(
        json!({"dir":dest,"files":files,"pass":report["pass"],"warnings":report["warnings"],
        "parts":report["parts"],"connectors":report["connectors"].as_array().unwrap().len(),
        "wires":report["wires"].as_array().unwrap().len(),"total_cut_mm":report["total_cut_mm"]}),
    )
}
