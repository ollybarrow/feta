//! Replay the same checkpoints Studio handed to the builders and reviewers.
//! Polling avoids mesh generation. The viewer inspects selected frames on a worker.
mod components;
mod evidence;
mod files;
mod paint;
#[cfg(test)]
mod tests;

use files::{directories, json, Artifact};
use serde::Serialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

pub(super) const COLORS: [[u8; 3]; 4] = [
    [49, 164, 149],
    [235, 145, 63],
    [111, 130, 228],
    [192, 101, 152],
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Paint {
    Original,
    Owners,
    Defects,
    Select(String),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(super) struct Measure {
    pub label: String,
    pub value: String,
    pub pass: bool,
    pub selector: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(super) struct Frame {
    pub id: String,
    pub label: String,
    pub issues: Vec<String>,
    pub measures: Vec<Measure>,
    pub owners: Vec<String>,
    pub glb: Option<PathBuf>,
    pub repair_count: usize,
    #[serde(skip)]
    repair: Option<Artifact>,
    #[serde(skip)]
    repaired: HashSet<String>,
    #[serde(skip)]
    scene: Option<Artifact>,
    pub name: String,
    #[serde(skip)]
    components: Vec<(usize, Artifact)>,
    #[serde(skip)]
    plan: Option<PathBuf>,
    #[serde(skip)]
    defects: Vec<String>,
}

fn rounds(root: &Path) -> Vec<(bool, usize, String)> {
    let mut rounds = vec![];
    for name in directories(root.join("rounds")) {
        if name == "seed" {
            rounds.push((false, 0, name));
            continue;
        }
        let draft = name.strip_prefix("base-");
        if let Ok(n) = draft.unwrap_or(&name).parse::<usize>() {
            rounds.push((draft.is_none(), n, name));
        }
    }
    rounds.sort();
    rounds
}

fn round(root: &Path, team: &Frame, candidate: bool, n: usize, name: &str) -> Option<Frame> {
    let id = format!("rounds/{name}");
    let dir = root.join(&id);
    let glb = files::model(&dir);
    let scene = Artifact::at(dir.join("scene.json"));
    let error = json(dir.join("error.json"));
    if glb.is_none() && error.is_null() && scene.as_ref().is_none_or(|s| !s.complete()) {
        return None;
    }
    let audit = json(dir.join("audit.json"));
    let review = json(dir.join("review.json"));
    let stage = if name == "seed" {
        "Previous winner".into()
    } else if !candidate {
        format!("Draft {n}")
    } else if n == 1 && root.join("components").is_dir() {
        "Assembly".into()
    } else {
        format!("Round {n}")
    };
    let verdict = if dir.join("superseded.json").is_file() {
        " · Superseded"
    } else if !error.is_null() {
        " · Failed"
    } else if review["accept"] == false {
        " · Rejected"
    } else if audit["pass"] == false {
        " · Check failed"
    } else if review["accept"] == true {
        " · Accepted"
    } else {
        ""
    };
    let mut frame = Frame {
        id,
        label: format!("{stage}{verdict}"),
        glb,
        scene,
        ..team.clone()
    };
    frame.read_audit(&audit);
    frame.read_issues(&review);
    frame.read_issues(&error);
    Some(frame)
}

pub(super) fn scan(root: &Path) -> Result<Vec<Frame>, String> {
    if !root.is_dir() {
        return Err(format!(
            "Choose a Studio project directory: {}",
            root.display()
        ));
    }
    let mut frames = vec![];
    let team = components::collect(root, &mut frames);
    let count = frames.len();
    let mut rejected: Option<usize> = None;
    for (candidate, n, name) in rounds(root) {
        if let Some(frame) = round(root, &team, candidate, n, &name) {
            // Skip failed builds when locating the next repair.
            let dir = root.join(&frame.id);
            if dir.join("superseded.json").is_file() {
                rejected = None;
            } else if frame.scene.is_some() && !dir.join("error.json").exists() {
                if let Some(index) = rejected.take() {
                    frames[index].repair = frame.scene.clone();
                }
                if !frame.issues.is_empty() {
                    rejected = Some(frames.len());
                }
            }
            frames.push(frame);
        }
    }
    // Older handoffs can have only the canonical scene or the final GLB.
    // Never substitute the live, writable source for a missing prior round.
    let status = json(root.join("status.json"));
    if frames.len() == count && status["status"] != "running" {
        let scene = Artifact::at(root.join("source/scene.json"))
            .or_else(|| Artifact::at(root.join("scene.json")));
        let glb = files::model(root);
        if scene.is_some() || glb.is_some() {
            let mut frame = Frame {
                id: "source".into(),
                label: "Project".into(),
                scene,
                glb,
                ..team
            };
            frame.read_audit(&json(root.join("audit.json")));
            frame.read_issues(&json(root.join("review.json")));
            frame.read_issues(&status);
            frames.push(frame);
        }
    }
    Ok(frames)
}
