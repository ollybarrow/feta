//! Check baked playback at quarter steps. Split only the offending intervals.
use super::{len, sub, Plan, Request, Rig};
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
    let mut split = false;
    for (i, &time) in playback.times.iter().enumerate() {
        let target = r.target(time);
        let actual = playback.frame(Some(owner), i).point(r.point);
        let error = len(sub(actual, target));
        if error > peak {
            peak = error;
            worst = json!({"time":time,"target":target,"actual":actual});
        }
        if i % 4 == 0 {
            if split {
                next.push(playback.times[i - 2]);
            }
            next.push(time);
            split = false;
        } else if error > r.tolerance {
            split = true;
        }
    }
    let splits = next.len() - count;
    *times = next;
    Ok(
        json!({"keys":count,"samples":playback.times.len(),"maxError":peak,
        "worst":worst,"intervalsOverTolerance":splits}),
    )
}
