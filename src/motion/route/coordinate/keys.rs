//! Keep the plans editable. A new key is needed at a waypoint or a change
//! between waiting and advancing, even for a pause midway through a leg.
use super::{Path, Request, State};
use crate::motion::plan::Plan;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(super) fn summary(path: &Path, i: usize, steps: &[State]) -> Value {
    let arrivals: Vec<_> = path
        .stops
        .iter()
        .map(|stop| steps.partition_point(|s| s[i] < *stop))
        .collect();
    let finish = *arrivals.last().unwrap();
    let travel = path.points.len() - 1;
    let mut waits = Vec::new();
    let mut tick = 0;
    while tick < finish {
        let start = tick;
        while tick < finish && steps[tick + 1][i] == steps[start][i] {
            tick += 1;
        }
        if start < tick {
            let pose = path.points[steps[start][i]];
            let mut wait = json!({"startFrame":start,"endFrame":tick,"offset":pose.offset});
            if path.turn.is_some() {
                wait["angle"] = json!(pose.angle);
            }
            waits.push(wait);
        }
        tick += 1;
    }
    let mut summary = json!({"id":path.id,"parts":path.parts,"travelFrames":travel,"finishFrame":finish,
        "arrivals":arrivals,"waitFrames":finish-travel,"waits":waits});
    if let Some(profile) = &path.profile {
        summary["profile"] = json!(profile);
    }
    if let Some(turn) = path.turn {
        let angles: Vec<_> = path.stops.iter().map(|&k| path.points[k].angle).collect();
        summary["turn"] = json!({"axis":turn.axis,"pivot":turn.pivot,"angles":angles});
    }
    summary
}

fn selectors(parts: &BTreeSet<String>) -> Vec<String> {
    parts.iter().map(|name| format!("part:{name}")).collect()
}

fn joints(path: &Path, i: usize, steps: &[State], fps: u32) -> Vec<Value> {
    let frames: Vec<_> = (0..steps.len())
        .filter(|&k| {
            if k == 0 || k + 1 == steps.len() {
                return true;
            }
            let p = steps[k][i];
            let arrived = p != steps[k - 1][i];
            let leaving = p != steps[k + 1][i];
            // glTF interpolates linearly between keys. Keep every ramp
            // sample so the editor and exported clip follow the swept path.
            arrived != leaving || (arrived && (path.profile.is_some() || path.stops.contains(&p)))
        })
        .collect();
    let mut joints = Vec::new();
    let mut parent = None;
    for (a, label) in ["X", "Y", "Z"].iter().enumerate() {
        if path.points.iter().all(|point| point.offset[a] == 0.) {
            continue;
        }
        let mut axis = [0; 3];
        axis[a] = 1;
        let id = format!("Move {} {label}", path.id);
        let keys: Vec<_> = frames
            .iter()
            .map(|&k| {
                [
                    k as f64 / f64::from(fps),
                    path.points[steps[k][i]].offset[a],
                ]
            })
            .collect();
        let mut joint = json!({"kind":"slider","id":id,"axis":axis,"keys":keys,"parts":[]});
        if let Some(previous) = parent {
            joint["parent"] = Value::String(previous);
        }
        parent = Some(id);
        joints.push(joint);
    }
    if let Some(turn) = path.turn {
        let keys: Vec<_> = frames
            .iter()
            .map(|&k| [k as f64 / f64::from(fps), path.points[steps[k][i]].angle])
            .collect();
        let mut joint = json!({"kind":"hinge","id":format!("Turn {}",path.id),
            "axis":turn.axis,"pivot":turn.pivot,"keys":keys});
        if let Some(previous) = parent {
            joint["parent"] = Value::String(previous);
        }
        joints.push(joint);
    }
    joints.last_mut().unwrap()["parts"] = json!(selectors(&path.parts));
    joints.reverse();
    joints
}

pub(super) fn motion(
    name: &str,
    req: &Request,
    paths: &[Path],
    fixed: &BTreeSet<String>,
    steps: &[State],
) -> Result<Value, String> {
    let mut checks = Vec::new();
    let mut tracks = Vec::new();
    let check = |a: &Path, b: &BTreeSet<String>| {
        json!({
            "kind":"clearance","a":selectors(&a.parts),"b":selectors(b),"min":req.clearance,
            "probe":req.probe.unwrap_or(req.clearance + (0.1*req.clearance).max(1e-6))
        })
    };
    for (i, a) in paths.iter().enumerate() {
        tracks.extend(joints(a, i, steps, req.fps));
        for b in &paths[i + 1..] {
            checks.push(check(a, &b.parts));
        }
    }
    if !fixed.is_empty() {
        checks.extend(paths.iter().map(|p| check(p, fixed)));
    }
    let duration = (steps.len() - 1) as f64 / f64::from(req.fps);
    let motion =
        json!({"name":name,"fps":req.fps,"duration":duration,"joints":tracks,"checks":checks});
    let plan: Plan = serde_json::from_value(motion.clone()).map_err(|e| e.to_string())?;
    plan.prepare()?;
    Ok(motion)
}
