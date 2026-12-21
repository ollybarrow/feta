use super::super::{
    clearance::Surfaces,
    plan::Kind,
    transform::{scale, spin, unit, Frame},
    Plan, Rig,
};
use serde_json::{json, Value};

/// Playback interpolates baked angles and offsets, including drives. Evaluating
/// the original easing at a higher fps would change the path under inspection.
pub(in crate::motion) fn refine(plan: &Plan, mut rig: Rig, steps: usize) -> Result<Rig, String> {
    if steps == 1 {
        return Ok(rig);
    }
    let n = (rig.times.len() - 1) * steps + 1;
    if n > 16_000 || n * rig.states.len() > 200_000 {
        return Err("motion sample budget exceeded with substeps".into());
    }
    let mut times = Vec::with_capacity(n);
    for w in rig.times.windows(2) {
        for k in 0..steps {
            times.push(w[0] + (w[1] - w[0]) * (k as f64 / steps as f64));
        }
    }
    times.push(*rig.times.last().unwrap());
    if times.windows(2).any(|w| w[0] as f32 == w[1] as f32) {
        return Err("substeps coincide at glTF precision, use fewer substeps".into());
    }
    // Parent tracks come first. Copy each original pose exactly, including
    // driven values where interpolation at an endpoint can change a bit.
    rig.times = times;
    for index in 0..rig.states.len() {
        let (parents, rest) = rig.states.split_at_mut(index);
        let state = &mut rest[0];
        let track = &mut state.track;
        let joint = plan
            .joints
            .iter()
            .find(|j| j.id == track.name)
            .ok_or("unknown track")?;
        let axis = joint.axis.and_then(unit).ok_or("invalid joint axis")?;
        let frames = std::mem::take(&mut state.frames);
        let values = std::mem::take(&mut state.values);
        let keys = std::mem::take(&mut track.keys);
        for i in 0..n {
            let k = i / steps;
            let mut key = keys[k];
            if i % steps == 0 {
                state.frames.push(frames[k]);
                state.values.push(values[k]);
            } else {
                let f = (i % steps) as f64 / steps as f64;
                let value = values[k] * (1. - f) + values[k + 1] * f;
                if joint.kind == Kind::Hinge {
                    key.rotation = spin(axis, value);
                } else {
                    key.offset = scale(axis, value);
                }
                let base = track.parent.map_or(Frame::REST, |p| parents[p].frames[i]);
                state.frames.push(base.child(track.pivot, track.basis, key));
                state.values.push(value);
            }
            track.keys.push(key);
        }
    }
    Ok(rig)
}

pub(super) fn track(index: usize, test: Surfaces, samples: Vec<Value>) -> Value {
    let mut failures = Vec::new();
    let mut closest = None;
    let mut start = None;
    let mut worst = 0;
    let distance = |i: usize| samples[i]["distance"].as_f64().unwrap_or(f64::INFINITY);
    for (i, hit) in samples.iter().enumerate() {
        if !hit.is_null() && closest.is_none_or(|prev| distance(i) < distance(prev)) {
            closest = Some(i);
        }
        if hit["pass"] == false {
            if start.is_none() || distance(i) < distance(worst) {
                worst = i;
            }
            start.get_or_insert(i);
            if samples.get(i + 1).is_none_or(|next| next["pass"] != false) {
                failures.push(json!({"first":start.take(),"last":i,"worst":worst}));
            }
        }
    }
    let mut tr = json!({"checkIndex":index,"min":test.min,"probe":test.probe,"pairs":test.pairs(),
        "pass":failures.is_empty(),"closestIndex":closest,"violations":failures});
    tr["samples"] = Value::Array(samples);
    tr
}
