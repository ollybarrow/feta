use super::{Layers, Pose, Request, Route};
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
    path: &[Pose],
    moving: &BTreeSet<String>,
    obstacles: &BTreeSet<String>,
    layers: &Layers,
    mut report: Value,
) -> Result<Route, String> {
    // Synchronize sliders and hinge. Charge each turn by the arc length
    // at the payload's outermost box corner, in the same units as travel.
    let mut length = 0.;
    let mut degrees = 0.;
    let mut times = vec![0.];
    for pair in path.windows(2) {
        length += len(sub(pair[1].offset, pair[0].offset));
        degrees += (pair[1].angle - pair[0].angle).abs();
        times.push(length + layers.radius * degrees.to_radians());
    }
    let travel = *times.last().unwrap();
    if travel == 0. {
        return Err("route has no travel".into());
    }
    for t in &mut times {
        *t = (*t / travel) * req.duration;
    }
    if times.windows(2).any(|s| (s[0] as f32) >= (s[1] as f32)) {
        return Err(
            "route bends coincide at glTF time precision, space waypoints farther apart".into(),
        );
    }
    let axes: Vec<_> = (0..3)
        .filter(|&i| path.iter().any(|p| p.offset[i] != 0.))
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
            .map(|(p, &t)| [t, p.offset[i]])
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
    if let Some(turn) = &req.turn {
        report["turn"] = json!({"axis":turn.axis,"pivot":turn.pivot,
            "orientations":turn.angles,"radius":layers.radius});
        report["rotationDegrees"] = json!(degrees);
        if degrees > 0. {
            let keys = path
                .iter()
                .zip(&times)
                .map(|(p, &t)| [t, p.angle])
                .collect::<Vec<_>>();
            let mut hinge = json!({"kind":"hinge","id":"Turn","axis":turn.axis,"pivot":turn.pivot,
                "limits":[turn.angles[0],turn.angles.last().unwrap()],"keys":keys});
            if let Some(prev) = parent {
                hinge["parent"] = json!(prev);
            }
            joints.push(hinge);
        }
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
            "min":req.clearance,"probe":req.clearance + (4.*layers.pad).max(req.clearance*0.1)}),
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
            .map(|(pose, time)| {
                let mut point = json!({"offset":pose.offset,"time":time});
                if req.turn.is_some() {
                    point["angle"] = json!(pose.angle);
                }
                point
            })
            .collect(),
    );
    Ok(Route { motion, report })
}
