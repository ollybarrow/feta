use super::frames::{self, Frame};
use crate::studio::control;
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize)]
pub(super) struct Project {
    pub name: String,
    pub status: Value,
    pub control: Value,
    pub candidate: Option<String>,
    pub candidates: Vec<String>,
    pub local: Value,
    pub jobs: Vec<(String, String)>,
    pub frames: Vec<Frame>,
}

fn json(path: PathBuf) -> Value {
    fs::symlink_metadata(&path)
        .ok()
        .filter(|m| m.is_file() && m.len() <= 8 << 20)
        .and_then(|_| fs::read(path).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn candidates(root: &Path) -> Vec<String> {
    let dir = root.join("candidates");
    let mut ids = Vec::new();
    if dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let id = entry.file_name().to_string_lossy().to_string();
            if entry.file_type().is_ok_and(|t| t.is_dir())
                && id.parse::<u32>().is_ok()
                && id.bytes().all(|b| b.is_ascii_digit())
            {
                ids.push(id);
            }
        }
    }
    ids.sort_by_key(|id| id.parse::<u32>().unwrap_or_default());
    ids
}

pub(super) fn read(root: &Path, requested: Option<&str>) -> Result<Project, String> {
    let mut status = json(root.join("status.json"));
    let control = control::status(root).unwrap_or_default();
    if control["calls"].as_u64() > status["calls"].as_u64() && status["calls"].is_number() {
        status["calls"] = control["calls"].clone();
    }
    let candidates = candidates(root);
    let choice = requested.or_else(|| status["winner"].as_str());
    let candidate = match choice {
        Some(id) if candidates.iter().any(|s| s == id) => Some(id.to_owned()),
        _ if requested.is_some() => return Err("unknown Studio candidate".into()),
        _ => candidates.last().cloned(),
    };
    let dir = candidate
        .as_ref()
        .map_or_else(|| root.to_path_buf(), |s| root.join("candidates").join(s));
    let local = json(dir.join("status.json"));
    let team = json(dir.join("team.json"));
    let jobs = team["jobs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|j| {
            let id = j["id"].as_str()?;
            if !crate::team::portable_id(id) {
                return None;
            }
            let job = json(dir.join("components").join(id).join("status.json"));
            Some((
                id.into(),
                job["status"].as_str().unwrap_or("waiting").to_owned(),
            ))
        })
        .collect();
    let frames = frames::scan(&dir)?;
    let name = team["name"]
        .as_str()
        .or_else(|| root.file_name()?.to_str())
        .unwrap_or("Studio")
        .to_owned();
    Ok(Project {
        name,
        status,
        control,
        candidates,
        candidate,
        local,
        jobs,
        frames,
    })
}
