//! Publish the editable design and every artifact from the same STEP rebuild.
use super::{
    decode, output_directory, read_json, Fault, History, Options, Session, MAX_SCENE_BYTES,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

pub(super) fn scene_bytes(s: &Session, name: Option<&str>) -> Result<Vec<u8>, Fault> {
    let mut scene = s.scene();
    if let Some(name) = name {
        scene.name = name.to_owned();
    }
    let bytes = serde_json::to_vec(&scene)?;
    if bytes.len() as u64 > MAX_SCENE_BYTES {
        return Err("imported scene exceeds 8 MiB".into());
    }
    Ok(bytes)
}

// Use the actual exported STEP for all sampled artifacts. Failed transfer,
// tessellation, or rendering must leave the entire destination unpublished.
pub(super) fn rebuild(input: &str, flags: &[String], dest: &Path) -> Result<Value, Fault> {
    let options = Options::parse(flags, true)?;
    let tolerance = options.tolerance.unwrap_or(crate::reverse::DEFAULT_MM);
    let history = History::new(read_json(input)?, options)?;
    rebuild_history(history, tolerance, dest)
}

pub(super) fn rebuild_history(
    mut history: History,
    tolerance: f64,
    dest: &Path,
) -> Result<Value, Fault> {
    if dest.try_exists()? {
        return Err("choose a new CAD output directory".into());
    }
    let tmp = tempfile::Builder::new()
        .prefix(".feta-cad-")
        .tempdir_in(output_directory(dest)?)?;
    stage_rebuild(tmp.path(), &mut history, tolerance)?;
    publish(tmp, dest)?;
    Ok(
        json!({"dir":dest,"outputs":history.report["outputs"],"parts":history.report["parts"],
        "files":["design.json","model.step","history.json","scene.json","model.glb","preview.png"]}),
    )
}

pub(super) fn stage_rebuild(
    dir: &Path,
    history: &mut History,
    tolerance: f64,
) -> Result<(), Fault> {
    let step = history.build("step")?;
    let s = decode(&step, "step", tolerance)?;
    write_bundle(dir, history, &step, &s, tolerance)
}

pub(super) fn write_bundle(
    dir: &Path,
    history: &mut History,
    step: &[u8],
    s: &Session,
    tolerance: f64,
) -> Result<(), Fault> {
    fs::write(dir.join("design.json"), history.document()?)?;
    fs::write(dir.join("model.step"), step)?;
    fs::write(
        dir.join("scene.json"),
        scene_bytes(s, history.report["name"].as_str())?,
    )?;
    let meshes = s.meshes();
    fs::write(dir.join("model.glb"), crate::glb::packed(&meshes)?)?;
    fs::write(
        dir.join("preview.png"),
        crate::preview::png_with_background(
            &meshes,
            "iso",
            640,
            crate::inspect::Background::Transparent,
        )?,
    )?;
    history.report["tolerance_mm"] = json!(tolerance);
    fs::write(
        dir.join("history.json"),
        serde_json::to_vec_pretty(&history.report)?,
    )?;
    Ok(())
}

pub(super) fn publish(tmp: tempfile::TempDir, dest: &Path) -> Result<(), Fault> {
    if dest.try_exists()? {
        return Err("CAD output appeared during rebuild".into());
    }
    fs::rename(tmp.path(), dest)?;
    Ok(())
}
