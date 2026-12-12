use super::{directories, json, Artifact, Frame};
use serde_json::Value;
use std::path::Path;

fn owners(root: &Path, team: &Value) -> Vec<String> {
    let mut ids = vec![];
    for job in team["jobs"].as_array().into_iter().flatten() {
        if let Some(id) = job["id"].as_str().filter(|id| crate::team::portable_id(id)) {
            if !ids.iter().any(|name| name == id) {
                ids.push(id.to_owned());
            }
        }
    }
    if ids.is_empty() {
        ids = directories(root.join("components"))
            .into_iter()
            .filter(|id| crate::team::portable_id(id))
            .collect();
    }
    ids
}

struct Job {
    index: usize,
    attempt: u64,
    done: u64,
    scene: Artifact,
    conflict: Value,
}

fn attempts(root: &Path, index: usize, id: &str, ready: &mut Vec<Job>) {
    let logs = root.join("components").join(id);
    let status = json(logs.join("status.json"));
    let current = status["attempts"].as_u64().unwrap_or(1);
    let mut attempts = vec![current];
    attempts.extend(
        directories(logs.clone())
            .iter()
            .filter_map(|s| s.parse::<u64>().ok())
            .filter(|n| *n < current),
    );
    for attempt in attempts {
        let dir = logs.join(format!("{attempt:02}"));
        let conflict = json(dir.join("conflict.json"));
        let accepted = attempt == current && status["status"] == "accepted";
        if !accepted && conflict.is_null() {
            continue;
        }
        // Old Studio releases kept only the final worker input. Never read
        // it as though it represented a superseded attempt.
        let mut scene = Artifact::at(dir.join("scene.json"));
        if accepted && conflict.is_null() && !dir.join("scene.json").exists() {
            scene = Artifact::at(root.join("source/components").join(id).join("scene.json"));
        }
        if let Some(scene) = scene {
            let timing = json(dir.join("agent.timing.json"));
            let done = timing["end_ms"]
                .as_u64()
                .or_else(|| status["end_ms"].as_u64())
                .unwrap_or(u64::MAX);
            ready.push(Job {
                index,
                attempt,
                done,
                scene,
                conflict,
            });
        }
    }
}

pub(super) fn collect(root: &Path, frames: &mut Vec<Frame>) -> Frame {
    let mut team = json(root.join("team.json"));
    if team.is_null() {
        team = json(root.join("source/team.json"));
    }
    let mut frame = Frame {
        name: team["name"].as_str().unwrap_or("Assembly").to_owned(),
        owners: owners(root, &team),
        ..Frame::default()
    };
    let mut ready = vec![];
    for (index, id) in frame.owners.iter().enumerate() {
        // Seeded refinements inherit components for ownership, but do not
        // claim their parent candidate's jobs as new live completions.
        if !root.join("components").is_dir() {
            if let Some(scene) =
                Artifact::at(root.join("source/components").join(id).join("scene.json"))
            {
                frame.components.push((index, scene));
            }
        } else {
            attempts(root, index, id, &mut ready);
        }
    }
    // Reveal jobs in completion order but preserve Studio's survey order
    // for both assembly and colour assignment, even when the first job is last.
    ready.sort_by_key(|j| (j.done, j.index, j.attempt));
    let plan = root.join("measurements.json");
    for job in ready {
        let owner = &frame.owners[job.index];
        let id = format!("components/{owner}/{:02}", job.attempt);
        if !job.conflict.is_null() {
            let mut isolated = Frame {
                id,
                label: format!("{owner} · Conflict"),
                components: vec![(job.index, job.scene)],
                ..frame.clone()
            };
            isolated.read_issues(&job.conflict);
            frames.push(isolated);
            continue;
        }
        frame.components.push((job.index, job.scene));
        frame.components.sort_by_key(|(order, _)| *order);
        frames.push(Frame {
            id,
            label: format!("+ {owner}"),
            plan: plan.is_file().then(|| plan.clone()),
            ..frame.clone()
        });
    }
    frame
}
