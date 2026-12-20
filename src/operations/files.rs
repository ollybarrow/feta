mod export;
use super::Fault;
use crate::{model::Scene, session::Session};
pub use export::{batch, export, export_standard, export_with_looks};
pub(super) use export::{inline, save};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

fn extension(path: &str) -> Option<&str> {
    Path::new(path).extension()?.to_str()
}

// Never let an export masquerade as an event or replace a stored part.
// Resolve symlinked directories as well as relative output paths.
pub fn output_directory(file: &Path) -> Result<&Path, Fault> {
    let dir = file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let absolute = dir.canonicalize()?;
    for ancestor in absolute.ancestors() {
        let Some(name) = ancestor.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.eq_ignore_ascii_case("events") && !name.eq_ignore_ascii_case("objects") {
            continue;
        }
        if let Some(parent) = ancestor.parent() {
            if parent.join("events/v1-1.json").is_file() && parent.join("objects").is_dir() {
                return Err("choose an output outside the model history store".into());
            }
        }
    }
    Ok(dir)
}

pub fn atomic_write(path: &str, bytes: &[u8]) -> Result<(), Fault> {
    let parent = output_directory(Path::new(path))?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Publish a new file only after its contents pass the caller's check.
pub fn write_new(
    path: &Path,
    bytes: &[u8],
    check: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), Fault> {
    let parent = output_directory(path)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    check(tmp.path())?;
    tmp.persist_noclobber(path)
        .map_err(|e| format!("choose a new output file: {}", e.error))?;
    Ok(())
}

pub fn save_preview(s: &Session, path: &str) -> Result<Value, Fault> {
    save_preview_with_options(s, path, &super::Preview::default())
}

pub fn save_preview_with_options(
    s: &Session,
    path: &str,
    options: &super::Preview,
) -> Result<Value, Fault> {
    if extension(path) != Some("png") {
        return Err("preview path must end in .png".into());
    }
    let (image, mut report) = options.render(s)?;
    atomic_write(path, &image)?;
    report["path"] = json!(path);
    report["bytes"] = json!(image.len());
    Ok(report)
}

pub const MAX_SCENE_BYTES: u64 = 8 << 20;

pub fn read_scene(path: &Path) -> Result<Session, Fault> {
    let mut data = Vec::new();
    File::open(path)?
        .take(MAX_SCENE_BYTES + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > MAX_SCENE_BYTES {
        return Err("scene exceeds 8 MiB".into());
    }
    let scene: Scene = match serde_json::from_slice(&data) {
        Ok(scene) => scene,
        Err(e) => {
            // A parametric edit to a snapshot retains semantic membership.
            // Check duplicate fields before deserializing the group map.
            let obj = crate::protocol::parse_unique(&data)?;
            if obj.get("scene").is_none() {
                return Err(e.into());
            }
            let snapshot = serde_json::from_value(obj)?;
            return Ok(crate::project::session(&snapshot)?);
        }
    };
    let mut session = Session::default();
    session.load(scene)?;
    Ok(session)
}
