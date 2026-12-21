//! Synchronize prescribed rigid paths by inserting whole-frame waits.
mod contact;
mod input;
mod keys;
mod profile;
mod search;
mod sweep;

use super::{arc, select, turn::Pose, Bounds, Imported, Snapshot, Targets, V};
use input::{Path, Request, Turn};
use serde_json::{json, Value};
use std::collections::BTreeMap;

type State = [usize; 4];

pub struct Schedule {
    pub motion: Value,
    pub baseline: Value,
    pub report: Value,
}

/// Use the same union of native and delivered boxes as single-assembly planning.
pub fn native(source: &Snapshot, input: &Value) -> Result<Schedule, String> {
    let req = Request::parse(input)?;
    solve(req, Targets::Native(source), super::native_bounds(source)?)
}

/// Preserve flattened instance names and source coordinates on imported GLBs.
pub fn imported(source: &Imported, input: &Value) -> Result<Schedule, String> {
    let req = Request::parse(input)?;
    let (targets, boxes) = super::imported_bounds(source)?;
    solve(req, targets, boxes)
}

fn solve(
    req: Request,
    targets: Targets,
    boxes: BTreeMap<String, Bounds>,
) -> Result<Schedule, String> {
    let (paths, fixed) = req.paths(&targets, &boxes)?;
    let mut stats = sweep::Stats::default();
    let mut pairs = sweep::prepare(&paths, &fixed, &boxes, &req, &mut stats)?;
    let goal: State = std::array::from_fn(|i| paths.get(i).map_or(0, |p| p.points.len() - 1));
    let nominal = *goal.iter().max().unwrap();
    let direct = |t: usize| goal.map(|finish| finish.min(t));
    let mut baseline: Vec<_> = (0..=nominal).map(direct).collect();
    let mut conflicts = Vec::new();
    for pair in &pairs {
        if let Some(hit) = pair.first_conflict(&baseline, &mut stats)? {
            conflicts.push(hit);
        }
    }
    let steps = if conflicts.is_empty() {
        baseline.clone()
    } else {
        search::solve(&paths, goal, &mut pairs, &mut stats)?
    };
    let frames = steps.len() - 1;
    if frames > 120 * req.fps as usize {
        return Err("schedule exceeds 120 seconds, increase fps or reduce travel frames".into());
    }
    if steps.len() * stats.pairs > 10_000_000 {
        return Err(
            "schedule exceeds 10M sampled pairs, reduce travel frames or narrow the selection"
                .into(),
        );
    }
    baseline.resize(steps.len(), goal);
    let payloads: Vec<_> = paths
        .iter()
        .enumerate()
        .map(|(i, p)| keys::summary(p, i, &steps))
        .collect();
    let progress: Vec<_> = steps.iter().map(|s| &s[..paths.len()]).collect();
    let report = json!({"method":"swept_aabb_coordination","units":"metres","fps":req.fps,
        "frames":frames,"duration":frames as f64/f64::from(req.fps),"nominalFrames":nominal,
        "delayFrames":frames-nominal,"progress":progress,"payloads":payloads,
        "clearance":req.clearance,"maxGuard":stats.guard,"obstacles":fixed,"pairs":stats.pairs,
        "expanded":stats.expanded,"baselineConflicts":conflicts});
    Ok(Schedule {
        motion: keys::motion("Coordinated transfer", &req, &paths, &fixed, &steps)?,
        baseline: keys::motion("Simultaneous start", &req, &paths, &fixed, &baseline)?,
        report,
    })
}
