use super::{Request, Route, V};
use crate::motion::{
    plan::Plan,
    transform::{len, sub},
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn selectors(parts: &BTreeSet<String>) -> Vec<String> {
    parts.iter().map(|s| format!("part:{s}")).collect()
}

pub(super) fn build(
    req: &Request,
    path: &[V],
    moving: &BTreeSet<String>,
    obstacles: &BTreeSet<String>,
    pad: f64,
    mut report: Value,
) -> Result<Route, String> {
    // A single arc-length clock keeps all axes on the tested segments.
    let mut length = 0.;
    let mut times = vec![0.];
    for pair in path.windows(2) {
        length += len(sub(pair[1], pair[0]));
        times.push(length);
    }
    if length == 0. {
        return Err("route has no travel".into());
    }
    for t in &mut times {
        *t = (*t / length) * req.duration;
    }
    if times.windows(2).any(|s| (s[0] as f32) >= (s[1] as f32)) {
        return Err(
            "route bends coincide at glTF time precision, space waypoints farther apart".into(),
        );
    }
    let axes: Vec<_> = (0..3)
        .filter(|&i| path.iter().any(|p| p[i] != 0.))
        .collect();
    let mut joints = Vec::new();
    let mut parent: Option<String> = None;
    for i in axes {
        let mut axis = [0; 3];
        axis[i] = 1;
        let id = format!("Move {}", ["X", "Y", "Z"][i]);
        let keys = path
            .iter()
            .zip(&times)
            .map(|(p, &t)| [t, p[i]])
            .collect::<Vec<_>>();
        let mut joint = json!({"kind":"slider","id":id,"axis":axis,"keys":keys,"parts":[]});
        if let Some([lo, hi]) = req.bounds {
            joint["limits"] = json!([lo[i], hi[i]]);
        }
        if let Some(prev) = parent {
            joint["parent"] = json!(prev);
        }
        parent = Some(id);
        joints.push(joint);
    }
    let parts = selectors(moving);
    joints.last_mut().ok_or("expected moving axes")?["parts"] = json!(parts);
    // Open the editor on the joint that owns the moving parts. Rig evaluation
    // sorts dependencies independently of the order of the tracks.
    joints.reverse();
    let mut checks = Vec::new();
    if !obstacles.is_empty() {
        checks.push(
            json!({"kind":"clearance","a":parts,"b":selectors(obstacles),
            "min":req.clearance,"probe":req.clearance + (4.*pad).max(req.clearance*0.1)}),
        );
    }
    let motion = json!({"name":"Assembly transfer","duration":req.duration,"fps":req.fps,
        "joints":joints,"checks":checks});
    let plan: Plan = serde_json::from_value(motion.clone()).map_err(|e| e.to_string())?;
    let samples = plan.prepare()?.1.len();
    if moving.len() * obstacles.len() * samples > 10_000_000 {
        return Err("route exceeds 10M sampled pairs, reduce the frame rate or selection".into());
    }
    report["length"] = json!(length);
    report["samples"] = json!(samples);
    report["path"] = Value::Array(
        path.iter()
            .zip(times)
            .map(|(offset, time)| json!({"offset":offset,"time":time}))
            .collect(),
    );
    Ok(Route { motion, report })
}
