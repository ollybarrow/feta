use feta::{model::Scene, operations::MAX_SCENE_BYTES, project::Snapshot};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(super) fn directories(path: PathBuf) -> Vec<String> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return vec![];
    }
    let mut names: Vec<_> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

fn file(path: &Path, limit: u64) -> Option<(File, fs::Metadata)> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > limit {
        return None;
    }
    Some((File::open(path).ok()?, meta))
}

pub(super) fn bytes(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let (file, meta) =
        file(path, limit).ok_or_else(|| format!("Cannot read {}", path.display()))?;
    let mut data = Vec::with_capacity(meta.len() as usize);
    file.take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 != meta.len() {
        return Err(format!("{} is changing", path.display()));
    }
    Ok(data)
}

pub(super) fn json(path: PathBuf) -> Value {
    bytes(&path, 32 << 20)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or(Value::Null)
}

pub(super) fn model(dir: &Path) -> Option<PathBuf> {
    let path = dir.join("model.glb");
    let (mut source, meta) = file(&path, 256 << 20)?;
    let mut header = [0; 20];
    source.read_exact(&mut header).ok()?;
    let size = u32::from_le_bytes(header[8..12].try_into().ok()?);
    (&header[..8] == b"glTF\x02\0\0\0" && &header[16..] == b"JSON" && u64::from(size) == meta.len())
        .then_some(path)
}

/// Include the file generation in the frame identity used to invalidate previews.
/// A legacy workspace may replace a component scene between polls.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Artifact {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

impl Artifact {
    pub fn at(path: PathBuf) -> Option<Self> {
        let (mut source, meta) = file(&path, MAX_SCENE_BYTES)?;
        // Avoid offering a scene during Studio's streaming snapshot copy.
        let offset = meta.len().saturating_sub(256);
        source.seek(SeekFrom::Start(offset)).ok()?;
        let mut tail = [0; 256];
        let n = source.read(&mut tail).ok()?;
        if tail[..n].iter().rev().find(|b| !b.is_ascii_whitespace()) != Some(&b'}') {
            return None;
        }
        Some(Self {
            path,
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }

    // A partial write can also end in a closing brace. Only scan for a
    // complete object when no model or final diagnostic has landed yet.
    pub fn complete(&self) -> bool {
        bytes(&self.path, MAX_SCENE_BYTES)
            .is_ok_and(|data| serde_json::from_slice::<serde::de::IgnoredAny>(&data).is_ok())
    }

    pub fn read(&self) -> Result<Scene, String> {
        if Self::at(self.path.clone()).as_ref() != Some(self) {
            return Err("Studio updated this scene. Refresh the timeline.".into());
        }
        let raw = bytes(&self.path, MAX_SCENE_BYTES)?;
        serde_json::from_slice(&raw)
            .or_else(|error| {
                serde_json::from_slice::<Snapshot>(&raw)
                    .map(|s| s.scene)
                    .map_err(|_| error)
            })
            .map_err(|e| format!("{}: {e}", self.path.display()))
    }
}
