//! Check baked playback at quarter steps. Split only the offending intervals.
use super::{Plan, Pose, Request, Rig};
use crate::motion::review::samples;
use serde_json::{json, Value};

pub(super) fn inspect(
    r: &Request,
    plan: &Plan,
    rig: Rig,
    times: &mut Vec<f64>,
) -> Result<Value, String> {
    let owner = rig.owners[&r.part];
    let count = times.len();
    let playback = samples::refine(plan, rig, 4)?;
    let mut next = Vec::new();
    let mut peak = -1.;
    let mut worst = Value::Null;
    let mut peak_angle = -1.;
    let mut worst_angle = Value::Null;
    let mut split = false;
    for (i, &time) in playback.times.iter().enumerate() {
        let target = r.target(time);
        let actual = Pose::replay(r, &playback, owner, i);
        let error = target.residual(actual, r.weight());
        if error.distance > peak {
            peak = error.distance;
            worst = json!({"time":time,"target":target.point,"actual":actual.point});
        }
        if r.orientations.is_some() && error.degrees > peak_angle {
            peak_angle = error.degrees;
            worst_angle = json!({"time":time,"targetOrientation":target.rotation,
                "actualOrientation":actual.rotation});
        }
        if i % 4 == 0 {
            if split {
                next.push(playback.times[i - 2]);
            }
            next.push(time);
            split = false;
        } else if !error.passes(r) {
            split = true;
        }
    }
    let splits = next.len() - count;
    *times = next;
    let mut report = json!({"keys":count,"samples":playback.times.len(),"maxError":peak,
        "worst":worst,"intervalsOverTolerance":splits});
    if r.orientations.is_some() {
        report["maxAngleError"] = json!(peak_angle);
        report["worstAngle"] = worst_angle;
    }
    Ok(report)
}
